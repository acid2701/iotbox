mod admin;
mod auth;
mod community;
mod compiler;
mod projects;
mod security;
mod settings;

use axum::{
    extract::DefaultBodyLimit,
    http::{header, HeaderName, HeaderValue, Method, StatusCode},
    routing::{get, patch, post},
    Json, Router,
};
use serde::Serialize;
use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Semaphore;
use tower_http::cors::{AllowOrigin, CorsLayer};

use admin::{
    admin_audit_logs_handler, admin_get_settings_handler, admin_list_users_handler,
    admin_overview_handler, admin_update_settings_handler, admin_update_user_handler,
};
use auth::{auth_me_handler, logout_handler, oauth_callback_handler, oauth_start_handler};
use community::{
    add_class_project_handler, create_class_handler, create_comment_handler, delete_class_handler,
    delete_comment_handler, delete_feed_handler, get_class_detail_handler, get_feed_detail_handler,
    join_class_handler, list_classes_handler, list_feed_handler, patch_class_handler,
    patch_class_member_handler, publish_feed_handler, react_feed_handler,
    remove_class_member_handler, remove_class_project_handler,
};
use compiler::{compile_handler, CompilerConfig, RateLimiter, ALLOWED_BOARDS, MAX_SKETCH_BYTES};
use projects::{
    claim_guest_projects_handler, create_project_handler, delete_project_handler,
    get_project_handler, list_my_projects_handler, patch_visibility_handler, update_project_handler,
    ProjectStore, MAX_PROJECT_BYTES,
};
use security::MasterKey;

#[derive(Clone)]
pub struct AppState {
    pub compiler: CompilerConfig,
    pub compile_semaphore: Arc<Semaphore>,
    pub compile_limiter: Arc<RateLimiter>,
    pub project_limiter: Arc<RateLimiter>,
    pub community_limiter: Arc<RateLimiter>,
    pub auth_limiter: Arc<RateLimiter>,
    pub projects: Arc<ProjectStore>,
    pub master_key: MasterKey,
    pub http: reqwest::Client,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthResponse {
    status: &'static str,
    boards: &'static [&'static str],
    max_sketch_bytes: usize,
    max_project_bytes: usize,
}

async fn health_handler() -> (StatusCode, Json<HealthResponse>) {
    (
        StatusCode::OK,
        Json(HealthResponse {
            status: "ok",
            boards: ALLOWED_BOARDS,
            max_sketch_bytes: MAX_SKETCH_BYTES,
            max_project_bytes: MAX_PROJECT_BYTES,
        }),
    )
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

#[tokio::main]
async fn main() {
    let bind_addr: SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8085".to_string())
        .parse()
        .expect("BIND_ADDR tidak valid");

    let db_path = PathBuf::from(
        std::env::var("PROJECTS_DB_PATH")
            .unwrap_or_else(|_| "/var/lib/iot-simulator/projects.db".to_string()),
    );
    let projects = Arc::new(ProjectStore::open(&db_path).expect("Gagal membuka SQLite projects"));
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .expect("Gagal membuat HTTP client");

    let state = AppState {
        compiler: CompilerConfig::from_env(),
        compile_semaphore: Arc::new(Semaphore::new(2)),
        compile_limiter: Arc::new(RateLimiter::new(20, Duration::from_secs(60))),
        project_limiter: Arc::new(RateLimiter::new(15, Duration::from_secs(3600))),
        community_limiter: Arc::new(RateLimiter::new(30, Duration::from_secs(60))),
        auth_limiter: Arc::new(RateLimiter::new(20, Duration::from_secs(60))),
        projects,
        master_key: MasterKey::from_env(),
        http,
    };

    let allowed_origins: Vec<HeaderValue> = std::env::var("ALLOWED_ORIGINS")
        .unwrap_or_else(|_| {
            "https://iot.hellocids.my.id,http://localhost:5173,http://127.0.0.1:5173".to_string()
        })
        .split(',')
        .filter_map(|s| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                HeaderValue::from_str(trimmed).ok()
            }
        })
        .collect();

    let cors = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            HeaderName::from_static("x-edit-token"),
            HeaderName::from_static("x-project-visibility"),
        ])
        .allow_credentials(true)
        .allow_origin(AllowOrigin::list(allowed_origins));

    let app = Router::new()
        .route("/api/v1/health", get(health_handler))
        .route("/api/v1/compile", post(compile_handler))
        // Auth & OAuth dinamis
        .route("/api/v1/auth/me", get(auth_me_handler))
        .route("/api/v1/auth/logout", post(logout_handler))
        .route("/api/v1/auth/oauth/{provider}/start", get(oauth_start_handler))
        .route(
            "/api/v1/auth/oauth/{provider}/callback",
            get(oauth_callback_handler),
        )
        // Proyek (statis didahulukan sebelum /{slug})
        .route("/api/v1/projects", post(create_project_handler))
        .route("/api/v1/projects/mine", get(list_my_projects_handler))
        .route(
            "/api/v1/projects/claim-guest",
            post(claim_guest_projects_handler),
        )
        .route(
            "/api/v1/projects/{slug}",
            get(get_project_handler)
                .put(update_project_handler)
                .delete(delete_project_handler),
        )
        .route(
            "/api/v1/projects/{slug}/visibility",
            patch(patch_visibility_handler),
        )
        // Superadmin (/admin)
        .route("/api/v1/admin/overview", get(admin_overview_handler))
        .route("/api/v1/admin/users", get(admin_list_users_handler))
        .route("/api/v1/admin/users/{id}", patch(admin_update_user_handler))
        .route(
            "/api/v1/admin/settings",
            get(admin_get_settings_handler).put(admin_update_settings_handler),
        )
        .route("/api/v1/admin/audit-logs", get(admin_audit_logs_handler))
        // Komunitas: Feed (/feed) & Kelas (/classes)
        .route("/api/v1/feed", get(list_feed_handler).post(publish_feed_handler))
        .route(
            "/api/v1/feed/{slug}",
            get(get_feed_detail_handler).delete(delete_feed_handler),
        )
        .route("/api/v1/feed/{slug}/react", post(react_feed_handler))
        .route("/api/v1/feed/{slug}/comments", post(create_comment_handler))
        .route(
            "/api/v1/feed/{slug}/comments/{id}",
            axum::routing::delete(delete_comment_handler),
        )
        .route(
            "/api/v1/classes",
            get(list_classes_handler).post(create_class_handler),
        )
        .route("/api/v1/classes/join", post(join_class_handler))
        .route(
            "/api/v1/classes/{id}",
            get(get_class_detail_handler)
                .patch(patch_class_handler)
                .delete(delete_class_handler),
        )
        .route(
            "/api/v1/classes/{id}/projects",
            post(add_class_project_handler),
        )
        .route(
            "/api/v1/classes/{id}/projects/{slug}",
            axum::routing::delete(remove_class_project_handler),
        )
        .route(
            "/api/v1/classes/{id}/members/{user_id}",
            patch(patch_class_member_handler).delete(remove_class_member_handler),
        )
        .layer(DefaultBodyLimit::max(MAX_PROJECT_BYTES))
        .layer(cors)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .expect("Gagal bind port compiler-api");
    println!("compiler-api listening on http://{bind_addr}");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .expect("Server HTTP berhenti dengan error");
}

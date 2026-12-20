mod compiler;
mod projects;

use axum::{
    extract::DefaultBodyLimit,
    http::{header, HeaderValue, Method, StatusCode},
    routing::{get, post},
    Json, Router,
};
use serde::Serialize;
use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Semaphore;
use tower_http::cors::{AllowOrigin, CorsLayer};

use compiler::{
    compile_handler, CompilerConfig, RateLimiter, ALLOWED_BOARDS, MAX_SKETCH_BYTES,
};
use projects::{
    create_project_handler, get_project_handler, update_project_handler, ProjectStore,
    MAX_PROJECT_BYTES,
};

#[derive(Clone)]
pub struct AppState {
    pub compiler: CompilerConfig,
    pub compile_semaphore: Arc<Semaphore>,
    pub compile_limiter: Arc<RateLimiter>,
    pub project_limiter: Arc<RateLimiter>,
    pub projects: Arc<ProjectStore>,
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

    let state = AppState {
        compiler: CompilerConfig::from_env(),
        compile_semaphore: Arc::new(Semaphore::new(2)),
        compile_limiter: Arc::new(RateLimiter::new(20, Duration::from_secs(60))),
        project_limiter: Arc::new(RateLimiter::new(15, Duration::from_secs(3600))),
        projects,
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
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::OPTIONS])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
        .allow_origin(AllowOrigin::list(allowed_origins));

    let app = Router::new()
        .route("/api/v1/health", get(health_handler))
        .route("/api/v1/compile", post(compile_handler))
        .route("/api/v1/projects", post(create_project_handler))
        .route(
            "/api/v1/projects/{slug}",
            get(get_project_handler).put(update_project_handler),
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

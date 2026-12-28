use axum::{
    extract::{ConnectInfo, Path as AxumPath, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    net::SocketAddr,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

use crate::{
    auth::{resolve_caller, resolve_or_issue_guest, AuthUser},
    compiler::{extract_client_ip, ALLOWED_BOARDS, MAX_SKETCH_BYTES},
    security::{const_time_eq, sha256_hex},
    settings::{get_bool_setting, get_usize_setting, record_audit},
};

pub const MAX_PROJECT_BYTES: usize = 262_144;

pub struct ProjectStore {
    conn: Mutex<Connection>,
}

impl ProjectStore {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    #[cfg(test)]
    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn with_conn<T, F: FnOnce(&Connection) -> T>(&self, f: F) -> T {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        f(&conn)
    }
}

fn ensure_column(conn: &Connection, table: &str, col: &str, col_def: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let exists = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .flatten()
        .any(|name| name == col);
    if !exists {
        conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {col} {col_def}"), [])?;
    }
    Ok(())
}

fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 5000;
         CREATE TABLE IF NOT EXISTS projects (
             slug TEXT PRIMARY KEY,
             title TEXT NOT NULL,
             board TEXT NOT NULL,
             payload_json TEXT NOT NULL,
             edit_token_hash TEXT NOT NULL,
             views INTEGER NOT NULL DEFAULT 0,
             guest_id_hash TEXT,
             owner_id TEXT,
             visibility TEXT NOT NULL DEFAULT 'unlisted',
             created_at TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_projects_created_at ON projects(created_at);

         CREATE TABLE IF NOT EXISTS users (
             id TEXT PRIMARY KEY,
             email TEXT NOT NULL UNIQUE,
             name TEXT NOT NULL,
             avatar_url TEXT,
             provider TEXT NOT NULL,
             provider_sub TEXT NOT NULL,
             role TEXT NOT NULL DEFAULT 'user',
             disabled INTEGER NOT NULL DEFAULT 0,
             created_at TEXT NOT NULL,
             last_login_at TEXT NOT NULL,
             UNIQUE(provider, provider_sub)
         );

         CREATE TABLE IF NOT EXISTS sessions (
             token_hash TEXT PRIMARY KEY,
             user_id TEXT NOT NULL,
             expires_at INTEGER NOT NULL,
             created_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_sessions_user_id ON sessions(user_id);

         CREATE TABLE IF NOT EXISTS oauth_states (
             state_hash TEXT PRIMARY KEY,
             provider TEXT NOT NULL,
             guest_id_hash TEXT,
             return_to TEXT NOT NULL,
             expires_at INTEGER NOT NULL,
             pkce_verifier TEXT
         );

         CREATE TABLE IF NOT EXISTS app_settings (
             key TEXT PRIMARY KEY,
             value_enc TEXT,
             is_secret INTEGER NOT NULL DEFAULT 0,
             updated_by TEXT,
             updated_at TEXT NOT NULL
         );

         CREATE TABLE IF NOT EXISTS audit_logs (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             actor_id TEXT,
             actor_email TEXT,
             action TEXT NOT NULL,
             target TEXT,
             detail_json TEXT,
             ip TEXT,
             created_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_audit_logs_created_at ON audit_logs(created_at);

         CREATE TABLE IF NOT EXISTS feed_posts (
             slug TEXT PRIMARY KEY,
             title TEXT NOT NULL,
             description TEXT NOT NULL DEFAULT '',
             category TEXT NOT NULL DEFAULT 'umum',
             board TEXT NOT NULL,
             author_id TEXT,
             author_name TEXT NOT NULL,
             bom_json TEXT NOT NULL DEFAULT '[]',
             thumb_json TEXT NOT NULL DEFAULT '{}',
             component_count INTEGER NOT NULL DEFAULT 0,
             wire_count INTEGER NOT NULL DEFAULT 0,
             views INTEGER NOT NULL DEFAULT 0,
             likes_count INTEGER NOT NULL DEFAULT 0,
             bookmarks_count INTEGER NOT NULL DEFAULT 0,
             comments_count INTEGER NOT NULL DEFAULT 0,
             created_at TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_feed_posts_created ON feed_posts(created_at DESC);
         CREATE INDEX IF NOT EXISTS idx_feed_posts_likes ON feed_posts(likes_count DESC, views DESC);
         CREATE INDEX IF NOT EXISTS idx_feed_posts_cat ON feed_posts(category);

         CREATE TABLE IF NOT EXISTS feed_reactions (
             post_slug TEXT NOT NULL,
             user_id TEXT NOT NULL,
             kind TEXT NOT NULL,
             created_at TEXT NOT NULL,
             PRIMARY KEY (post_slug, user_id, kind)
         );
         CREATE INDEX IF NOT EXISTS idx_feed_reactions_user ON feed_reactions(user_id, kind);

         CREATE TABLE IF NOT EXISTS feed_comments (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             post_slug TEXT NOT NULL,
             parent_id INTEGER,
             user_id TEXT NOT NULL,
             author_name TEXT NOT NULL,
             body TEXT NOT NULL,
             created_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_feed_comments_post ON feed_comments(post_slug, created_at ASC);

         CREATE TABLE IF NOT EXISTS classes (
             id TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             description TEXT NOT NULL DEFAULT '',
             invite_code TEXT NOT NULL UNIQUE,
             owner_id TEXT NOT NULL,
             created_at TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_classes_owner ON classes(owner_id);

         CREATE TABLE IF NOT EXISTS class_members (
             class_id TEXT NOT NULL,
             user_id TEXT NOT NULL,
             role TEXT NOT NULL DEFAULT 'member',
             joined_at TEXT NOT NULL,
             PRIMARY KEY (class_id, user_id)
         );
         CREATE INDEX IF NOT EXISTS idx_class_members_user ON class_members(user_id);

         CREATE TABLE IF NOT EXISTS class_projects (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             class_id TEXT NOT NULL,
             project_slug TEXT NOT NULL,
             title TEXT NOT NULL,
             note TEXT NOT NULL DEFAULT '',
             added_by TEXT NOT NULL,
             created_at TEXT NOT NULL,
             UNIQUE(class_id, project_slug)
         );
         CREATE INDEX IF NOT EXISTS idx_class_projects_class ON class_projects(class_id, created_at DESC);",
    )?;

    // Migrasi idempoten untuk DB lama Fase 1-5
    ensure_column(conn, "projects", "guest_id_hash", "TEXT")?;
    ensure_column(conn, "projects", "owner_id", "TEXT")?;
    ensure_column(conn, "projects", "visibility", "TEXT NOT NULL DEFAULT 'unlisted'")?;
    ensure_column(conn, "oauth_states", "pkce_verifier", "TEXT")?;
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_projects_guest_id ON projects(guest_id_hash);
         CREATE INDEX IF NOT EXISTS idx_projects_owner_id ON projects(owner_id);
         CREATE INDEX IF NOT EXISTS idx_projects_visibility ON projects(visibility);",
    )?;
    Ok(())
}

pub fn now_iso_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Howard Hinnant civil-from-days algorithm: zero extra dependencies.
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };

    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

fn gen_slug() -> String {
    Uuid::new_v4().simple().to_string()[..8].to_string()
}

fn parse_visibility(raw: Option<&str>) -> Result<&'static str, (StatusCode, &'static str)> {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        None | Some("") | Some("unlisted") => Ok("unlisted"),
        Some("private") => Ok("private"),
        Some("public") => Ok("public"),
        _ => Err((
            StatusCode::BAD_REQUEST,
            "Visibilitas harus 'private', 'unlisted', atau 'public'.",
        )),
    }
}

pub fn validate_project_payload(
    val: &Value,
) -> Result<(String, String, String), (StatusCode, &'static str)> {
    let obj = val
        .as_object()
        .ok_or((StatusCode::BAD_REQUEST, "Payload proyek harus berupa objek JSON."))?;

    if obj.get("schemaVersion").and_then(Value::as_u64) != Some(1) {
        return Err((StatusCode::BAD_REQUEST, "schemaVersion wajib bernilai 1."));
    }

    let title = obj
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().count() <= 100)
        .ok_or((StatusCode::BAD_REQUEST, "Judul proyek wajib 1-100 karakter."))?
        .to_string();

    let board = obj
        .get("board")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|b| ALLOWED_BOARDS.contains(b))
        .ok_or((StatusCode::BAD_REQUEST, "Board proyek tidak diizinkan."))?
        .to_string();

    let sketch = obj
        .get("sketch")
        .and_then(Value::as_str)
        .ok_or((StatusCode::BAD_REQUEST, "Field sketch wajib berupa string."))?;
    if sketch.len() > MAX_SKETCH_BYTES {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "Ukuran sketch melebihi batas 64 KB."));
    }

    let circuit = obj
        .get("circuit")
        .and_then(Value::as_object)
        .ok_or((StatusCode::BAD_REQUEST, "Field circuit wajib berupa objek."))?;
    if !circuit.get("components").map_or(false, Value::is_array)
        || !circuit.get("wires").map_or(false, Value::is_array)
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "circuit.components dan circuit.wires wajib berupa array.",
        ));
    }

    let serialized = serde_json::to_string(val)
        .map_err(|_| (StatusCode::BAD_REQUEST, "Gagal menyerialisasi proyek."))?;
    if serialized.len() > MAX_PROJECT_BYTES {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "Ukuran total proyek melebihi batas 256 KB.",
        ));
    }

    Ok((title, board, serialized))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCreateResponse {
    pub slug: String,
    pub share_url: String,
    pub edit_token: String,
    pub visibility: String,
    pub owner_kind: &'static str,
    pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGetResponse {
    pub slug: String,
    pub title: String,
    pub board: String,
    pub views: i64,
    pub visibility: String,
    pub is_owner: bool,
    pub can_edit: bool,
    pub owner_kind: &'static str,
    pub owner_name: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub project: Value,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub slug: String,
    pub title: String,
    pub board: String,
    pub visibility: String,
    pub views: i64,
    pub owner_kind: &'static str,
    pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyProjectsResponse {
    pub isolation_mode: &'static str,
    pub account_projects: Vec<ProjectSummary>,
    pub guest_projects: Vec<ProjectSummary>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUpdateResponse {
    pub slug: String,
    pub title: String,
    pub board: String,
    pub visibility: String,
    pub updated_at: String,
}

#[derive(Serialize)]
pub struct ApiError {
    pub error: &'static str,
}

fn api_err(status: StatusCode, msg: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { error: msg }))
}

pub(crate) fn edit_token_hash_from_headers(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-edit-token")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(sha256_hex)
}

pub(crate) fn is_authorized_for_project(
    expected_token_hash: &str,
    owner_id: Option<&str>,
    guest_id_hash: Option<&str>,
    caller_user: Option<&AuthUser>,
    caller_guest_hash: Option<&str>,
    provided_token_hash: Option<&str>,
) -> bool {
    if let Some(u) = caller_user {
        if u.is_superadmin() {
            return true;
        }
        if owner_id == Some(u.id.as_str()) {
            return true;
        }
    }
    if owner_id.is_none() {
        if let (Some(expected_g), Some(provided_g)) = (guest_id_hash, caller_guest_hash) {
            if const_time_eq(expected_g, provided_g) {
                return true;
            }
        }
    }
    if let Some(tok_h) = provided_token_hash {
        if const_time_eq(expected_token_hash, tok_h) {
            return true;
        }
    }
    false
}

pub async fn create_project_handler(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(payload): Json<Value>,
) -> Result<Response, (StatusCode, Json<ApiError>)> {
    let caller = resolve_caller(&state, &headers);
    let ip = extract_client_ip(&headers, Some(addr.ip()));

    let (share_on, guest_on, project_limit) = state.projects.with_conn(|conn| {
        (
            get_bool_setting(conn, "flag_public_share_enabled", &state.master_key, true),
            get_bool_setting(conn, "flag_guest_projects_enabled", &state.master_key, true),
            get_usize_setting(conn, "rate_project_per_hour", &state.master_key, 15, 1, 500),
        )
    });
    if !share_on {
        return Err(api_err(
            StatusCode::SERVICE_UNAVAILABLE,
            "Fitur simpan/bagikan proyek sedang dinonaktifkan sementara oleh admin.",
        ));
    }
    if caller.user.is_none() && !guest_on {
        return Err(api_err(
            StatusCode::UNAUTHORIZED,
            "Silakan masuk terlebih dahulu untuk menyimpan proyek ke server.",
        ));
    }
    if !state.project_limiter.allow_with_limit(&ip, project_limit) {
        return Err(api_err(
            StatusCode::TOO_MANY_REQUESTS,
            "Batas pembuatan link proyek per jam tercapai.",
        ));
    }

    let requested_vis = headers
        .get("x-project-visibility")
        .and_then(|v| v.to_str().ok())
        .or_else(|| payload.get("visibility").and_then(Value::as_str));
    let visibility = parse_visibility(requested_vis).map_err(|(s, m)| api_err(s, m))?;

    let (title, board, serialized) =
        validate_project_payload(&payload).map_err(|(s, m)| api_err(s, m))?;

    let edit_token = Uuid::new_v4().simple().to_string();
    let token_hash = sha256_hex(&edit_token);
    let now = now_iso_utc();

    let (owner_id, guest_hash_opt, set_guest_cookie, owner_kind) = match &caller.user {
        Some(u) => (Some(u.id.as_str()), None, None, "account"),
        None => {
            let (gh, cookie) = resolve_or_issue_guest(&headers);
            (None, Some(gh), cookie, "guest-device")
        }
    };

    let slug = insert_project(
        &state.projects,
        &title,
        &board,
        &serialized,
        &token_hash,
        owner_id,
        guest_hash_opt.as_deref(),
        visibility,
        &now,
    )
    .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal menyimpan proyek."))?;

    let mut resp = (
        StatusCode::CREATED,
        Json(ProjectCreateResponse {
            share_url: format!("/p/{slug}"),
            slug,
            edit_token,
            visibility: visibility.to_string(),
            owner_kind,
            updated_at: now,
        }),
    )
        .into_response();
    if let Some(cookie) = set_guest_cookie {
        resp.headers_mut().append(header::SET_COOKIE, cookie);
    }
    Ok(resp)
}

#[allow(clippy::too_many_arguments)]
fn insert_project(
    store: &ProjectStore,
    title: &str,
    board: &str,
    payload_json: &str,
    token_hash: &str,
    owner_id: Option<&str>,
    guest_id_hash: Option<&str>,
    visibility: &str,
    now: &str,
) -> rusqlite::Result<String> {
    let conn = store.conn.lock().unwrap_or_else(|e| e.into_inner());
    for _ in 0..5 {
        let slug = gen_slug();
        let res = conn.execute(
            "INSERT INTO projects (slug, title, board, payload_json, edit_token_hash, views, guest_id_hash, owner_id, visibility, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8, ?9, ?9)",
            params![slug, title, board, payload_json, token_hash, guest_id_hash, owner_id, visibility, now],
        );
        match res {
            Ok(_) => return Ok(slug),
            Err(rusqlite::Error::SqliteFailure(err, _))
                if err.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                continue;
            }
            Err(e) => return Err(e),
        }
    }
    Err(rusqlite::Error::StatementChangedRows(0))
}

pub async fn list_my_projects_handler(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
) -> Response {
    let caller = resolve_caller(&state, &headers);
    let mut new_guest_cookie = None;
    let guest_hash_opt = match (&caller.user, caller.guest_id_hash) {
        (_, Some(gh)) => Some(gh),
        (None, None) => {
            let (gh, cookie) = resolve_or_issue_guest(&headers);
            new_guest_cookie = cookie;
            Some(gh)
        }
        (Some(_), None) => None,
    };

    let (account_projects, guest_projects) = state.projects.with_conn(|conn| {
        let acct = match &caller.user {
            Some(u) => query_project_summaries(
                conn,
                "SELECT slug, title, board, visibility, views, updated_at
                 FROM projects WHERE owner_id = ?1 ORDER BY updated_at DESC LIMIT 100",
                &u.id,
                "account",
            ),
            None => Vec::new(),
        };
        let guest = match &guest_hash_opt {
            Some(gh) => query_project_summaries(
                conn,
                "SELECT slug, title, board, visibility, views, updated_at
                 FROM projects WHERE guest_id_hash = ?1 AND owner_id IS NULL ORDER BY updated_at DESC LIMIT 100",
                gh,
                "guest-device",
            ),
            None => Vec::new(),
        };
        (acct, guest)
    });

    let mut resp = Json(MyProjectsResponse {
        isolation_mode: "cookie-device-token",
        account_projects,
        guest_projects,
    })
    .into_response();
    if let Some(cookie) = new_guest_cookie {
        resp.headers_mut().append(header::SET_COOKIE, cookie);
    }
    resp
}

fn query_project_summaries(
    conn: &Connection,
    sql: &str,
    param: &str,
    owner_kind: &'static str,
) -> Vec<ProjectSummary> {
    let mut out = Vec::new();
    let Ok(mut stmt) = conn.prepare(sql) else {
        return out;
    };
    let Ok(rows) = stmt.query_map(params![param], |r| {
        Ok(ProjectSummary {
            slug: r.get(0)?,
            title: r.get(1)?,
            board: r.get(2)?,
            visibility: r.get(3)?,
            views: r.get(4)?,
            owner_kind,
            updated_at: r.get(5)?,
        })
    }) else {
        return out;
    };
    for item in rows.flatten() {
        out.push(item);
    }
    out
}

pub async fn claim_guest_projects_handler(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let caller = resolve_caller(&state, &headers);
    let user = caller
        .user
        .ok_or_else(|| api_err(StatusCode::UNAUTHORIZED, "Silakan masuk untuk mengklaim proyek perangkat ini."))?;
    let Some(guest_hash) = caller.guest_id_hash else {
        return Ok(Json(serde_json::json!({ "claimed": 0 })));
    };
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    let now = now_iso_utc();
    let claimed = state.projects.with_conn(|conn| {
        let _ = conn.execute(
            "UPDATE feed_posts SET author_id = ?1, author_name = ?2, updated_at = ?3
             WHERE slug IN (
                 SELECT slug FROM projects WHERE guest_id_hash = ?4 AND owner_id IS NULL
             )",
            params![user.id, user.name, now, guest_hash],
        );
        let count = conn
            .execute(
                "UPDATE projects SET owner_id = ?1, guest_id_hash = NULL, updated_at = ?2
                 WHERE guest_id_hash = ?3 AND owner_id IS NULL",
                params![user.id, now, guest_hash],
            )
            .unwrap_or(0);
        if count > 0 {
            let detail = serde_json::json!({ "claimed": count }).to_string();
            record_audit(conn, Some(&user.id), Some(&user.email), "projects.claim_guest", None, Some(&detail), Some(&ip), &now);
        }
        count
    });
    Ok(Json(serde_json::json!({ "claimed": claimed })))
}

pub async fn get_project_handler(
    State(state): State<crate::AppState>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Json<ProjectGetResponse>, (StatusCode, Json<ApiError>)> {
    let slug = slug.trim().to_string();
    if slug.is_empty() || slug.len() > 32 {
        return Err(api_err(StatusCode::BAD_REQUEST, "Slug proyek tidak valid."));
    }
    let caller = resolve_caller(&state, &headers);
    let provided_tok_h = edit_token_hash_from_headers(&headers);

    let outcome = fetch_project_with_access(
        &state.projects,
        &slug,
        caller.user.as_ref(),
        caller.guest_id_hash.as_deref(),
        provided_tok_h.as_deref(),
    )
    .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal membaca database."))?;

    match outcome {
        FetchOutcome::NotFound => Err(api_err(StatusCode::NOT_FOUND, "Proyek tidak ditemukan.")),
        FetchOutcome::PrivateForbidden => Err(api_err(
            StatusCode::FORBIDDEN,
            "Proyek ini bersifat privat. Buka dari perangkat atau akun pemiliknya.",
        )),
        FetchOutcome::Ok(resp) => Ok(Json(resp)),
    }
}

enum FetchOutcome {
    NotFound,
    PrivateForbidden,
    Ok(ProjectGetResponse),
}

fn fetch_project_with_access(
    store: &ProjectStore,
    slug: &str,
    caller_user: Option<&AuthUser>,
    caller_guest_hash: Option<&str>,
    provided_token_hash: Option<&str>,
) -> rusqlite::Result<FetchOutcome> {
    let conn = store.conn.lock().unwrap_or_else(|e| e.into_inner());
    let row = conn
        .query_row(
            "SELECT p.slug, p.title, p.board, p.views, p.created_at, p.updated_at,
                    p.payload_json, p.edit_token_hash, p.owner_id, p.guest_id_hash,
                    p.visibility, u.name
             FROM projects p
             LEFT JOIN users u ON u.id = p.owner_id
             WHERE p.slug = ?1",
            params![slug],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, Option<String>>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, Option<String>>(11)?,
                ))
            },
        )
        .optional()?;

    let Some((
        slug,
        title,
        board,
        views,
        created_at,
        updated_at,
        payload_json,
        expected_tok_h,
        owner_id,
        guest_id_hash,
        visibility,
        owner_name,
    )) = row
    else {
        return Ok(FetchOutcome::NotFound);
    };

    let can_edit = is_authorized_for_project(
        &expected_tok_h,
        owner_id.as_deref(),
        guest_id_hash.as_deref(),
        caller_user,
        caller_guest_hash,
        provided_token_hash,
    );

    if visibility == "private" && !can_edit {
        return Ok(FetchOutcome::PrivateForbidden);
    }

    conn.execute(
        "UPDATE projects SET views = views + 1 WHERE slug = ?1",
        params![slug],
    )?;

    let owner_kind = if owner_id.is_some() {
        "account"
    } else {
        "guest-device"
    };
    let project: Value = serde_json::from_str(&payload_json).unwrap_or(Value::Null);
    Ok(FetchOutcome::Ok(ProjectGetResponse {
        slug,
        title,
        board,
        views: views + 1,
        visibility,
        is_owner: can_edit,
        can_edit,
        owner_kind,
        owner_name,
        created_at,
        updated_at,
        project,
    }))
}

pub async fn update_project_handler(
    State(state): State<crate::AppState>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Result<Json<ProjectUpdateResponse>, (StatusCode, Json<ApiError>)> {
    let caller = resolve_caller(&state, &headers);
    let provided_tok_h = edit_token_hash_from_headers(&headers);
    if caller.user.is_none() && caller.guest_id_hash.is_none() && provided_tok_h.is_none() {
        return Err(api_err(
            StatusCode::UNAUTHORIZED,
            "Token perangkat, login akun, atau header X-Edit-Token wajib ada.",
        ));
    }

    let next_vis_opt = headers
        .get("x-project-visibility")
        .and_then(|v| v.to_str().ok())
        .or_else(|| payload.get("visibility").and_then(Value::as_str));
    let next_vis = match next_vis_opt {
        Some(v) => Some(parse_visibility(Some(v)).map_err(|(s, m)| api_err(s, m))?),
        None => None,
    };

    let (title, board, serialized) =
        validate_project_payload(&payload).map_err(|(s, m)| api_err(s, m))?;
    let now = now_iso_utc();

    let updated = update_project_row(
        &state.projects,
        slug.trim(),
        caller.user.as_ref(),
        caller.guest_id_hash.as_deref(),
        provided_tok_h.as_deref(),
        &title,
        &board,
        &serialized,
        next_vis,
        &now,
    )
    .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal memperbarui proyek."))?;

    match updated {
        UpdateOutcome::NotFound => Err(api_err(StatusCode::NOT_FOUND, "Proyek tidak ditemukan.")),
        UpdateOutcome::Forbidden => Err(api_err(
            StatusCode::FORBIDDEN,
            "Anda tidak memiliki izin mengubah proyek ini.",
        )),
        UpdateOutcome::Updated(vis) => Ok(Json(ProjectUpdateResponse {
            slug: slug.trim().to_string(),
            title,
            board,
            visibility: vis,
            updated_at: now,
        })),
    }
}

enum UpdateOutcome {
    NotFound,
    Forbidden,
    Updated(String),
}

#[allow(clippy::too_many_arguments)]
fn update_project_row(
    store: &ProjectStore,
    slug: &str,
    caller_user: Option<&AuthUser>,
    caller_guest_hash: Option<&str>,
    provided_token_hash: Option<&str>,
    title: &str,
    board: &str,
    payload_json: &str,
    next_vis: Option<&str>,
    now: &str,
) -> rusqlite::Result<UpdateOutcome> {
    let conn = store.conn.lock().unwrap_or_else(|e| e.into_inner());
    let row: Option<(String, Option<String>, Option<String>, String)> = conn
        .query_row(
            "SELECT edit_token_hash, owner_id, guest_id_hash, visibility FROM projects WHERE slug = ?1",
            params![slug],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;

    let Some((expected_hash, owner_id, guest_id_hash, cur_vis)) = row else {
        return Ok(UpdateOutcome::NotFound);
    };
    if !is_authorized_for_project(
        &expected_hash,
        owner_id.as_deref(),
        guest_id_hash.as_deref(),
        caller_user,
        caller_guest_hash,
        provided_token_hash,
    ) {
        return Ok(UpdateOutcome::Forbidden);
    }

    let final_vis = next_vis.unwrap_or(&cur_vis);
    conn.execute(
        "UPDATE projects SET title = ?1, board = ?2, payload_json = ?3, visibility = ?4, updated_at = ?5 WHERE slug = ?6",
        params![title, board, payload_json, final_vis, now, slug],
    )?;
    if final_vis != "public" {
        crate::community::delete_feed_post_cascade(&conn, slug);
    }
    if final_vis == "private" {
        let _ = conn.execute(
            "DELETE FROM class_projects WHERE project_slug = ?1",
            params![slug],
        );
    }
    Ok(UpdateOutcome::Updated(final_vis.to_string()))
}

#[derive(Deserialize)]
pub struct VisibilityPatchBody {
    pub visibility: String,
}

pub async fn patch_visibility_handler(
    State(state): State<crate::AppState>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Json(body): Json<VisibilityPatchBody>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let vis = parse_visibility(Some(&body.visibility)).map_err(|(s, m)| api_err(s, m))?;
    let caller = resolve_caller(&state, &headers);
    let provided_tok_h = edit_token_hash_from_headers(&headers);
    let now = now_iso_utc();

    let res = state.projects.with_conn(|conn| {
        let row: Option<(String, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT edit_token_hash, owner_id, guest_id_hash FROM projects WHERE slug = ?1",
                params![slug.trim()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();
        let Some((expected_hash, owner_id, guest_id_hash)) = row else {
            return UpdateOutcome::NotFound;
        };
        if !is_authorized_for_project(
            &expected_hash,
            owner_id.as_deref(),
            guest_id_hash.as_deref(),
            caller.user.as_ref(),
            caller.guest_id_hash.as_deref(),
            provided_tok_h.as_deref(),
        ) {
            return UpdateOutcome::Forbidden;
        }
        let _ = conn.execute(
            "UPDATE projects SET visibility = ?1, updated_at = ?2 WHERE slug = ?3",
            params![vis, now, slug.trim()],
        );
        if vis != "public" {
            crate::community::delete_feed_post_cascade(conn, slug.trim());
        }
        if vis == "private" {
            let _ = conn.execute(
                "DELETE FROM class_projects WHERE project_slug = ?1",
                params![slug.trim()],
            );
        }
        UpdateOutcome::Updated(vis.to_string())
    });

    match res {
        UpdateOutcome::NotFound => Err(api_err(StatusCode::NOT_FOUND, "Proyek tidak ditemukan.")),
        UpdateOutcome::Forbidden => Err(api_err(
            StatusCode::FORBIDDEN,
            "Anda tidak memiliki izin mengubah visibilitas proyek ini.",
        )),
        UpdateOutcome::Updated(v) => Ok(Json(serde_json::json!({ "slug": slug.trim(), "visibility": v }))),
    }
}

pub async fn delete_project_handler(
    State(state): State<crate::AppState>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let caller = resolve_caller(&state, &headers);
    let provided_tok_h = edit_token_hash_from_headers(&headers);
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    let now = now_iso_utc();

    let res = state.projects.with_conn(|conn| {
        let row: Option<(String, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT edit_token_hash, owner_id, guest_id_hash FROM projects WHERE slug = ?1",
                params![slug.trim()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();
        let Some((expected_hash, owner_id, guest_id_hash)) = row else {
            return UpdateOutcome::NotFound;
        };
        if !is_authorized_for_project(
            &expected_hash,
            owner_id.as_deref(),
            guest_id_hash.as_deref(),
            caller.user.as_ref(),
            caller.guest_id_hash.as_deref(),
            provided_tok_h.as_deref(),
        ) {
            return UpdateOutcome::Forbidden;
        }
        crate::community::delete_feed_post_cascade(conn, slug.trim());
        let _ = conn.execute(
            "DELETE FROM class_projects WHERE project_slug = ?1",
            params![slug.trim()],
        );
        let _ = conn.execute("DELETE FROM projects WHERE slug = ?1", params![slug.trim()]);
        if let Some(u) = &caller.user {
            record_audit(conn, Some(&u.id), Some(&u.email), "project.delete", Some(slug.trim()), None, Some(&ip), &now);
        }
        UpdateOutcome::Updated(String::new())
    });

    match res {
        UpdateOutcome::NotFound => Err(api_err(StatusCode::NOT_FOUND, "Proyek tidak ditemukan.")),
        UpdateOutcome::Forbidden => Err(api_err(
            StatusCode::FORBIDDEN,
            "Anda tidak memiliki izin menghapus proyek ini.",
        )),
        UpdateOutcome::Updated(_) => Ok(Json(serde_json::json!({ "ok": true }))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::MasterKey;
    use crate::settings::{list_admin_settings, upsert_setting};
    use serde_json::json;

    fn sample_project(title: &str) -> Value {
        json!({
            "schemaVersion": 1,
            "title": title,
            "board": "arduino:avr:uno",
            "sketch": "void setup(){} void loop(){}",
            "libraries": [],
            "circuit": {
                "viewport": { "x": 0, "y": 0, "zoom": 1.0 },
                "components": [],
                "wires": []
            }
        })
    }

    #[test]
    fn isolates_guests_and_enforces_private_visibility() {
        let store = ProjectStore::open_in_memory().unwrap();
        let val_a = sample_project("Proyek Perangkat A");
        let (ta, ba, ja) = validate_project_payload(&val_a).unwrap();
        let dev_a = sha256_hex("guest-device-A");
        let dev_b = sha256_hex("guest-device-B");
        let slug_a = insert_project(
            &store, &ta, &ba, &ja, &sha256_hex("tok-a"),
            None, Some(&dev_a), "private", "2026-12-20T10:00:00Z",
        ).unwrap();

        let val_b = sample_project("Proyek Perangkat B");
        let (tb, bb, jb) = validate_project_payload(&val_b).unwrap();
        let slug_b = insert_project(
            &store, &tb, &bb, &jb, &sha256_hex("tok-b"),
            None, Some(&dev_b), "unlisted", "2026-12-20T10:01:00Z",
        ).unwrap();

        // Daftar milik perangkat A tidak memuat proyek B (dan sebaliknya)
        let list_a = store.with_conn(|c| {
            query_project_summaries(
                c,
                "SELECT slug, title, board, visibility, views, updated_at FROM projects WHERE guest_id_hash = ?1 AND owner_id IS NULL",
                &dev_a,
                "guest-device",
            )
        });
        assert_eq!(list_a.len(), 1);
        assert_eq!(list_a[0].slug, slug_a);

        // Perangkat B tidak boleh membaca atau mengedit proyek privat A
        let read_by_b = fetch_project_with_access(&store, &slug_a, None, Some(&dev_b), None).unwrap();
        assert!(matches!(read_by_b, FetchOutcome::PrivateForbidden));
        let edit_by_b = update_project_row(
            &store, &slug_a, None, Some(&dev_b), None, "Hack", &ba, &ja, None, "2026-12-20T10:02:00Z",
        ).unwrap();
        assert!(matches!(edit_by_b, UpdateOutcome::Forbidden));

        // Perangkat A boleh membaca & mengedit proyeknya sendiri tanpa X-Edit-Token
        let read_by_a = fetch_project_with_access(&store, &slug_a, None, Some(&dev_a), None).unwrap();
        assert!(matches!(read_by_a, FetchOutcome::Ok(ref r) if r.can_edit && r.views == 1));
        let edit_by_a = update_project_row(
            &store, &slug_a, None, Some(&dev_a), None, "Proyek A v2", &ba, &ja, Some("public"), "2026-12-20T10:03:00Z",
        ).unwrap();
        assert!(matches!(edit_by_a, UpdateOutcome::Updated(ref v) if v == "public"));

        // Proyek unlisted B tetap bisa dilihat publik lewat link, tapi tidak bisa diubah oleh A
        let read_b_by_a = fetch_project_with_access(&store, &slug_b, None, Some(&dev_a), None).unwrap();
        assert!(matches!(read_b_by_a, FetchOutcome::Ok(ref r) if !r.can_edit));
    }

    #[test]
    fn validates_and_crud_projects_with_token_guard() {
        let store = ProjectStore::open_in_memory().unwrap();
        let val = sample_project("Blink LED");
        let (title, board, json_str) = validate_project_payload(&val).unwrap();
        let token = "secret-edit-token";
        let hash = sha256_hex(token);
        let slug = insert_project(&store, &title, &board, &json_str, &hash, None, None, "unlisted", "2026-12-19T15:00:00Z").unwrap();

        let fetched = fetch_project_with_access(&store, &slug, None, None, None).unwrap();
        assert!(matches!(fetched, FetchOutcome::Ok(ref r) if r.views == 1 && r.title == "Blink LED"));

        let bad_update = update_project_row(&store, &slug, None, None, Some(&sha256_hex("wrong")), "New", &board, &json_str, None, "2026-12-19T15:01:00Z").unwrap();
        assert!(matches!(bad_update, UpdateOutcome::Forbidden));

        let val2 = sample_project("Blink LED v2");
        let (t2, b2, j2) = validate_project_payload(&val2).unwrap();
        let ok_update = update_project_row(&store, &slug, None, None, Some(&hash), &t2, &b2, &j2, None, "2026-12-19T15:02:00Z").unwrap();
        assert!(matches!(ok_update, UpdateOutcome::Updated(_)));

        let fetched2 = fetch_project_with_access(&store, &slug, None, None, None).unwrap();
        assert!(matches!(fetched2, FetchOutcome::Ok(ref r) if r.views == 2 && r.title == "Blink LED v2"));
    }

    #[test]
    fn masks_encrypted_settings_and_rejects_invalid_payload() {
        let store = ProjectStore::open_in_memory().unwrap();
        let master = MasterKey::test_key();
        store.with_conn(|c| {
            upsert_setting(c, "oauth_google_client_secret", Some("dummy-oauth-test-9876"), &master, "admin@test", "2026-12-20T10:00:00Z").unwrap();
            let list = list_admin_settings(c, &master);
            let sec = list.iter().find(|i| i.key == "oauth_google_client_secret").unwrap();
            assert!(sec.has_value);
            assert!(sec.value.is_none());
            assert_eq!(sec.masked, "••••9876");
        });

        let mut bad = sample_project("");
        assert_eq!(validate_project_payload(&bad).unwrap_err().0, StatusCode::BAD_REQUEST);
        bad["title"] = json!("Valid");
        bad["schemaVersion"] = json!(2);
        assert_eq!(validate_project_payload(&bad).unwrap_err().0, StatusCode::BAD_REQUEST);
    }
}

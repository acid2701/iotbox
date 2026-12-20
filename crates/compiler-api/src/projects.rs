use axum::{
    extract::{ConnectInfo, Path as AxumPath, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    net::SocketAddr,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

use crate::compiler::{extract_client_ip, ALLOWED_BOARDS, MAX_SKETCH_BYTES};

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
             created_at TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_projects_created_at ON projects(created_at);",
    )
}

fn now_iso_utc() -> String {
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

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}

fn const_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn gen_slug() -> String {
    Uuid::new_v4().simple().to_string()[..8].to_string()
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
    pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGetResponse {
    pub slug: String,
    pub title: String,
    pub board: String,
    pub views: i64,
    pub created_at: String,
    pub updated_at: String,
    pub project: Value,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUpdateResponse {
    pub slug: String,
    pub title: String,
    pub board: String,
    pub updated_at: String,
}

#[derive(Serialize)]
pub struct ApiError {
    pub error: &'static str,
}

fn api_err(status: StatusCode, msg: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { error: msg }))
}

pub async fn create_project_handler(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(payload): Json<Value>,
) -> Result<(StatusCode, Json<ProjectCreateResponse>), (StatusCode, Json<ApiError>)> {
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    if !state.project_limiter.allow(&ip) {
        return Err(api_err(
            StatusCode::TOO_MANY_REQUESTS,
            "Batas pembuatan link proyek per jam tercapai.",
        ));
    }

    let (title, board, serialized) =
        validate_project_payload(&payload).map_err(|(s, m)| api_err(s, m))?;

    let edit_token = Uuid::new_v4().simple().to_string();
    let token_hash = sha256_hex(&edit_token);
    let now = now_iso_utc();

    let slug = insert_project(&state.projects, &title, &board, &serialized, &token_hash, &now)
        .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal menyimpan proyek."))?;

    Ok((
        StatusCode::CREATED,
        Json(ProjectCreateResponse {
            share_url: format!("/p/{slug}"),
            slug,
            edit_token,
            updated_at: now,
        }),
    ))
}

fn insert_project(
    store: &ProjectStore,
    title: &str,
    board: &str,
    payload_json: &str,
    token_hash: &str,
    now: &str,
) -> rusqlite::Result<String> {
    let conn = store.conn.lock().unwrap_or_else(|e| e.into_inner());
    for _ in 0..5 {
        let slug = gen_slug();
        let res = conn.execute(
            "INSERT INTO projects (slug, title, board, payload_json, edit_token_hash, views, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?6)",
            params![slug, title, board, payload_json, token_hash, now],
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

pub async fn get_project_handler(
    State(state): State<crate::AppState>,
    AxumPath(slug): AxumPath<String>,
) -> Result<Json<ProjectGetResponse>, (StatusCode, Json<ApiError>)> {
    let slug = slug.trim().to_string();
    if slug.is_empty() || slug.len() > 32 {
        return Err(api_err(StatusCode::BAD_REQUEST, "Slug proyek tidak valid."));
    }

    let row = fetch_and_count_project(&state.projects, &slug)
        .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal membaca database."))?
        .ok_or_else(|| api_err(StatusCode::NOT_FOUND, "Proyek tidak ditemukan."))?;

    Ok(Json(row))
}

fn fetch_and_count_project(
    store: &ProjectStore,
    slug: &str,
) -> rusqlite::Result<Option<ProjectGetResponse>> {
    let conn = store.conn.lock().unwrap_or_else(|e| e.into_inner());
    conn.execute(
        "UPDATE projects SET views = views + 1 WHERE slug = ?1",
        params![slug],
    )?;
    let row = conn
        .query_row(
            "SELECT slug, title, board, views, created_at, updated_at, payload_json
             FROM projects WHERE slug = ?1",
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
                ))
            },
        )
        .optional()?;

    match row {
        None => Ok(None),
        Some((slug, title, board, views, created_at, updated_at, payload_json)) => {
            let project: Value = serde_json::from_str(&payload_json).unwrap_or(Value::Null);
            Ok(Some(ProjectGetResponse {
                slug,
                title,
                board,
                views,
                created_at,
                updated_at,
                project,
            }))
        }
    }
}

pub async fn update_project_handler(
    State(state): State<crate::AppState>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Result<Json<ProjectUpdateResponse>, (StatusCode, Json<ApiError>)> {
    let token = headers
        .get("x-edit-token")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| api_err(StatusCode::UNAUTHORIZED, "Header X-Edit-Token wajib diisi."))?;

    let (title, board, serialized) =
        validate_project_payload(&payload).map_err(|(s, m)| api_err(s, m))?;
    let provided_hash = sha256_hex(token);
    let now = now_iso_utc();

    let updated = update_project_row(
        &state.projects,
        slug.trim(),
        &provided_hash,
        &title,
        &board,
        &serialized,
        &now,
    )
    .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal memperbarui proyek."))?;

    match updated {
        UpdateOutcome::NotFound => Err(api_err(StatusCode::NOT_FOUND, "Proyek tidak ditemukan.")),
        UpdateOutcome::Forbidden => Err(api_err(StatusCode::FORBIDDEN, "Token edit tidak cocok.")),
        UpdateOutcome::Updated => Ok(Json(ProjectUpdateResponse {
            slug: slug.trim().to_string(),
            title,
            board,
            updated_at: now,
        })),
    }
}

enum UpdateOutcome {
    NotFound,
    Forbidden,
    Updated,
}

fn update_project_row(
    store: &ProjectStore,
    slug: &str,
    provided_hash: &str,
    title: &str,
    board: &str,
    payload_json: &str,
    now: &str,
) -> rusqlite::Result<UpdateOutcome> {
    let conn = store.conn.lock().unwrap_or_else(|e| e.into_inner());
    let stored_hash: Option<String> = conn
        .query_row(
            "SELECT edit_token_hash FROM projects WHERE slug = ?1",
            params![slug],
            |r| r.get(0),
        )
        .optional()?;

    let Some(expected_hash) = stored_hash else {
        return Ok(UpdateOutcome::NotFound);
    };
    if !const_time_eq(&expected_hash, provided_hash) {
        return Ok(UpdateOutcome::Forbidden);
    }

    conn.execute(
        "UPDATE projects SET title = ?1, board = ?2, payload_json = ?3, updated_at = ?4 WHERE slug = ?5",
        params![title, board, payload_json, now, slug],
    )?;
    Ok(UpdateOutcome::Updated)
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn validates_and_crud_projects_with_token_guard() {
        let store = ProjectStore::open_in_memory().unwrap();
        let val = sample_project("Blink LED");
        let (title, board, json_str) = validate_project_payload(&val).unwrap();
        let token = "secret-edit-token";
        let hash = sha256_hex(token);
        let slug = insert_project(&store, &title, &board, &json_str, &hash, "2026-12-19T15:00:00Z").unwrap();

        let fetched = fetch_and_count_project(&store, &slug).unwrap().unwrap();
        assert_eq!(fetched.views, 1);
        assert_eq!(fetched.title, "Blink LED");

        let bad_update = update_project_row(&store, &slug, &sha256_hex("wrong"), "New", &board, &json_str, "2026-12-19T15:01:00Z").unwrap();
        assert!(matches!(bad_update, UpdateOutcome::Forbidden));

        let val2 = sample_project("Blink LED v2");
        let (t2, b2, j2) = validate_project_payload(&val2).unwrap();
        let ok_update = update_project_row(&store, &slug, &hash, &t2, &b2, &j2, "2026-12-19T15:02:00Z").unwrap();
        assert!(matches!(ok_update, UpdateOutcome::Updated));

        let fetched2 = fetch_and_count_project(&store, &slug).unwrap().unwrap();
        assert_eq!(fetched2.views, 2);
        assert_eq!(fetched2.title, "Blink LED v2");
    }

    #[test]
    fn rejects_invalid_project_payload() {
        let mut bad = sample_project("");
        assert_eq!(validate_project_payload(&bad).unwrap_err().0, StatusCode::BAD_REQUEST);
        bad["title"] = json!("Valid");
        bad["schemaVersion"] = json!(2);
        assert_eq!(validate_project_payload(&bad).unwrap_err().0, StatusCode::BAD_REQUEST);
    }
}

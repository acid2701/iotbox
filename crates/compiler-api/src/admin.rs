use axum::{
    extract::{ConnectInfo, Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::net::SocketAddr;

use crate::{
    auth::{resolve_caller, unix_now, AuthUser},
    compiler::extract_client_ip,
    projects::{now_iso_utc, ApiError},
    settings::{
        find_setting_def, list_admin_settings, list_audit_logs, oauth_provider_ready, record_audit,
        upsert_setting, AdminSettingItem, AuditLogItem,
    },
    AppState,
};

fn err(status: StatusCode, msg: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { error: msg }))
}

fn require_superadmin(state: &AppState, headers: &HeaderMap) -> Result<AuthUser, (StatusCode, Json<ApiError>)> {
    let caller = resolve_caller(state, headers);
    let user = caller
        .user
        .ok_or_else(|| err(StatusCode::UNAUTHORIZED, "Silakan masuk sebagai superadmin."))?;
    if !user.is_superadmin() {
        return Err(err(StatusCode::FORBIDDEN, "Akses hanya untuk superadmin."));
    }
    Ok(user)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminOverviewResponse {
    pub total_users: i64,
    pub active_sessions: i64,
    pub total_projects: i64,
    pub private_projects: i64,
    pub unlisted_projects: i64,
    pub public_projects: i64,
    pub guest_projects: i64,
    pub total_views: i64,
    pub total_audit_logs: i64,
    pub oauth_google_ready: bool,
    pub oauth_github_ready: bool,
    pub master_key_configured: bool,
}

pub async fn admin_overview_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AdminOverviewResponse>, (StatusCode, Json<ApiError>)> {
    let _admin = require_superadmin(&state, &headers)?;
    let now_ts = unix_now();
    let res = state.projects.with_conn(|conn| {
        let q1 = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
        let active_sessions: i64 = conn
            .query_row("SELECT COUNT(*) FROM sessions WHERE expires_at > ?1", params![now_ts], |r| r.get(0))
            .unwrap_or(0);
        AdminOverviewResponse {
            total_users: q1("SELECT COUNT(*) FROM users"),
            active_sessions,
            total_projects: q1("SELECT COUNT(*) FROM projects"),
            private_projects: q1("SELECT COUNT(*) FROM projects WHERE visibility = 'private'"),
            unlisted_projects: q1("SELECT COUNT(*) FROM projects WHERE visibility = 'unlisted'"),
            public_projects: q1("SELECT COUNT(*) FROM projects WHERE visibility = 'public'"),
            guest_projects: q1("SELECT COUNT(*) FROM projects WHERE owner_id IS NULL"),
            total_views: q1("SELECT COALESCE(SUM(views), 0) FROM projects"),
            total_audit_logs: q1("SELECT COUNT(*) FROM audit_logs"),
            oauth_google_ready: oauth_provider_ready(conn, "google", &state.master_key),
            oauth_github_ready: oauth_provider_ready(conn, "github", &state.master_key),
            master_key_configured: state.master_key.configured,
        }
    });
    Ok(Json(res))
}

#[derive(Deserialize)]
pub struct AdminUsersQuery {
    pub q: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUserItem {
    pub id: String,
    pub email: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub provider: String,
    pub role: String,
    pub disabled: bool,
    pub project_count: i64,
    pub created_at: String,
    pub last_login_at: String,
}

pub async fn admin_list_users_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AdminUsersQuery>,
) -> Result<Json<Vec<AdminUserItem>>, (StatusCode, Json<ApiError>)> {
    let _admin = require_superadmin(&state, &headers)?;
    let filter = query.q.unwrap_or_default().trim().to_ascii_lowercase();
    let users = state.projects.with_conn(|conn| {
        let mut out = Vec::new();
        let like = format!("%{filter}%");
        let mut stmt = conn
            .prepare(
                "SELECT u.id, u.email, u.name, u.avatar_url, u.provider, u.role, u.disabled,
                        (SELECT COUNT(*) FROM projects p WHERE p.owner_id = u.id) AS project_count,
                        u.created_at, u.last_login_at
                 FROM users u
                 WHERE (?1 = '' OR LOWER(u.email) LIKE ?2 OR LOWER(u.name) LIKE ?2)
                 ORDER BY u.last_login_at DESC
                 LIMIT 200",
            )
            .ok()?;
        let rows = stmt
            .query_map(params![filter, like], |r| {
                Ok(AdminUserItem {
                    id: r.get(0)?,
                    email: r.get(1)?,
                    name: r.get(2)?,
                    avatar_url: r.get(3)?,
                    provider: r.get(4)?,
                    role: r.get(5)?,
                    disabled: r.get::<_, i64>(6)? != 0,
                    project_count: r.get(7)?,
                    created_at: r.get(8)?,
                    last_login_at: r.get(9)?,
                })
            })
            .ok()?;
        for row in rows.flatten() {
            out.push(row);
        }
        Some(out)
    }).unwrap_or_default();
    Ok(Json(users))
}

#[derive(Deserialize)]
pub struct AdminUpdateUserBody {
    pub role: Option<String>,
    pub disabled: Option<bool>,
}

pub async fn admin_update_user_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    AxumPath(target_id): AxumPath<String>,
    Json(body): Json<AdminUpdateUserBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    let admin = require_superadmin(&state, &headers)?;
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    let now = now_iso_utc();

    if let Some(ref role) = body.role {
        if role != "user" && role != "superadmin" {
            return Err(err(StatusCode::BAD_REQUEST, "Role harus 'user' atau 'superadmin'."));
        }
    }

    let result = state.projects.with_conn(|conn| {
        apply_admin_user_update(
            conn,
            &admin.id,
            &admin.email,
            &target_id,
            body.role.as_deref(),
            body.disabled,
            &ip,
            &now,
        )
    });

    match result {
        Ok(()) => Ok(Json(json!({ "ok": true }))),
        Err((s, m)) => Err(err(s, m)),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminSettingsResponse {
    pub master_key_configured: bool,
    pub items: Vec<AdminSettingItem>,
}

pub async fn admin_get_settings_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AdminSettingsResponse>, (StatusCode, Json<ApiError>)> {
    let _admin = require_superadmin(&state, &headers)?;
    let items = state.projects.with_conn(|conn| list_admin_settings(conn, &state.master_key));
    Ok(Json(AdminSettingsResponse {
        master_key_configured: state.master_key.configured,
        items,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUpdateSettingsBody {
    pub values: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub clear_keys: Vec<String>,
}

pub async fn admin_update_settings_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<AdminUpdateSettingsBody>,
) -> Result<Json<AdminSettingsResponse>, (StatusCode, Json<ApiError>)> {
    let admin = require_superadmin(&state, &headers)?;
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    let now = now_iso_utc();

    for key in body.values.keys().chain(body.clear_keys.iter()) {
        if find_setting_def(key).is_none() {
            return Err(err(StatusCode::BAD_REQUEST, "Terdapat kunci pengaturan tidak valid."));
        }
    }

    // Validasi nilai angka batas rate limit sebelum menyimpan
    for (num_key, min, max) in [
        ("rate_compile_per_min", 1usize, 300usize),
        ("rate_project_per_hour", 1usize, 500usize),
    ] {
        if let Some(raw) = body.values.get(num_key) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                match trimmed.parse::<usize>() {
                    Ok(n) if n >= min && n <= max => {}
                    _ => return Err(err(StatusCode::BAD_REQUEST, "Nilai rate limit di luar rentang aman.")),
                }
            }
        }
    }

    let items = state.projects.with_conn(|conn| -> Result<Vec<AdminSettingItem>, &'static str> {
        let mut changed_keys: Vec<String> = Vec::new();
        for key in &body.clear_keys {
            upsert_setting(conn, key, None, &state.master_key, &admin.email, &now)?;
            changed_keys.push(format!("{key}:cleared"));
        }
        for (key, val) in &body.values {
            let def = find_setting_def(key).ok_or("Kunci pengaturan tidak valid.")?;
            if def.is_secret && val.trim().is_empty() {
                continue;
            }
            upsert_setting(conn, key, Some(val), &state.master_key, &admin.email, &now)?;
            changed_keys.push(if def.is_secret {
                format!("{key}:updated(encrypted)")
            } else {
                key.clone()
            });
        }
        if !changed_keys.is_empty() {
            let detail = json!({ "keys": changed_keys }).to_string();
            record_audit(
                conn,
                Some(&admin.id),
                Some(&admin.email),
                "admin.settings.update",
                Some("app_settings"),
                Some(&detail),
                Some(&ip),
                &now,
            );
        }
        Ok(list_admin_settings(conn, &state.master_key))
    });

    match items {
        Ok(list) => Ok(Json(AdminSettingsResponse {
            master_key_configured: state.master_key.configured,
            items: list,
        })),
        Err(m) => Err(err(StatusCode::INTERNAL_SERVER_ERROR, m)),
    }
}

#[derive(Deserialize)]
pub struct AuditQuery {
    pub limit: Option<usize>,
}

pub async fn admin_audit_logs_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AuditQuery>,
) -> Result<Json<Vec<AuditLogItem>>, (StatusCode, Json<ApiError>)> {
    let _admin = require_superadmin(&state, &headers)?;
    let lim = q.limit.unwrap_or(100);
    let logs = state
        .projects
        .with_conn(|conn| list_audit_logs(conn, lim).unwrap_or_default());
    Ok(Json(logs))
}

#[allow(clippy::too_many_arguments)]
fn apply_admin_user_update(
    conn: &rusqlite::Connection,
    admin_id: &str,
    admin_email: &str,
    target_id: &str,
    role: Option<&str>,
    disabled: Option<bool>,
    ip: &str,
    now: &str,
) -> Result<(), (StatusCode, &'static str)> {
    let existing: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT email, role, disabled FROM users WHERE id = ?1",
            params![target_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Gagal membaca pengguna."))?;
    let Some((target_email, cur_role, cur_disabled)) = existing else {
        return Err((StatusCode::NOT_FOUND, "Pengguna tidak ditemukan."));
    };

    let next_role = role.unwrap_or(&cur_role);
    let next_disabled = disabled.unwrap_or(cur_disabled != 0);

    if target_id == admin_id && (next_role != "superadmin" || next_disabled) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Tidak bisa menurunkan role atau menonaktifkan akun sendiri.",
        ));
    }

    if cur_role == "superadmin" && (next_role != "superadmin" || next_disabled) {
        let active_admins: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM users WHERE role = 'superadmin' AND disabled = 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if active_admins <= 1 {
            return Err((
                StatusCode::BAD_REQUEST,
                "Minimal harus ada satu superadmin aktif.",
            ));
        }
    }

    conn.execute(
        "UPDATE users SET role = ?1, disabled = ?2 WHERE id = ?3",
        params![next_role, if next_disabled { 1 } else { 0 }, target_id],
    )
    .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Gagal memperbarui pengguna."))?;

    if next_disabled {
        let _ = conn.execute("DELETE FROM sessions WHERE user_id = ?1", params![target_id]);
    }

    let detail = json!({
        "targetEmail": target_email,
        "role": next_role,
        "disabled": next_disabled,
    })
    .to_string();
    record_audit(
        conn,
        Some(admin_id),
        Some(admin_email),
        "admin.user.update",
        Some(target_id),
        Some(&detail),
        Some(ip),
        now,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::ProjectStore;

    fn seed_user(conn: &rusqlite::Connection, id: &str, email: &str, role: &str) {
        conn.execute(
            "INSERT INTO users (id, email, name, avatar_url, provider, provider_sub, role, disabled, created_at, last_login_at)
             VALUES (?1, ?2, ?1, NULL, 'google', ?1, ?3, 0, '2026-12-29T00:00:00Z', '2026-12-29T00:00:00Z')",
            params![id, email, role],
        )
        .unwrap();
    }

    #[test]
    fn admin_anti_lockout_and_session_revoke() {
        let store = ProjectStore::open_in_memory().unwrap();
        store.with_conn(|c| {
            seed_user(c, "adm1", "a1@example.com", "superadmin");
            seed_user(c, "adm2", "a2@example.com", "superadmin");
            c.execute(
                "INSERT INTO sessions (token_hash, user_id, expires_at, created_at) VALUES ('tok2', 'adm2', 9999999999, '2026-12-29T00:00:00Z')",
                [],
            )
            .unwrap();

            let self_demote = apply_admin_user_update(c, "adm1", "a1@example.com", "adm1", Some("user"), None, "127.0.0.1", "2026-12-29T00:01:00Z");
            assert!(self_demote.is_err());

            let disable_other = apply_admin_user_update(c, "adm1", "a1@example.com", "adm2", None, Some(true), "127.0.0.1", "2026-12-29T00:02:00Z");
            assert!(disable_other.is_ok());

            let left_sessions: i64 = c
                .query_row("SELECT COUNT(*) FROM sessions WHERE user_id = 'adm2'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(left_sessions, 0);

            let last_admin = apply_admin_user_update(c, "adm2", "a2@example.com", "adm1", Some("user"), None, "127.0.0.1", "2026-12-29T00:03:00Z");
            assert!(last_admin.is_err());
        });
    }
}

use axum::{
    extract::{ConnectInfo, Path as AxumPath, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    net::SocketAddr,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

use crate::{
    compiler::extract_client_ip,
    projects::now_iso_utc,
    security::{
        build_clear_cookie, build_set_cookie, is_cookie_secure, parse_cookie, random_token,
        sanitize_return_to, sha256_hex, GUEST_COOKIE_MAX_AGE, GUEST_COOKIE_NAME,
        SESSION_COOKIE_MAX_AGE, SESSION_COOKIE_NAME,
    },
    settings::{
        get_public_flags, get_setting_plain, oauth_provider_ready, record_audit,
        OAuthProvidersStatus, PublicFlags,
    },
    AppState,
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthUser {
    pub id: String,
    pub email: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub provider: String,
    pub role: String,
}

impl AuthUser {
    pub fn is_superadmin(&self) -> bool {
        self.role == "superadmin"
    }
}

pub struct CallerIdentity {
    pub user: Option<AuthUser>,
    pub guest_id_hash: Option<String>,
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn resolve_caller(state: &AppState, headers: &HeaderMap) -> CallerIdentity {
    let guest_id_hash = parse_cookie(headers, GUEST_COOKIE_NAME).map(|t| sha256_hex(&t));
    let session_tok = parse_cookie(headers, SESSION_COOKIE_NAME);
    let user = session_tok.and_then(|tok| {
        let tok_hash = sha256_hex(&tok);
        state.projects.with_conn(|conn| lookup_session_user(conn, &tok_hash, unix_now()))
    });
    CallerIdentity {
        user,
        guest_id_hash,
    }
}

pub fn resolve_or_issue_guest(headers: &HeaderMap) -> (String, Option<HeaderValue>) {
    if let Some(existing) = parse_cookie(headers, GUEST_COOKIE_NAME) {
        return (sha256_hex(&existing), None);
    }
    let raw = random_token();
    let hash = sha256_hex(&raw);
    let cookie = build_set_cookie(
        GUEST_COOKIE_NAME,
        &raw,
        GUEST_COOKIE_MAX_AGE,
        is_cookie_secure(headers),
    );
    (hash, cookie)
}

fn lookup_session_user(conn: &Connection, token_hash: &str, now_ts: i64) -> Option<AuthUser> {
    conn.query_row(
        "SELECT u.id, u.email, u.name, u.avatar_url, u.provider, u.role
         FROM sessions s
         JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ?1 AND s.expires_at > ?2 AND u.disabled = 0",
        params![token_hash, now_ts],
        |r| {
            Ok(AuthUser {
                id: r.get(0)?,
                email: r.get(1)?,
                name: r.get(2)?,
                avatar_url: r.get(3)?,
                provider: r.get(4)?,
                role: r.get(5)?,
            })
        },
    )
    .optional()
    .ok()
    .flatten()
}

pub fn is_bootstrap_superadmin(email: &str) -> bool {
    let target = email.trim().to_ascii_lowercase();
    std::env::var("SUPERADMIN_EMAILS")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .any(|s| !s.is_empty() && s == target)
}

pub fn upsert_oauth_user(
    conn: &Connection,
    provider: &str,
    provider_sub: &str,
    email: &str,
    name: &str,
    avatar_url: Option<&str>,
    now_iso: &str,
) -> Result<(AuthUser, bool), &'static str> {
    let email_norm = email.trim().to_ascii_lowercase();
    if email_norm.is_empty() || !email_norm.contains('@') {
        return Err("Email akun OAuth tidak valid.");
    }
    let clean_name = {
        let t = name.trim();
        if t.is_empty() {
            email_norm.split('@').next().unwrap_or("Pengguna").to_string()
        } else {
            t.chars().take(80).collect::<String>()
        }
    };
    let bootstrap_admin = is_bootstrap_superadmin(&email_norm);

    let existing: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT id, role, disabled FROM users WHERE (provider = ?1 AND provider_sub = ?2) OR email = ?3 LIMIT 1",
            params![provider, provider_sub, email_norm],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| "Gagal membaca data pengguna.")?;

    if let Some((uid, role, disabled)) = existing {
        if disabled != 0 && !bootstrap_admin {
            return Err("Akun ini sedang dinonaktifkan oleh admin.");
        }
        let next_role = if bootstrap_admin { "superadmin" } else { role.as_str() };
        let next_disabled = if bootstrap_admin { 0 } else { disabled };
        conn.execute(
            "UPDATE users SET name = ?1, avatar_url = ?2, role = ?3, disabled = ?4, last_login_at = ?5, provider = ?6, provider_sub = ?7 WHERE id = ?8",
            params![clean_name, avatar_url, next_role, next_disabled, now_iso, provider, provider_sub, uid],
        )
        .map_err(|_| "Gagal memperbarui profil pengguna.")?;
        return Ok((
            AuthUser {
                id: uid,
                email: email_norm,
                name: clean_name,
                avatar_url: avatar_url.map(String::from),
                provider: provider.to_string(),
                role: next_role.to_string(),
            },
            false,
        ));
    }

    let uid = format!("usr_{}", &Uuid::new_v4().simple().to_string()[..12]);
    let role = if bootstrap_admin { "superadmin" } else { "user" };
    conn.execute(
        "INSERT INTO users (id, email, name, avatar_url, provider, provider_sub, role, disabled, created_at, last_login_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?8)",
        params![uid, email_norm, clean_name, avatar_url, provider, provider_sub, role, now_iso],
    )
    .map_err(|_| "Gagal membuat akun pengguna baru.")?;

    Ok((
        AuthUser {
            id: uid,
            email: email_norm,
            name: clean_name,
            avatar_url: avatar_url.map(String::from),
            provider: provider.to_string(),
            role: role.to_string(),
        },
        true,
    ))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthMeResponse {
    pub user: Option<AuthUser>,
    pub has_guest_session: bool,
    pub guest_project_count: i64,
    pub oauth_providers: OAuthProvidersStatus,
    pub flags: PublicFlags,
    pub announcement_banner: String,
    pub isolation_mode: &'static str,
}

pub async fn auth_me_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Json<AuthMeResponse> {
    let caller = resolve_caller(&state, &headers);
    let (guest_count, google, github, flags, banner) = state.projects.with_conn(|conn| {
        let count: i64 = match &caller.guest_id_hash {
            Some(gh) => conn
                .query_row(
                    "SELECT COUNT(*) FROM projects WHERE guest_id_hash = ?1 AND owner_id IS NULL",
                    params![gh],
                    |r| r.get(0),
                )
                .unwrap_or(0),
            None => 0,
        };
        let g = oauth_provider_ready(conn, "google", &state.master_key);
        let gh = oauth_provider_ready(conn, "github", &state.master_key);
        let flags = get_public_flags(conn, &state.master_key);
        let banner = get_setting_plain(conn, "announcement_banner", &state.master_key)
            .unwrap_or_default();
        (count, g, gh, flags, banner)
    });

    Json(AuthMeResponse {
        user: caller.user,
        has_guest_session: caller.guest_id_hash.is_some(),
        guest_project_count: guest_count,
        oauth_providers: OAuthProvidersStatus { google, github },
        flags,
        announcement_banner: banner,
        isolation_mode: "cookie-device-token",
    })
}

pub async fn logout_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Response {
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    let caller = resolve_caller(&state, &headers);
    if let Some(tok) = parse_cookie(&headers, SESSION_COOKIE_NAME) {
        let hash = sha256_hex(&tok);
        let now = now_iso_utc();
        state.projects.with_conn(|conn| {
            let _ = conn.execute("DELETE FROM sessions WHERE token_hash = ?1", params![hash]);
            if let Some(u) = &caller.user {
                record_audit(conn, Some(&u.id), Some(&u.email), "auth.logout", Some(&u.id), None, Some(&ip), &now);
            }
        });
    }
    let mut resp = (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response();
    if let Some(clear) = build_clear_cookie(SESSION_COOKIE_NAME, is_cookie_secure(&headers)) {
        resp.headers_mut().append(header::SET_COOKIE, clear);
    }
    resp
}

#[derive(Deserialize)]
pub struct OAuthStartQuery {
    pub return_to: Option<String>,
}

fn public_base_url(headers: &HeaderMap) -> String {
    if let Ok(base) = std::env::var("PUBLIC_BASE_URL") {
        let t = base.trim().trim_end_matches('/');
        if !t.is_empty() {
            return t.to_string();
        }
    }
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| *s == "http" || *s == "https")
        .unwrap_or("https");
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("iot.hellocids.my.id");
    format!("{proto}://{host}")
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub async fn oauth_start_handler(
    State(state): State<AppState>,
    AxumPath(provider): AxumPath<String>,
    Query(q): Query<OAuthStartQuery>,
    headers: HeaderMap,
) -> Response {
    let provider = provider.to_ascii_lowercase();
    if provider != "google" && provider != "github" {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Provider OAuth tidak didukung." })),
        )
            .into_response();
    }

    let (ready, client_id) = state.projects.with_conn(|conn| {
        let ok = oauth_provider_ready(conn, &provider, &state.master_key);
        let id_key = if provider == "google" {
            "oauth_google_client_id"
        } else {
            "oauth_github_client_id"
        };
        let cid = get_setting_plain(conn, id_key, &state.master_key).unwrap_or_default();
        (ok, cid)
    });

    if !ready || client_id.trim().is_empty() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Login OAuth ini belum diaktifkan di /admin." })),
        )
            .into_response();
    }

    let return_to = sanitize_return_to(q.return_to.as_deref());
    let raw_state = random_token();
    let state_hash = sha256_hex(&raw_state);
    let expires_at = unix_now() + 600;
    let guest_hash = parse_cookie(&headers, GUEST_COOKIE_NAME).map(|t| sha256_hex(&t));

    state.projects.with_conn(|conn| {
        let _ = conn.execute("DELETE FROM oauth_states WHERE expires_at < ?1", params![unix_now()]);
        let _ = conn.execute(
            "INSERT INTO oauth_states (state_hash, provider, guest_id_hash, return_to, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![state_hash, provider, guest_hash, return_to, expires_at],
        );
    });

    let redirect_uri = format!("{}/api/v1/auth/oauth/{}/callback", public_base_url(&headers), provider);
    let auth_url = if provider == "google" {
        format!(
            "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}&prompt=select_account",
            url_encode(client_id.trim()),
            url_encode(&redirect_uri),
            url_encode("openid email profile"),
            url_encode(&raw_state),
        )
    } else {
        format!(
            "https://github.com/login/oauth/authorize?client_id={}&redirect_uri={}&scope={}&state={}",
            url_encode(client_id.trim()),
            url_encode(&redirect_uri),
            url_encode("read:user user:email"),
            url_encode(&raw_state),
        )
    };

    Redirect::temporary(&auth_url).into_response()
}

#[derive(Deserialize)]
pub struct OAuthCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

fn redirect_with_auth_error(return_to: &str, msg: &str) -> Response {
    let sep = if return_to.contains('?') { '&' } else { '?' };
    Redirect::temporary(&format!("{return_to}{sep}auth_error={}", url_encode(msg))).into_response()
}

pub async fn oauth_callback_handler(
    State(state): State<AppState>,
    AxumPath(provider): AxumPath<String>,
    Query(q): Query<OAuthCallbackQuery>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Response {
    let provider = provider.to_ascii_lowercase();
    let ip = extract_client_ip(&headers, Some(addr.ip()));

    if q.error.is_some() {
        return redirect_with_auth_error("/", "Login OAuth dibatalkan.");
    }
    let (Some(code), Some(raw_state)) = (q.code.as_deref(), q.state.as_deref()) else {
        return redirect_with_auth_error("/", "Respons OAuth tidak lengkap.");
    };

    let state_hash = sha256_hex(raw_state);
    let now_ts = unix_now();
    let state_row: Option<(String, String)> = state.projects.with_conn(|conn| {
        let row: Option<(String, String, i64)> = conn
            .query_row(
                "SELECT provider, return_to, expires_at FROM oauth_states WHERE state_hash = ?1",
                params![state_hash],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();
        let _ = conn.execute("DELETE FROM oauth_states WHERE state_hash = ?1", params![state_hash]);
        match row {
            Some((p, rt, exp)) if p == provider && exp >= now_ts => Some((p, rt)),
            _ => None,
        }
    });

    let Some((_, return_to)) = state_row else {
        return redirect_with_auth_error("/", "Sesi verifikasi OAuth kedaluwarsa. Coba lagi.");
    };

    let (client_id, client_secret) = state.projects.with_conn(|conn| {
        let (id_k, sec_k) = if provider == "google" {
            ("oauth_google_client_id", "oauth_google_client_secret")
        } else {
            ("oauth_github_client_id", "oauth_github_client_secret")
        };
        (
            get_setting_plain(conn, id_k, &state.master_key).unwrap_or_default(),
            get_setting_plain(conn, sec_k, &state.master_key).unwrap_or_default(),
        )
    });

    if client_id.trim().is_empty() || client_secret.trim().is_empty() {
        return redirect_with_auth_error(&return_to, "Konfigurasi OAuth belum lengkap.");
    }

    let redirect_uri = format!("{}/api/v1/auth/oauth/{}/callback", public_base_url(&headers), provider);
    let profile_res = if provider == "google" {
        fetch_google_profile(&state.http, &client_id, &client_secret, code, &redirect_uri).await
    } else {
        fetch_github_profile(&state.http, &client_id, &client_secret, code, &redirect_uri).await
    };

    let (sub, email, name, avatar_url) = match profile_res {
        Ok(p) => p,
        Err(msg) => return redirect_with_auth_error(&return_to, msg),
    };

    let now_iso = now_iso_utc();
    let user_res = state.projects.with_conn(|conn| {
        let (user, is_new) = upsert_oauth_user(
            conn,
            &provider,
            &sub,
            &email,
            &name,
            avatar_url.as_deref(),
            &now_iso,
        )?;
        let session_raw = random_token();
        let session_hash = sha256_hex(&session_raw);
        let expires_at = unix_now() + SESSION_COOKIE_MAX_AGE;
        conn.execute(
            "INSERT INTO sessions (token_hash, user_id, expires_at, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![session_hash, user.id, expires_at, now_iso],
        )
        .map_err(|_| "Gagal menyimpan sesi login.")?;
        let action = if is_new { "auth.register" } else { "auth.login" };
        let detail = serde_json::json!({ "provider": provider, "role": user.role }).to_string();
        record_audit(conn, Some(&user.id), Some(&user.email), action, Some(&user.id), Some(&detail), Some(&ip), &now_iso);
        Ok::<(AuthUser, String), &'static str>((user, session_raw))
    });

    let (_, session_raw) = match user_res {
        Ok(res) => res,
        Err(msg) => return redirect_with_auth_error(&return_to, msg),
    };

    let mut resp = Redirect::temporary(&return_to).into_response();
    if let Some(cookie) = build_set_cookie(
        SESSION_COOKIE_NAME,
        &session_raw,
        SESSION_COOKIE_MAX_AGE,
        is_cookie_secure(&headers),
    ) {
        resp.headers_mut().append(header::SET_COOKIE, cookie);
    }
    resp
}

async fn fetch_google_profile(
    http: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
) -> Result<(String, String, String, Option<String>), &'static str> {
    let token_res = http
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("client_id", client_id.trim()),
            ("client_secret", client_secret.trim()),
            ("code", code),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect_uri),
        ])
        .send()
        .await
        .map_err(|_| "Gagal menghubungi server Google.")?;
    if !token_res.status().is_success() {
        return Err("Token Google ditolak.");
    }
    let token_json: serde_json::Value = token_res.json().await.map_err(|_| "Respons token Google tidak valid.")?;
    let access_token = token_json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or("Access token Google tidak tersedia.")?;

    let user_res = http
        .get("https://openidconnect.googleapis.com/v1/userinfo")
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|_| "Gagal membaca profil Google.")?;
    if !user_res.status().is_success() {
        return Err("Profil Google tidak dapat diakses.");
    }
    let u: serde_json::Value = user_res.json().await.map_err(|_| "Data profil Google tidak valid.")?;
    let verified = u.get("email_verified").and_then(|v| v.as_bool()).unwrap_or(false);
    if !verified {
        return Err("Email Google Anda belum terverifikasi.");
    }
    let sub = u.get("sub").and_then(|v| v.as_str()).ok_or("ID akun Google kosong.")?.to_string();
    let email = u.get("email").and_then(|v| v.as_str()).ok_or("Email Google kosong.")?.to_string();
    let name = u.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let avatar = u.get("picture").and_then(|v| v.as_str()).map(String::from);
    Ok((sub, email, name, avatar))
}

async fn fetch_github_profile(
    http: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
) -> Result<(String, String, String, Option<String>), &'static str> {
    let token_res = http
        .post("https://github.com/login/oauth/access_token")
        .header("Accept", "application/json")
        .header("User-Agent", "iotbox-simulator")
        .form(&[
            ("client_id", client_id.trim()),
            ("client_secret", client_secret.trim()),
            ("code", code),
            ("redirect_uri", redirect_uri),
        ])
        .send()
        .await
        .map_err(|_| "Gagal menghubungi server GitHub.")?;
    if !token_res.status().is_success() {
        return Err("Token GitHub ditolak.");
    }
    let token_json: serde_json::Value = token_res.json().await.map_err(|_| "Respons token GitHub tidak valid.")?;
    let access_token = token_json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or("Access token GitHub tidak tersedia.")?;

    let user_res = http
        .get("https://api.github.com/user")
        .header("User-Agent", "iotbox-simulator")
        .header("Accept", "application/vnd.github+json")
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|_| "Gagal membaca profil GitHub.")?;
    if !user_res.status().is_success() {
        return Err("Profil GitHub tidak dapat diakses.");
    }
    let u: serde_json::Value = user_res.json().await.map_err(|_| "Data profil GitHub tidak valid.")?;
    let sub = u
        .get("id")
        .and_then(|v| v.as_i64())
        .map(|n| n.to_string())
        .ok_or("ID akun GitHub kosong.")?;
    let name = u
        .get("name")
        .and_then(|v| v.as_str())
        .or_else(|| u.get("login").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    let avatar = u.get("avatar_url").and_then(|v| v.as_str()).map(String::from);

    let emails_res = http
        .get("https://api.github.com/user/emails")
        .header("User-Agent", "iotbox-simulator")
        .header("Accept", "application/vnd.github+json")
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|_| "Gagal membaca email GitHub.")?;
    let mut email = String::new();
    if emails_res.status().is_success() {
        if let Ok(list) = emails_res.json::<Vec<serde_json::Value>>().await {
            if let Some(primary) = list.iter().find(|e| {
                e.get("primary").and_then(|v| v.as_bool()).unwrap_or(false)
                    && e.get("verified").and_then(|v| v.as_bool()).unwrap_or(false)
            }) {
                email = primary.get("email").and_then(|v| v.as_str()).unwrap_or("").to_string();
            } else if let Some(any_v) = list.iter().find(|e| {
                e.get("verified").and_then(|v| v.as_bool()).unwrap_or(false)
            }) {
                email = any_v.get("email").and_then(|v| v.as_str()).unwrap_or("").to_string();
            }
        }
    }
    if email.is_empty() {
        return Err("Email GitHub terverifikasi tidak ditemukan.");
    }
    Ok((sub, email, name, avatar))
}

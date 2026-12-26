use axum::{
    extract::{ConnectInfo, Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, net::SocketAddr};
use uuid::Uuid;

use crate::{
    auth::{resolve_caller, AuthUser},
    compiler::extract_client_ip,
    projects::{
        edit_token_hash_from_headers, is_authorized_for_project, now_iso_utc, ApiError,
    },
    settings::{get_bool_setting, record_audit},
    AppState,
};

const VALID_CATEGORIES: &[&str] = &[
    "umum",
    "sensor",
    "otomasi",
    "display",
    "robotik",
    "pembelajaran",
];
const INVITE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

fn err(status: StatusCode, msg: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { error: msg }))
}

fn require_user(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<AuthUser, (StatusCode, Json<ApiError>)> {
    resolve_caller(state, headers)
        .user
        .ok_or_else(|| err(StatusCode::UNAUTHORIZED, "Silakan masuk terlebih dahulu."))
}

fn parse_category(raw: Option<&str>) -> &'static str {
    let norm = raw.unwrap_or("umum").trim().to_ascii_lowercase();
    VALID_CATEGORIES
        .iter()
        .copied()
        .find(|c| *c == norm.as_str())
        .unwrap_or("umum")
}

fn gen_invite_code() -> String {
    let bytes = *Uuid::new_v4().as_bytes();
    (0..8)
        .map(|i| INVITE_ALPHABET[(bytes[i] as usize) % INVITE_ALPHABET.len()] as char)
        .collect()
}

pub(crate) fn delete_feed_post_cascade(conn: &Connection, slug: &str) {
    let _ = conn.execute("DELETE FROM feed_reactions WHERE post_slug = ?1", params![slug]);
    let _ = conn.execute("DELETE FROM feed_comments WHERE post_slug = ?1", params![slug]);
    let _ = conn.execute("DELETE FROM feed_posts WHERE slug = ?1", params![slug]);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BomEntry {
    type_id: String,
    qty: usize,
}

#[derive(Serialize)]
struct ThumbComp {
    t: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Serialize)]
struct ThumbWire {
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    c: String,
}

#[derive(Serialize)]
struct ThumbSummary {
    vb: [i32; 4],
    comps: Vec<ThumbComp>,
    wires: Vec<ThumbWire>,
}

fn approx_part_box(type_id: &str) -> (i32, i32) {
    match type_id {
        "MEGA" | "RPI_4" => (220, 120),
        "UNO" | "NODEMCU" | "ESP32_DEVKIT" | "RPI_PICO" | "STM32_BLUEPILL" => (170, 115),
        "NANO" | "ESP32_CAM" | "WEMOS_D1_MINI" => (130, 56),
        "BREADBOARD" => (210, 96),
        "LCD1602" | "LCD2004" | "OLED_SSD1306" | "TFT_ST7735" | "RELAY_4CH" => (145, 78),
        "KEYPAD4X4" => (108, 120),
        "SERVO" | "BARRIER_GATE" | "DCMOTOR" | "STEPPER_28BYJ" | "SOLAR_PANEL" => (96, 72),
        _ => (52, 46),
    }
}

/// Ekstrak Auto-BOM dan deskriptor thumbnail skematik SVG langsung dari payload proyek.
fn extract_bom_and_thumb(payload_json: &str) -> (String, String, i64, i64) {
    let val: Value = serde_json::from_str(payload_json).unwrap_or(Value::Null);
    let empty_arr = Vec::new();
    let comps = val
        .pointer("/circuit/components")
        .and_then(Value::as_array)
        .unwrap_or(&empty_arr);
    let wires = val
        .pointer("/circuit/wires")
        .and_then(Value::as_array)
        .unwrap_or(&empty_arr);

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut comp_centers: BTreeMap<String, (i32, i32)> = BTreeMap::new();
    let mut thumb_comps: Vec<ThumbComp> = Vec::new();
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);

    for item in comps.iter().take(120) {
        let type_id = item.get("typeId").and_then(Value::as_str).unwrap_or("PART");
        let uid = item.get("uid").and_then(Value::as_str).unwrap_or("");
        let x = item.get("x").and_then(Value::as_f64).unwrap_or(0.0).round() as i32;
        let y = item.get("y").and_then(Value::as_f64).unwrap_or(0.0).round() as i32;
        let (w, h) = approx_part_box(type_id);

        if type_id != "TEXT_NOTE" {
            *counts.entry(type_id.to_string()).or_insert(0) += 1;
        }
        if !uid.is_empty() {
            comp_centers.insert(uid.to_string(), (x + w / 2, y + h / 2));
        }
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + w);
        max_y = max_y.max(y + h);
        if thumb_comps.len() < 48 {
            thumb_comps.push(ThumbComp {
                t: type_id.chars().take(24).collect(),
                x,
                y,
                w,
                h,
            });
        }
    }

    let mut thumb_wires: Vec<ThumbWire> = Vec::new();
    for w in wires.iter().take(80) {
        let from_uid = w.pointer("/from/uid").and_then(Value::as_str).unwrap_or("");
        let to_uid = w.pointer("/to/uid").and_then(Value::as_str).unwrap_or("");
        if let (Some(&(x1, y1)), Some(&(x2, y2))) =
            (comp_centers.get(from_uid), comp_centers.get(to_uid))
        {
            let color = w
                .get("color")
                .and_then(Value::as_str)
                .filter(|c| c.starts_with('#') && (c.len() == 4 || c.len() == 7))
                .unwrap_or("#5e6ad2");
            thumb_wires.push(ThumbWire {
                x1,
                y1,
                x2,
                y2,
                c: color.to_string(),
            });
        }
    }

    let vb = if min_x == i32::MAX {
        [0, 0, 400, 250]
    } else {
        let pad = 28;
        let w = (max_x - min_x + pad * 2).max(200);
        let h = (max_y - min_y + pad * 2).max(125);
        [min_x - pad, min_y - pad, w, h]
    };

    let bom: Vec<BomEntry> = counts
        .into_iter()
        .map(|(type_id, qty)| BomEntry { type_id, qty })
        .collect();
    let total_parts: i64 = bom.iter().map(|b| b.qty as i64).sum();
    let thumb = ThumbSummary {
        vb,
        comps: thumb_comps,
        wires: thumb_wires,
    };

    (
        serde_json::to_string(&bom).unwrap_or_else(|_| "[]".to_string()),
        serde_json::to_string(&thumb).unwrap_or_else(|_| "{}".to_string()),
        total_parts,
        wires.len() as i64,
    )
}

// ---------- FEED (/api/v1/feed) ----------

#[derive(Deserialize)]
pub struct FeedListQuery {
    pub q: Option<String>,
    pub board: Option<String>,
    pub category: Option<String>,
    pub sort: Option<String>,
    pub saved: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedPostItem {
    pub slug: String,
    pub title: String,
    pub description: String,
    pub category: String,
    pub board: String,
    pub author_name: String,
    pub bom: Value,
    pub thumb: Value,
    pub component_count: i64,
    pub wire_count: i64,
    pub views: i64,
    pub likes_count: i64,
    pub bookmarks_count: i64,
    pub comments_count: i64,
    pub liked_by_me: bool,
    pub bookmarked_by_me: bool,
    pub can_edit: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedCommentItem {
    pub id: i64,
    pub post_slug: String,
    pub parent_id: Option<i64>,
    pub user_id: String,
    pub author_name: String,
    pub body: String,
    pub can_delete: bool,
    pub created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedDetailResponse {
    pub post: FeedPostItem,
    pub comments: Vec<FeedCommentItem>,
}

fn user_reaction_exists(conn: &Connection, slug: &str, user_id: Option<&str>, kind: &str) -> bool {
    let Some(uid) = user_id else {
        return false;
    };
    conn.query_row(
        "SELECT 1 FROM feed_reactions WHERE post_slug = ?1 AND user_id = ?2 AND kind = ?3 LIMIT 1",
        params![slug, uid, kind],
        |_| Ok(true),
    )
    .optional()
    .ok()
    .flatten()
    .unwrap_or(false)
}

fn parse_json_or(raw: &str, fallback: Value) -> Value {
    serde_json::from_str(raw).unwrap_or(fallback)
}

pub async fn list_feed_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<FeedListQuery>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let caller = resolve_caller(&state, &headers);
    let uid = caller.user.as_ref().map(|u| u.id.as_str());
    let is_admin = caller.user.as_ref().map_or(false, AuthUser::is_superadmin);
    let limit = query.limit.unwrap_or(24).clamp(1, 60);
    let offset = query.offset.unwrap_or(0).max(0);
    let q_like = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));
    let board_f = query
        .board
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(String::from);
    let cat_f = query
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(String::from);
    let saved_only = query.saved.as_deref() == Some("1") || query.saved.as_deref() == Some("true");
    if saved_only && uid.is_none() {
        return Err(err(
            StatusCode::UNAUTHORIZED,
            "Masuk terlebih dahulu untuk melihat karya yang disimpan.",
        ));
    }

    let order_by = match query.sort.as_deref() {
        Some("popular") => "f.likes_count DESC, f.views DESC, f.created_at DESC",
        _ => "f.created_at DESC",
    };

    let (items, total) = state.projects.with_conn(|conn| {
        let mut where_parts: Vec<&str> = Vec::new();
        let mut binds: Vec<rusqlite::types::Value> = Vec::new();

        if let Some(ref ql) = q_like {
            where_parts.push("(LOWER(f.title) LIKE ? OR LOWER(f.description) LIKE ? OR LOWER(f.author_name) LIKE ?)");
            binds.push(ql.clone().into());
            binds.push(ql.clone().into());
            binds.push(ql.clone().into());
        }
        if let Some(ref bf) = board_f {
            where_parts.push("f.board = ?");
            binds.push(bf.clone().into());
        }
        if let Some(ref cf) = cat_f {
            where_parts.push("f.category = ?");
            binds.push(cf.clone().into());
        }
        let saved_join = if saved_only {
            binds.insert(0, uid.unwrap_or("").to_string().into());
            "JOIN feed_reactions fr ON fr.post_slug = f.slug AND fr.user_id = ? AND fr.kind = 'bookmark'"
        } else {
            ""
        };
        let where_sql = if where_parts.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", where_parts.join(" AND "))
        };

        let count_sql = format!("SELECT COUNT(*) FROM feed_posts f {saved_join} {where_sql}");
        let total: i64 = conn
            .query_row(&count_sql, rusqlite::params_from_iter(binds.iter()), |r| r.get(0))
            .unwrap_or(0);

        let sql = format!(
            "SELECT f.slug, f.title, f.description, f.category, f.board, f.author_id, f.author_name,
                    f.bom_json, f.thumb_json, f.component_count, f.wire_count, f.views,
                    f.likes_count, f.bookmarks_count, f.comments_count, f.created_at, f.updated_at
             FROM feed_posts f
             {saved_join}
             {where_sql}
             ORDER BY {order_by}
             LIMIT ? OFFSET ?"
        );
        binds.push(limit.into());
        binds.push(offset.into());

        let mut list = Vec::new();
        if let Ok(mut stmt) = conn.prepare(&sql) {
            let rows = stmt.query_map(rusqlite::params_from_iter(binds.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, i64>(10)?,
                    r.get::<_, i64>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)?,
                    r.get::<_, String>(15)?,
                    r.get::<_, String>(16)?,
                ))
            });
            if let Ok(iter) = rows {
                for row in iter.flatten() {
                    let (
                        slug,
                        title,
                        description,
                        category,
                        board,
                        author_id,
                        author_name,
                        bom_json,
                        thumb_json,
                        component_count,
                        wire_count,
                        views,
                        likes_count,
                        bookmarks_count,
                        comments_count,
                        created_at,
                        updated_at,
                    ) = row;
                    let can_edit = is_admin || (uid.is_some() && author_id.as_deref() == uid);
                    let liked_by_me = user_reaction_exists(conn, &slug, uid, "like");
                    let bookmarked_by_me = user_reaction_exists(conn, &slug, uid, "bookmark");
                    list.push(FeedPostItem {
                        slug,
                        title,
                        description,
                        category,
                        board,
                        author_name,
                        bom: parse_json_or(&bom_json, json!([])),
                        thumb: parse_json_or(&thumb_json, json!({})),
                        component_count,
                        wire_count,
                        views,
                        likes_count,
                        bookmarks_count,
                        comments_count,
                        liked_by_me,
                        bookmarked_by_me,
                        can_edit,
                        created_at,
                        updated_at,
                    });
                }
            }
        }
        (list, total)
    });

    Ok(Json(json!({
        "items": items,
        "total": total,
        "limit": limit,
        "offset": offset,
    })))
}

pub async fn get_feed_detail_handler(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Json<FeedDetailResponse>, (StatusCode, Json<ApiError>)> {
    let caller = resolve_caller(&state, &headers);
    let uid = caller.user.as_ref().map(|u| u.id.as_str());
    let is_admin = caller.user.as_ref().map_or(false, AuthUser::is_superadmin);
    let s = slug.trim();

    let res = state.projects.with_conn(|conn| {
        let row = conn
            .query_row(
                "SELECT slug, title, description, category, board, author_id, author_name,
                        bom_json, thumb_json, component_count, wire_count, views,
                        likes_count, bookmarks_count, comments_count, created_at, updated_at
                 FROM feed_posts WHERE slug = ?1",
                params![s],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, i64>(9)?,
                        r.get::<_, i64>(10)?,
                        r.get::<_, i64>(11)?,
                        r.get::<_, i64>(12)?,
                        r.get::<_, i64>(13)?,
                        r.get::<_, i64>(14)?,
                        r.get::<_, String>(15)?,
                        r.get::<_, String>(16)?,
                    ))
                },
            )
            .optional()
            .ok()
            .flatten()?;

        let _ = conn.execute("UPDATE feed_posts SET views = views + 1 WHERE slug = ?1", params![s]);
        let (
            slug,
            title,
            description,
            category,
            board,
            author_id,
            author_name,
            bom_json,
            thumb_json,
            component_count,
            wire_count,
            views,
            likes_count,
            bookmarks_count,
            comments_count,
            created_at,
            updated_at,
        ) = row;

        let post_owner_match = uid.is_some() && author_id.as_deref() == uid;
        let can_edit_guest = author_id.is_none()
            && caller.guest_id_hash.as_deref().is_some()
            && conn
                .query_row(
                    "SELECT guest_id_hash FROM projects WHERE slug = ?1 AND owner_id IS NULL",
                    params![s],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()
                .ok()
                .flatten()
                .flatten()
                .zip(caller.guest_id_hash.as_deref())
                .map_or(false, |(a, b)| crate::security::const_time_eq(&a, b));
        let can_edit = is_admin || post_owner_match || can_edit_guest;

        let mut comments = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, post_slug, parent_id, user_id, author_name, body, created_at
             FROM feed_comments WHERE post_slug = ?1 ORDER BY created_at ASC, id ASC LIMIT 200",
        ) {
            if let Ok(iter) = stmt.query_map(params![s], |r| {
                let c_uid: String = r.get(3)?;
                let can_delete = is_admin || post_owner_match || uid == Some(c_uid.as_str());
                Ok(FeedCommentItem {
                    id: r.get(0)?,
                    post_slug: r.get(1)?,
                    parent_id: r.get(2)?,
                    user_id: c_uid,
                    author_name: r.get(4)?,
                    body: r.get(5)?,
                    can_delete,
                    created_at: r.get(6)?,
                })
            }) {
                comments.extend(iter.flatten());
            }
        }

        Some(FeedDetailResponse {
            post: FeedPostItem {
                slug: slug.clone(),
                title,
                description,
                category,
                board,
                author_name,
                bom: parse_json_or(&bom_json, json!([])),
                thumb: parse_json_or(&thumb_json, json!({})),
                component_count,
                wire_count,
                views: views + 1,
                likes_count,
                bookmarks_count,
                comments_count,
                liked_by_me: user_reaction_exists(conn, &slug, uid, "like"),
                bookmarked_by_me: user_reaction_exists(conn, &slug, uid, "bookmark"),
                can_edit,
                created_at,
                updated_at,
            },
            comments,
        })
    });

    res.map(Json)
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "Karya tidak ditemukan di Feed."))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishFeedBody {
    pub slug: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
}

pub async fn publish_feed_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<PublishFeedBody>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<ApiError>)> {
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    let caller = resolve_caller(&state, &headers);
    let limiter_key = match caller.user.as_ref() {
        Some(u) => format!("user:{}", u.id),
        None => format!("ip:{ip}"),
    };
    if !state.community_limiter.allow(&limiter_key) {
        return Err(err(
            StatusCode::TOO_MANY_REQUESTS,
            "Terlalu banyak permintaan. Coba sebentar lagi.",
        ));
    }

    let slug = body
        .slug
        .trim()
        .split('/')
        .filter(|s| !s.is_empty())
        .last()
        .unwrap_or("")
        .trim();
    if slug.is_empty() {
        return Err(err(StatusCode::BAD_REQUEST, "Slug proyek wajib diisi."));
    }
    let desc = body.description.as_deref().unwrap_or("").trim();
    if desc.chars().count() > 1000 {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "Deskripsi maksimal 1000 karakter.",
        ));
    }
    let category = parse_category(body.category.as_deref());
    let provided_tok_h = edit_token_hash_from_headers(&headers);
    let now = now_iso_utc();

    let result = state.projects.with_conn(|conn| {
        if !get_bool_setting(conn, "flag_public_share_enabled", &state.master_key, true) {
            return Err(err(
                StatusCode::FORBIDDEN,
                "Penerbitan publik ke Feed sedang dinonaktifkan oleh admin.",
            ));
        }

        let proj: Option<(String, String, String, String, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT title, board, payload_json, edit_token_hash, owner_id, guest_id_hash
                 FROM projects WHERE slug = ?1",
                params![slug],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()
            .ok()
            .flatten();

        let Some((p_title, p_board, payload_json, token_hash, owner_id, guest_hash)) = proj else {
            return Err(err(StatusCode::NOT_FOUND, "Proyek cloud tidak ditemukan."));
        };

        if !is_authorized_for_project(
            &token_hash,
            owner_id.as_deref(),
            guest_hash.as_deref(),
            caller.user.as_ref(),
            caller.guest_id_hash.as_deref(),
            provided_tok_h.as_deref(),
        ) {
            return Err(err(
                StatusCode::FORBIDDEN,
                "Hanya pemilik proyek yang dapat menerbitkannya ke Feed.",
            ));
        }

        let title = body
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&p_title);
        if title.chars().count() > 100 {
            return Err(err(
                StatusCode::BAD_REQUEST,
                "Judul karya maksimal 100 karakter.",
            ));
        }

        let author_name = if let Some(ref oid) = owner_id {
            conn.query_row("SELECT name FROM users WHERE id = ?1", params![oid], |r| r.get(0))
                .unwrap_or_else(|_| "Pengguna".to_string())
        } else {
            "Tamu Perangkat".to_string()
        };

        let (bom_json, thumb_json, comp_count, wire_count) = extract_bom_and_thumb(&payload_json);

        // Pastikan proyek otomatis bersifat public agar bisa dilihat & di-Fork dari Feed
        let _ = conn.execute(
            "UPDATE projects SET visibility = 'public', updated_at = ?1 WHERE slug = ?2",
            params![now, slug],
        );

        let existed: bool = conn
            .query_row("SELECT 1 FROM feed_posts WHERE slug = ?1", params![slug], |_| Ok(true))
            .optional()
            .ok()
            .flatten()
            .unwrap_or(false);

        if existed {
            conn.execute(
                "UPDATE feed_posts
                 SET title = ?1, description = ?2, category = ?3, board = ?4,
                     bom_json = ?5, thumb_json = ?6, component_count = ?7, wire_count = ?8,
                     updated_at = ?9
                 WHERE slug = ?10",
                params![
                    title, desc, category, p_board, bom_json, thumb_json, comp_count, wire_count,
                    now, slug
                ],
            )
            .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal memperbarui karya di Feed."))?;
        } else {
            conn.execute(
                "INSERT INTO feed_posts (
                     slug, title, description, category, board, author_id, author_name,
                     bom_json, thumb_json, component_count, wire_count, views,
                     likes_count, bookmarks_count, comments_count, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, 0, 0, 0, ?12, ?12)",
                params![
                    slug, title, desc, category, p_board, owner_id, author_name,
                    bom_json, thumb_json, comp_count, wire_count, now
                ],
            )
            .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal menerbitkan karya ke Feed."))?;
        }

        if let Some(u) = &caller.user {
            record_audit(
                conn,
                Some(&u.id),
                Some(&u.email),
                "feed.publish",
                Some(slug),
                Some(&json!({ "category": category, "updated": existed }).to_string()),
                Some(&ip),
                &now,
            );
        }
        Ok((slug.to_string(), existed))
    });

    result.map(|(slug, updated)| {
        (
            if updated { StatusCode::OK } else { StatusCode::CREATED },
            Json(json!({ "slug": slug, "updated": updated })),
        )
    })
}

pub async fn delete_feed_handler(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let caller = resolve_caller(&state, &headers);
    let provided_tok_h = edit_token_hash_from_headers(&headers);
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    let now = now_iso_utc();
    let s = slug.trim();

    state.projects.with_conn(|conn| {
        let proj: Option<(String, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT edit_token_hash, owner_id, guest_id_hash FROM projects WHERE slug = ?1",
                params![s],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();

        let post_exists: Option<Option<String>> = conn
            .query_row("SELECT author_id FROM feed_posts WHERE slug = ?1", params![s], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        if post_exists.is_none() {
            return Err(err(StatusCode::NOT_FOUND, "Karya tidak ditemukan di Feed."));
        }

        let allowed = match proj {
            Some((tok_h, oid, gh)) => is_authorized_for_project(
                &tok_h,
                oid.as_deref(),
                gh.as_deref(),
                caller.user.as_ref(),
                caller.guest_id_hash.as_deref(),
                provided_tok_h.as_deref(),
            ),
            None => caller.user.as_ref().map_or(false, AuthUser::is_superadmin),
        };
        if !allowed {
            return Err(err(
                StatusCode::FORBIDDEN,
                "Anda tidak memiliki izin menghapus karya ini dari Feed.",
            ));
        }
        delete_feed_post_cascade(conn, s);
        if let Some(u) = &caller.user {
            record_audit(
                conn,
                Some(&u.id),
                Some(&u.email),
                "feed.unpublish",
                Some(s),
                None,
                Some(&ip),
                &now,
            );
        }
        Ok(Json(json!({ "ok": true })))
    })
}

#[derive(Deserialize)]
pub struct ReactBody {
    pub kind: String,
}

pub async fn react_feed_handler(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Json(body): Json<ReactBody>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    if !state.community_limiter.allow(&format!("user:{}", user.id)) {
        return Err(err(StatusCode::TOO_MANY_REQUESTS, "Terlalu banyak permintaan."));
    }
    let kind = match body.kind.trim().to_ascii_lowercase().as_str() {
        "like" => "like",
        "bookmark" => "bookmark",
        _ => return Err(err(StatusCode::BAD_REQUEST, "Jenis reaksi harus 'like' atau 'bookmark'.")),
    };
    let s = slug.trim();
    let now = now_iso_utc();

    state.projects.with_conn(|conn| {
        let exists: bool = conn
            .query_row("SELECT 1 FROM feed_posts WHERE slug = ?1", params![s], |_| Ok(true))
            .optional()
            .ok()
            .flatten()
            .unwrap_or(false);
        if !exists {
            return Err(err(StatusCode::NOT_FOUND, "Karya tidak ditemukan di Feed."));
        }

        let already: bool = conn
            .query_row(
                "SELECT 1 FROM feed_reactions WHERE post_slug = ?1 AND user_id = ?2 AND kind = ?3",
                params![s, user.id, kind],
                |_| Ok(true),
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or(false);

        if already {
            let _ = conn.execute(
                "DELETE FROM feed_reactions WHERE post_slug = ?1 AND user_id = ?2 AND kind = ?3",
                params![s, user.id, kind],
            );
        } else {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO feed_reactions (post_slug, user_id, kind, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![s, user.id, kind, now],
            );
        }

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM feed_reactions WHERE post_slug = ?1 AND kind = ?2",
                params![s, kind],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let col = if kind == "like" { "likes_count" } else { "bookmarks_count" };
        let _ = conn.execute(
            &format!("UPDATE feed_posts SET {col} = ?1 WHERE slug = ?2"),
            params![count, s],
        );

        Ok(Json(json!({
            "kind": kind,
            "active": !already,
            "count": count,
        })))
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCommentBody {
    pub body: String,
    pub parent_id: Option<i64>,
}

pub async fn create_comment_handler(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<CreateCommentBody>,
) -> Result<(StatusCode, Json<FeedCommentItem>), (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    if !state.community_limiter.allow(&format!("user:{}", user.id)) {
        return Err(err(StatusCode::TOO_MANY_REQUESTS, "Terlalu banyak komentar dalam waktu singkat."));
    }
    let text = req.body.trim();
    if text.is_empty() || text.chars().count() > 1000 {
        return Err(err(StatusCode::BAD_REQUEST, "Komentar wajib 1 sampai 1000 karakter."));
    }
    let s = slug.trim();
    let now = now_iso_utc();

    state.projects.with_conn(|conn| {
        let post_exists: bool = conn
            .query_row("SELECT 1 FROM feed_posts WHERE slug = ?1", params![s], |_| Ok(true))
            .optional()
            .ok()
            .flatten()
            .unwrap_or(false);
        if !post_exists {
            return Err(err(StatusCode::NOT_FOUND, "Karya tidak ditemukan di Feed."));
        }
        if let Some(pid) = req.parent_id {
            let parent_ok: bool = conn
                .query_row(
                    "SELECT 1 FROM feed_comments WHERE id = ?1 AND post_slug = ?2 AND parent_id IS NULL",
                    params![pid, s],
                    |_| Ok(true),
                )
                .optional()
                .ok()
                .flatten()
                .unwrap_or(false);
            if !parent_ok {
                return Err(err(StatusCode::BAD_REQUEST, "Komentar induk tidak valid."));
            }
        }

        conn.execute(
            "INSERT INTO feed_comments (post_slug, parent_id, user_id, author_name, body, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![s, req.parent_id, user.id, user.name, text, now],
        )
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal menyimpan komentar."))?;
        let cid = conn.last_insert_rowid();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM feed_comments WHERE post_slug = ?1",
                params![s],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let _ = conn.execute(
            "UPDATE feed_posts SET comments_count = ?1 WHERE slug = ?2",
            params![count, s],
        );

        Ok((
            StatusCode::CREATED,
            Json(FeedCommentItem {
                id: cid,
                post_slug: s.to_string(),
                parent_id: req.parent_id,
                user_id: user.id,
                author_name: user.name,
                body: text.to_string(),
                can_delete: true,
                created_at: now,
            }),
        ))
    })
}

pub async fn delete_comment_handler(
    State(state): State<AppState>,
    AxumPath((slug, id)): AxumPath<(String, i64)>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    let now = now_iso_utc();
    let s = slug.trim();

    state.projects.with_conn(|conn| {
        let comment_owner: Option<String> = conn
            .query_row(
                "SELECT user_id FROM feed_comments WHERE id = ?1 AND post_slug = ?2",
                params![id, s],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        let Some(c_uid) = comment_owner else {
            return Err(err(StatusCode::NOT_FOUND, "Komentar tidak ditemukan."));
        };

        let post_author: Option<String> = conn
            .query_row("SELECT author_id FROM feed_posts WHERE slug = ?1", params![s], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
            .flatten();

        let allowed =
            user.is_superadmin() || c_uid == user.id || post_author.as_deref() == Some(user.id.as_str());
        if !allowed {
            return Err(err(StatusCode::FORBIDDEN, "Tidak diizinkan menghapus komentar ini."));
        }

        let _ = conn.execute(
            "DELETE FROM feed_comments WHERE id = ?1 OR parent_id = ?1",
            params![id],
        );
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM feed_comments WHERE post_slug = ?1",
                params![s],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let _ = conn.execute(
            "UPDATE feed_posts SET comments_count = ?1 WHERE slug = ?2",
            params![count, s],
        );
        record_audit(
            conn,
            Some(&user.id),
            Some(&user.email),
            "feed.comment_delete",
            Some(&format!("{s}#{id}")),
            None,
            Some(&ip),
            &now,
        );
        Ok(Json(json!({ "ok": true, "commentsCount": count })))
    })
}

// ---------- CLASSES (/api/v1/classes) ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub invite_code: Option<String>,
    pub role: String,
    pub member_count: i64,
    pub project_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassMemberItem {
    pub user_id: String,
    pub name: String,
    pub email: String,
    pub role: String,
    pub joined_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassProjectItem {
    pub id: i64,
    pub project_slug: String,
    pub title: String,
    pub board: String,
    pub note: String,
    pub added_by: String,
    pub added_by_name: String,
    pub can_remove: bool,
    pub created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassDetailResponse {
    pub class: ClassSummary,
    pub members: Vec<ClassMemberItem>,
    pub projects: Vec<ClassProjectItem>,
}

fn get_class_role(conn: &Connection, class_id: &str, user_id: &str) -> Option<String> {
    conn.query_row(
        "SELECT role FROM class_members WHERE class_id = ?1 AND user_id = ?2",
        params![class_id, user_id],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

pub async fn list_classes_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    let items = state.projects.with_conn(|conn| {
        let mut out = Vec::new();
        let sql = if user.is_superadmin() {
            "SELECT c.id, c.name, c.description, c.invite_code, COALESCE(m.role, 'owner') AS my_role,
                    (SELECT COUNT(*) FROM class_members cm WHERE cm.class_id = c.id),
                    (SELECT COUNT(*) FROM class_projects cp WHERE cp.class_id = c.id),
                    c.created_at, c.updated_at
             FROM classes c
             LEFT JOIN class_members m ON m.class_id = c.id AND m.user_id = ?1
             ORDER BY c.updated_at DESC"
        } else {
            "SELECT c.id, c.name, c.description, c.invite_code, m.role AS my_role,
                    (SELECT COUNT(*) FROM class_members cm WHERE cm.class_id = c.id),
                    (SELECT COUNT(*) FROM class_projects cp WHERE cp.class_id = c.id),
                    c.created_at, c.updated_at
             FROM classes c
             JOIN class_members m ON m.class_id = c.id AND m.user_id = ?1
             ORDER BY c.updated_at DESC"
        };
        if let Ok(mut stmt) = conn.prepare(sql) {
            if let Ok(iter) = stmt.query_map(params![user.id], |r| {
                let role: String = r.get(4)?;
                let code: String = r.get(3)?;
                let show_code = role == "owner" || role == "teacher" || user.is_superadmin();
                Ok(ClassSummary {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    invite_code: if show_code { Some(code) } else { None },
                    role,
                    member_count: r.get(5)?,
                    project_count: r.get(6)?,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            }) {
                out.extend(iter.flatten());
            }
        }
        out
    });
    Ok(Json(json!({ "items": items })))
}

#[derive(Deserialize)]
pub struct CreateClassBody {
    pub name: String,
    pub description: Option<String>,
}

pub async fn create_class_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<CreateClassBody>,
) -> Result<(StatusCode, Json<ClassSummary>), (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    if !state.community_limiter.allow(&format!("user:{}", user.id)) {
        return Err(err(StatusCode::TOO_MANY_REQUESTS, "Terlalu banyak permintaan."));
    }
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(err(StatusCode::BAD_REQUEST, "Nama kelas wajib 1 sampai 80 karakter."));
    }
    let desc = body.description.as_deref().unwrap_or("").trim();
    if desc.chars().count() > 500 {
        return Err(err(StatusCode::BAD_REQUEST, "Deskripsi kelas maksimal 500 karakter."));
    }
    let now = now_iso_utc();
    let class_id = format!("cls_{}", &Uuid::new_v4().simple().to_string()[..10]);
    let invite_code = gen_invite_code();

    state.projects.with_conn(|conn| {
        conn.execute(
            "INSERT INTO classes (id, name, description, invite_code, owner_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![class_id, name, desc, invite_code, user.id, now],
        )
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal membuat kelas baru."))?;
        conn.execute(
            "INSERT INTO class_members (class_id, user_id, role, joined_at)
             VALUES (?1, ?2, 'owner', ?3)",
            params![class_id, user.id, now],
        )
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal menambahkan pengajar kelas."))?;
        record_audit(
            conn,
            Some(&user.id),
            Some(&user.email),
            "class.create",
            Some(&class_id),
            Some(&json!({ "name": name }).to_string()),
            Some(&ip),
            &now,
        );
        Ok((
            StatusCode::CREATED,
            Json(ClassSummary {
                id: class_id,
                name: name.to_string(),
                description: desc.to_string(),
                invite_code: Some(invite_code),
                role: "owner".to_string(),
                member_count: 1,
                project_count: 0,
                created_at: now.clone(),
                updated_at: now,
            }),
        ))
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinClassBody {
    pub invite_code: String,
}

pub async fn join_class_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<JoinClassBody>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    if !state.community_limiter.allow(&format!("user:{}", user.id)) {
        return Err(err(StatusCode::TOO_MANY_REQUESTS, "Terlalu banyak percobaan."));
    }
    let code = body.invite_code.trim().to_ascii_uppercase();
    if code.len() < 4 || code.len() > 16 {
        return Err(err(StatusCode::BAD_REQUEST, "Kode undangan tidak valid."));
    }
    let now = now_iso_utc();

    state.projects.with_conn(|conn| {
        let row: Option<(String, String)> = conn
            .query_row(
                "SELECT id, name FROM classes WHERE invite_code = ?1",
                params![code],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten();
        let Some((class_id, class_name)) = row else {
            return Err(err(StatusCode::NOT_FOUND, "Kode undangan kelas tidak ditemukan."));
        };

        let existing = get_class_role(conn, &class_id, &user.id);
        if existing.is_none() {
            let _ = conn.execute(
                "INSERT INTO class_members (class_id, user_id, role, joined_at)
                 VALUES (?1, ?2, 'member', ?3)",
                params![class_id, user.id, now],
            );
        }
        Ok(Json(json!({
            "classId": class_id,
            "name": class_name,
            "alreadyMember": existing.is_some(),
        })))
    })
}

pub async fn get_class_detail_handler(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Json<ClassDetailResponse>, (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    let cid = id.trim();

    state.projects.with_conn(|conn| {
        let base: Option<(String, String, String, String, String, String)> = conn
            .query_row(
                "SELECT id, name, description, invite_code, created_at, updated_at
                 FROM classes WHERE id = ?1",
                params![cid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()
            .ok()
            .flatten();
        let Some((id, name, description, invite_code, created_at, updated_at)) = base else {
            return Err(err(StatusCode::NOT_FOUND, "Kelas tidak ditemukan."));
        };

        let role = match get_class_role(conn, &id, &user.id) {
            Some(r) => r,
            None if user.is_superadmin() => "owner".to_string(),
            None => return Err(err(StatusCode::FORBIDDEN, "Anda bukan anggota kelas ini.")),
        };
        let is_staff = role == "owner" || role == "teacher" || user.is_superadmin();

        let mut members = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT m.user_id, u.name, u.email, m.role, m.joined_at
             FROM class_members m
             JOIN users u ON u.id = m.user_id
             WHERE m.class_id = ?1
             ORDER BY CASE m.role WHEN 'owner' THEN 0 WHEN 'teacher' THEN 1 ELSE 2 END, u.name ASC",
        ) {
            if let Ok(iter) = stmt.query_map(params![id], |r| {
                let member_uid: String = r.get(0)?;
                let raw_email: String = r.get(2)?;
                let email = if is_staff || member_uid == user.id {
                    raw_email
                } else {
                    String::new()
                };
                Ok(ClassMemberItem {
                    user_id: member_uid,
                    name: r.get(1)?,
                    email,
                    role: r.get(3)?,
                    joined_at: r.get(4)?,
                })
            }) {
                members.extend(iter.flatten());
            }
        }

        let mut projects = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT cp.id, cp.project_slug, cp.title, COALESCE(p.board, 'arduino:avr:uno'),
                    cp.note, cp.added_by, COALESCE(u.name, 'Pengguna'), cp.created_at
             FROM class_projects cp
             LEFT JOIN projects p ON p.slug = cp.project_slug
             LEFT JOIN users u ON u.id = cp.added_by
             WHERE cp.class_id = ?1
             ORDER BY cp.created_at DESC",
        ) {
            if let Ok(iter) = stmt.query_map(params![id], |r| {
                let added_by: String = r.get(5)?;
                Ok(ClassProjectItem {
                    id: r.get(0)?,
                    project_slug: r.get(1)?,
                    title: r.get(2)?,
                    board: r.get(3)?,
                    note: r.get(4)?,
                    can_remove: is_staff || added_by == user.id,
                    added_by,
                    added_by_name: r.get(6)?,
                    created_at: r.get(7)?,
                })
            }) {
                projects.extend(iter.flatten());
            }
        }

        Ok(Json(ClassDetailResponse {
            class: ClassSummary {
                id,
                name,
                description,
                invite_code: if is_staff { Some(invite_code) } else { None },
                role,
                member_count: members.len() as i64,
                project_count: projects.len() as i64,
                created_at,
                updated_at,
            },
            members,
            projects,
        }))
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchClassBody {
    pub name: Option<String>,
    pub description: Option<String>,
    pub regenerate_code: Option<bool>,
}

pub async fn patch_class_handler(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
    Json(body): Json<PatchClassBody>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    let cid = id.trim();
    let now = now_iso_utc();

    state.projects.with_conn(|conn| {
        let role = get_class_role(conn, cid, &user.id);
        let is_staff = user.is_superadmin()
            || matches!(role.as_deref(), Some("owner") | Some("teacher"));
        if !is_staff {
            return Err(err(StatusCode::FORBIDDEN, "Hanya pengajar yang dapat mengubah kelas."));
        }

        let current: Option<(String, String, String)> = conn
            .query_row(
                "SELECT name, description, invite_code FROM classes WHERE id = ?1",
                params![cid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();
        let Some((cur_name, cur_desc, cur_code)) = current else {
            return Err(err(StatusCode::NOT_FOUND, "Kelas tidak ditemukan."));
        };

        let next_name = match body.name.as_deref().map(str::trim) {
            Some(n) if !n.is_empty() && n.chars().count() <= 80 => n.to_string(),
            Some(_) => return Err(err(StatusCode::BAD_REQUEST, "Nama kelas wajib 1 sampai 80 karakter.")),
            None => cur_name,
        };
        let next_desc = match body.description.as_deref().map(str::trim) {
            Some(d) if d.chars().count() <= 500 => d.to_string(),
            Some(_) => return Err(err(StatusCode::BAD_REQUEST, "Deskripsi kelas maksimal 500 karakter.")),
            None => cur_desc,
        };
        let next_code = if body.regenerate_code == Some(true) {
            gen_invite_code()
        } else {
            cur_code
        };

        let _ = conn.execute(
            "UPDATE classes SET name = ?1, description = ?2, invite_code = ?3, updated_at = ?4 WHERE id = ?5",
            params![next_name, next_desc, next_code, now, cid],
        );
        Ok(Json(json!({
            "id": cid,
            "name": next_name,
            "description": next_desc,
            "inviteCode": next_code,
        })))
    })
}

pub async fn delete_class_handler(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    let ip = extract_client_ip(&headers, Some(addr.ip()));
    let now = now_iso_utc();
    let cid = id.trim();

    state.projects.with_conn(|conn| {
        let owner_id: Option<String> = conn
            .query_row("SELECT owner_id FROM classes WHERE id = ?1", params![cid], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        let Some(oid) = owner_id else {
            return Err(err(StatusCode::NOT_FOUND, "Kelas tidak ditemukan."));
        };
        if oid != user.id && !user.is_superadmin() {
            return Err(err(StatusCode::FORBIDDEN, "Hanya pemilik kelas yang dapat menghapus kelas."));
        }
        let _ = conn.execute("DELETE FROM class_projects WHERE class_id = ?1", params![cid]);
        let _ = conn.execute("DELETE FROM class_members WHERE class_id = ?1", params![cid]);
        let _ = conn.execute("DELETE FROM classes WHERE id = ?1", params![cid]);
        record_audit(
            conn,
            Some(&user.id),
            Some(&user.email),
            "class.delete",
            Some(cid),
            None,
            Some(&ip),
            &now,
        );
        Ok(Json(json!({ "ok": true })))
    })
}

#[derive(Deserialize)]
pub struct AddClassProjectBody {
    pub slug: String,
    pub note: Option<String>,
}

pub async fn add_class_project_handler(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
    Json(body): Json<AddClassProjectBody>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    let cid = id.trim();
    let raw_slug = body.slug.trim();
    let slug = raw_slug
        .split('/')
        .filter(|s| !s.is_empty())
        .last()
        .unwrap_or("")
        .trim();
    if slug.is_empty() {
        return Err(err(StatusCode::BAD_REQUEST, "Slug proyek wajib diisi."));
    }
    let note = body.note.as_deref().unwrap_or("").trim();
    if note.chars().count() > 240 {
        return Err(err(StatusCode::BAD_REQUEST, "Catatan maksimal 240 karakter."));
    }
    let now = now_iso_utc();

    state.projects.with_conn(|conn| {
        if get_class_role(conn, cid, &user.id).is_none() && !user.is_superadmin() {
            return Err(err(StatusCode::FORBIDDEN, "Anda bukan anggota kelas ini."));
        }
        let proj: Option<(String, String, Option<String>)> = conn
            .query_row(
                "SELECT title, visibility, owner_id FROM projects WHERE slug = ?1",
                params![slug],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();
        let Some((p_title, vis, oid)) = proj else {
            return Err(err(StatusCode::NOT_FOUND, "Proyek tidak ditemukan."));
        };
        if vis == "private" {
            if oid.as_deref() != Some(user.id.as_str()) && !user.is_superadmin() {
                return Err(err(
                    StatusCode::FORBIDDEN,
                    "Proyek privat tidak dapat ditambahkan oleh non-pemilik.",
                ));
            }
            return Err(err(
                StatusCode::BAD_REQUEST,
                "Ubah visibilitas proyek ke unlisted atau public sebelum menambahkannya ke kelas.",
            ));
        }

        conn.execute(
            "INSERT INTO class_projects (class_id, project_slug, title, note, added_by, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(class_id, project_slug) DO UPDATE SET title = excluded.title, note = excluded.note",
            params![cid, slug, p_title, note, user.id, now],
        )
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Gagal menambahkan proyek ke kelas."))?;
        let _ = conn.execute("UPDATE classes SET updated_at = ?1 WHERE id = ?2", params![now, cid]);
        Ok((StatusCode::CREATED, Json(json!({ "ok": true, "slug": slug, "title": p_title }))))
    })
}

pub async fn remove_class_project_handler(
    State(state): State<AppState>,
    AxumPath((id, slug)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    let cid = id.trim();
    let s = slug.trim();

    state.projects.with_conn(|conn| {
        let role = get_class_role(conn, cid, &user.id);
        let is_staff = user.is_superadmin()
            || matches!(role.as_deref(), Some("owner") | Some("teacher"));
        let added_by: Option<String> = conn
            .query_row(
                "SELECT added_by FROM class_projects WHERE class_id = ?1 AND project_slug = ?2",
                params![cid, s],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        let Some(adder) = added_by else {
            return Err(err(StatusCode::NOT_FOUND, "Proyek tidak ada di kelas ini."));
        };
        if !is_staff && adder != user.id {
            return Err(err(StatusCode::FORBIDDEN, "Tidak diizinkan menghapus proyek ini dari kelas."));
        }
        let _ = conn.execute(
            "DELETE FROM class_projects WHERE class_id = ?1 AND project_slug = ?2",
            params![cid, s],
        );
        Ok(Json(json!({ "ok": true })))
    })
}

#[derive(Deserialize)]
pub struct PatchMemberRoleBody {
    pub role: String,
}

pub async fn patch_class_member_handler(
    State(state): State<AppState>,
    AxumPath((id, target_uid)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<PatchMemberRoleBody>,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    let cid = id.trim();
    let target = target_uid.trim();
    let next_role = match body.role.trim().to_ascii_lowercase().as_str() {
        "teacher" => "teacher",
        "member" => "member",
        _ => return Err(err(StatusCode::BAD_REQUEST, "Role harus 'teacher' atau 'member'.")),
    };

    state.projects.with_conn(|conn| {
        let my_role = get_class_role(conn, cid, &user.id);
        if my_role.as_deref() != Some("owner") && !user.is_superadmin() {
            return Err(err(StatusCode::FORBIDDEN, "Hanya pemilik kelas yang dapat mengubah role."));
        }
        let target_role = get_class_role(conn, cid, target);
        match target_role.as_deref() {
            None => return Err(err(StatusCode::NOT_FOUND, "Anggota tidak ditemukan.")),
            Some("owner") => return Err(err(StatusCode::BAD_REQUEST, "Role pemilik kelas tidak dapat diturunkan.")),
            _ => {}
        }
        let _ = conn.execute(
            "UPDATE class_members SET role = ?1 WHERE class_id = ?2 AND user_id = ?3",
            params![next_role, cid, target],
        );
        Ok(Json(json!({ "ok": true, "role": next_role })))
    })
}

pub async fn remove_class_member_handler(
    State(state): State<AppState>,
    AxumPath((id, target_uid)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<ApiError>)> {
    let user = require_user(&state, &headers)?;
    let cid = id.trim();
    let target = target_uid.trim();

    state.projects.with_conn(|conn| {
        let target_role = get_class_role(conn, cid, target);
        let Some(t_role) = target_role else {
            return Err(err(StatusCode::NOT_FOUND, "Anggota tidak ditemukan."));
        };
        if t_role == "owner" {
            return Err(err(
                StatusCode::BAD_REQUEST,
                "Pemilik kelas tidak dapat keluar; hapus kelas jika sudah selesai.",
            ));
        }

        let my_role = get_class_role(conn, cid, &user.id);
        let is_self = target == user.id;
        let is_owner = my_role.as_deref() == Some("owner") || user.is_superadmin();
        let is_teacher_removing_member = my_role.as_deref() == Some("teacher") && t_role == "member";
        if !is_self && !is_owner && !is_teacher_removing_member {
            return Err(err(StatusCode::FORBIDDEN, "Tidak diizinkan mengeluarkan anggota ini."));
        }

        let _ = conn.execute(
            "DELETE FROM class_members WHERE class_id = ?1 AND user_id = ?2",
            params![cid, target],
        );
        Ok(Json(json!({ "ok": true })))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::ProjectStore;

    #[test]
    fn extracts_auto_bom_and_schematic_thumb_safely() {
        let empty = extract_bom_and_thumb(r#"{"circuit":{"components":[],"wires":[]}}"#);
        assert_eq!(empty.2, 0);
        assert_eq!(empty.3, 0);
        assert!(empty.1.contains("[0,0,400,250]"));

        let sample = json!({
            "circuit": {
                "components": [
                    { "uid": "uno-1", "typeId": "UNO", "x": 100, "y": 100 },
                    { "uid": "led-1", "typeId": "LED_RED", "x": 320, "y": 120 },
                    { "uid": "led-2", "typeId": "LED_RED", "x": 380, "y": 120 },
                    { "uid": "kp-1", "typeId": "KEYPAD4X4", "x": 450, "y": 100 },
                    { "uid": "dm-1", "typeId": "DCMOTOR", "x": 580, "y": 100 },
                    { "uid": "note-1", "typeId": "TEXT_NOTE", "x": 10, "y": 10 }
                ],
                "wires": [
                    { "from": { "uid": "uno-1" }, "to": { "uid": "led-1" }, "color": "#ef4444" }
                ]
            }
        });
        let (bom_str, thumb_str, total, wire_cnt) = extract_bom_and_thumb(&sample.to_string());
        assert_eq!(total, 5);
        assert_eq!(wire_cnt, 1);
        let bom: Value = serde_json::from_str(&bom_str).unwrap();
        assert_eq!(bom.as_array().unwrap().len(), 4);
        assert!(bom.as_array().unwrap().iter().all(|b| b["typeId"] != "TEXT_NOTE"));
        let thumb: Value = serde_json::from_str(&thumb_str).unwrap();
        assert_eq!(thumb["wires"].as_array().unwrap().len(), 1);
        assert_eq!(approx_part_box("KEYPAD4X4"), (108, 120));
        assert_eq!(approx_part_box("DCMOTOR"), (96, 72));
    }

    #[test]
    fn feed_and_classes_schema_cascade_cleanly() {
        let store = ProjectStore::open_in_memory().unwrap();
        store.with_conn(|conn| {
            conn.execute(
                "INSERT INTO users (id, email, name, provider, provider_sub, role, disabled, created_at, last_login_at)
                 VALUES ('u1', 'guru@test.local', 'Bu Sari', 'google', 'sub1', 'user', 0, '2026-12-21T00:00:00Z', '2026-12-21T00:00:00Z')",
                [],
            ).unwrap();
            conn.execute(
                "INSERT INTO feed_posts (slug, title, description, category, board, author_id, author_name, created_at, updated_at)
                 VALUES ('p1234567', 'Blink', 'Demo', 'pembelajaran', 'arduino:avr:uno', 'u1', 'Bu Sari', '2026-12-21T00:00:00Z', '2026-12-21T00:00:00Z')",
                [],
            ).unwrap();
            conn.execute(
                "INSERT INTO feed_reactions (post_slug, user_id, kind, created_at) VALUES ('p1234567', 'u1', 'like', '2026-12-21T00:00:00Z')",
                [],
            ).unwrap();
            conn.execute(
                "INSERT INTO feed_comments (post_slug, user_id, author_name, body, created_at) VALUES ('p1234567', 'u1', 'Bu Sari', 'Halo', '2026-12-21T00:00:00Z')",
                [],
            ).unwrap();

            delete_feed_post_cascade(conn, "p1234567");
            let remain: i64 = conn
                .query_row(
                    "SELECT (SELECT COUNT(*) FROM feed_posts) + (SELECT COUNT(*) FROM feed_reactions) + (SELECT COUNT(*) FROM feed_comments)",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(remain, 0);

            let code = gen_invite_code();
            assert_eq!(code.len(), 8);
            assert!(code.bytes().all(|b| INVITE_ALPHABET.contains(&b)));
        });
    }
}

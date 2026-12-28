use axum::{
    extract::{ConnectInfo, Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::SocketAddr;

use super::{
    delete_feed_post_cascade, err, extract_bom_and_thumb, parse_category, require_user,
};
use crate::{
    auth::{resolve_caller, AuthUser},
    compiler::extract_client_ip,
    projects::{edit_token_hash_from_headers, is_authorized_for_project, now_iso_utc, ApiError},
    settings::{get_bool_setting, record_audit},
    AppState,
};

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

pub(super) fn parse_json_or(raw: &str, fallback: Value) -> Value {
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


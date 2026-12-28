use axum::{
    extract::{ConnectInfo, Path as AxumPath, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::SocketAddr;
use uuid::Uuid;

use super::{err, gen_invite_code, require_user};
use crate::{
    compiler::extract_client_ip,
    projects::{now_iso_utc, ApiError},
    settings::record_audit,
    AppState,
};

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


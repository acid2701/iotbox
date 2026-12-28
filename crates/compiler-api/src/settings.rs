use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::security::{mask_secret, MasterKey};

pub struct SettingDef {
    pub key: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub is_secret: bool,
    pub default_value: &'static str,
}

pub const SETTING_DEFS: &[SettingDef] = &[
    SettingDef {
        key: "oauth_google_enabled",
        label: "Aktifkan Login Google",
        category: "oauth_google",
        is_secret: false,
        default_value: "false",
    },
    SettingDef {
        key: "oauth_google_client_id",
        label: "Google Client ID",
        category: "oauth_google",
        is_secret: false,
        default_value: "",
    },
    SettingDef {
        key: "oauth_google_client_secret",
        label: "Google Client Secret",
        category: "oauth_google",
        is_secret: true,
        default_value: "",
    },
    SettingDef {
        key: "oauth_github_enabled",
        label: "Aktifkan Login GitHub",
        category: "oauth_github",
        is_secret: false,
        default_value: "false",
    },
    SettingDef {
        key: "oauth_github_client_id",
        label: "GitHub Client ID",
        category: "oauth_github",
        is_secret: false,
        default_value: "",
    },
    SettingDef {
        key: "oauth_github_client_secret",
        label: "GitHub Client Secret",
        category: "oauth_github",
        is_secret: true,
        default_value: "",
    },
    SettingDef {
        key: "flag_compiler_enabled",
        label: "Compiler Cloud Aktif",
        category: "flags",
        is_secret: false,
        default_value: "true",
    },
    SettingDef {
        key: "flag_public_share_enabled",
        label: "Simpan & Bagikan Link Aktif",
        category: "flags",
        is_secret: false,
        default_value: "true",
    },
    SettingDef {
        key: "flag_guest_projects_enabled",
        label: "Izinkan Simpan Cloud Tanpa Login",
        category: "flags",
        is_secret: false,
        default_value: "true",
    },
    SettingDef {
        key: "rate_compile_per_min",
        label: "Batas Compile / Menit / IP",
        category: "limits",
        is_secret: false,
        default_value: "20",
    },
    SettingDef {
        key: "rate_project_per_hour",
        label: "Batas Proyek Baru / Jam / IP",
        category: "limits",
        is_secret: false,
        default_value: "15",
    },
    SettingDef {
        key: "announcement_banner",
        label: "Pesan Pengumuman Topbar",
        category: "general",
        is_secret: false,
        default_value: "",
    },
];

pub fn find_setting_def(key: &str) -> Option<&'static SettingDef> {
    SETTING_DEFS.iter().find(|d| d.key == key)
}

pub fn get_setting_plain(conn: &Connection, key: &str, master: &MasterKey) -> Option<String> {
    let def = find_setting_def(key)?;
    let row: Option<(Option<String>, i64)> = conn
        .query_row(
            "SELECT value_enc, is_secret FROM app_settings WHERE key = ?1",
            params![key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    match row {
        Some((Some(raw), 1)) => master.decrypt(&raw),
        Some((Some(raw), _)) => Some(raw),
        Some((None, _)) => None,
        None => {
            if def.default_value.is_empty() {
                None
            } else {
                Some(def.default_value.to_string())
            }
        }
    }
}

pub fn get_bool_setting(conn: &Connection, key: &str, master: &MasterKey, fallback: bool) -> bool {
    match get_setting_plain(conn, key, master) {
        Some(v) => matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "on"),
        None => fallback,
    }
}

pub fn get_usize_setting(conn: &Connection, key: &str, master: &MasterKey, fallback: usize, min: usize, max: usize) -> usize {
    get_setting_plain(conn, key, master)
        .and_then(|v| v.trim().parse::<usize>().ok())
        .map(|n| n.clamp(min, max))
        .unwrap_or(fallback)
}

pub fn upsert_setting(
    conn: &Connection,
    key: &str,
    value: Option<&str>,
    master: &MasterKey,
    updated_by: &str,
    now: &str,
) -> Result<(), &'static str> {
    let def = find_setting_def(key).ok_or("Kunci pengaturan tidak dikenal.")?;
    let val_to_store: Option<String> = match value {
        None => None,
        Some(v) if def.is_secret => {
            let trimmed = v.trim();
            if trimmed.is_empty() {
                return Ok(());
            }
            Some(master.encrypt(trimmed)?)
        }
        Some(v) => Some(v.trim().to_string()),
    };

    if def.is_secret && val_to_store.is_none() {
        conn.execute("DELETE FROM app_settings WHERE key = ?1", params![key])
            .map_err(|_| "Gagal menghapus pengaturan.")?;
        return Ok(());
    }

    conn.execute(
        "INSERT INTO app_settings (key, value_enc, is_secret, updated_by, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(key) DO UPDATE SET
           value_enc = excluded.value_enc,
           is_secret = excluded.is_secret,
           updated_by = excluded.updated_by,
           updated_at = excluded.updated_at",
        params![key, val_to_store, if def.is_secret { 1 } else { 0 }, updated_by, now],
    )
    .map_err(|_| "Gagal menyimpan pengaturan.")?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicFlags {
    pub compiler_enabled: bool,
    pub public_share_enabled: bool,
    pub guest_projects_enabled: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthProvidersStatus {
    pub google: bool,
    pub github: bool,
}

pub fn oauth_provider_ready(conn: &Connection, provider: &str, master: &MasterKey) -> bool {
    let (en_k, id_k, sec_k) = match provider {
        "google" => ("oauth_google_enabled", "oauth_google_client_id", "oauth_google_client_secret"),
        "github" => ("oauth_github_enabled", "oauth_github_client_id", "oauth_github_client_secret"),
        _ => return false,
    };
    if !get_bool_setting(conn, en_k, master, false) {
        return false;
    }
    let id_ok = get_setting_plain(conn, id_k, master).map(|s| !s.trim().is_empty()).unwrap_or(false);
    let sec_ok = get_setting_plain(conn, sec_k, master).map(|s| !s.trim().is_empty()).unwrap_or(false);
    id_ok && sec_ok
}

pub fn get_public_flags(conn: &Connection, master: &MasterKey) -> PublicFlags {
    PublicFlags {
        compiler_enabled: get_bool_setting(conn, "flag_compiler_enabled", master, true),
        public_share_enabled: get_bool_setting(conn, "flag_public_share_enabled", master, true),
        guest_projects_enabled: get_bool_setting(conn, "flag_guest_projects_enabled", master, true),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminSettingItem {
    pub key: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub is_secret: bool,
    pub value: Option<String>,
    pub has_value: bool,
    pub masked: String,
    pub updated_by: Option<String>,
    pub updated_at: Option<String>,
}

pub fn list_admin_settings(conn: &Connection, master: &MasterKey) -> Vec<AdminSettingItem> {
    SETTING_DEFS
        .iter()
        .map(|def| {
            let row: Option<(Option<String>, Option<String>, Option<String>)> = conn
                .query_row(
                    "SELECT value_enc, updated_by, updated_at FROM app_settings WHERE key = ?1",
                    params![def.key],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .ok()
                .flatten();

            let (raw_opt, updated_by, updated_at) = match row {
                Some((v, u, t)) => (v, u, t),
                None => (None, None, None),
            };

            if def.is_secret {
                let decrypted = raw_opt.as_deref().and_then(|enc| master.decrypt(enc));
                let has_value = raw_opt.is_some();
                let masked = match decrypted.as_deref() {
                    Some(p) => mask_secret(p),
                    None if has_value => "•••• (kunci berubah)".to_string(),
                    None => String::new(),
                };
                AdminSettingItem {
                    key: def.key,
                    label: def.label,
                    category: def.category,
                    is_secret: true,
                    value: None,
                    has_value,
                    masked,
                    updated_by,
                    updated_at,
                }
            } else {
                let val = raw_opt.unwrap_or_else(|| def.default_value.to_string());
                let has_value = !val.trim().is_empty();
                AdminSettingItem {
                    key: def.key,
                    label: def.label,
                    category: def.category,
                    is_secret: false,
                    value: Some(val),
                    has_value,
                    masked: String::new(),
                    updated_by,
                    updated_at,
                }
            }
        })
        .collect()
}

pub fn record_audit(
    conn: &Connection,
    actor_id: Option<&str>,
    actor_email: Option<&str>,
    action: &str,
    target: Option<&str>,
    detail_json: Option<&str>,
    ip: Option<&str>,
    now: &str,
) {
    let _ = conn.execute(
        "INSERT INTO audit_logs (actor_id, actor_email, action, target, detail_json, ip, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![actor_id, actor_email, action, target, detail_json, ip, now],
    );
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogItem {
    pub id: i64,
    pub actor_id: Option<String>,
    pub actor_email: Option<String>,
    pub action: String,
    pub target: Option<String>,
    pub detail: Option<String>,
    pub ip: Option<String>,
    pub created_at: String,
}

pub fn list_audit_logs(conn: &Connection, limit: usize) -> rusqlite::Result<Vec<AuditLogItem>> {
    let lim = limit.clamp(1, 200) as i64;
    let mut stmt = conn.prepare(
        "SELECT id, actor_id, actor_email, action, target, detail_json, ip, created_at
         FROM audit_logs ORDER BY id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![lim], |r| {
        Ok(AuditLogItem {
            id: r.get(0)?,
            actor_id: r.get(1)?,
            actor_email: r.get(2)?,
            action: r.get(3)?,
            target: r.get(4)?,
            detail: r.get(5)?,
            ip: r.get(6)?,
            created_at: r.get(7)?,
        })
    })?;
    let mut out = Vec::new();
    for item in rows {
        out.push(item?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::ProjectStore;

    #[test]
    fn settings_encrypts_masks_and_checks_oauth_ready() {
        let store = ProjectStore::open_in_memory().unwrap();
        let key = MasterKey::test_key();
        store.with_conn(|c| {
            assert!(!oauth_provider_ready(c, "google", &key));
            upsert_setting(c, "oauth_google_enabled", Some("true"), &key, "a@example.com", "2026-12-29T00:00:00Z").unwrap();
            upsert_setting(c, "oauth_google_client_id", Some("cid-123"), &key, "a@example.com", "2026-12-29T00:00:00Z").unwrap();
            assert!(!oauth_provider_ready(c, "google", &key));
            upsert_setting(c, "oauth_google_client_secret", Some("supersecret9876"), &key, "a@example.com", "2026-12-29T00:00:00Z").unwrap();
            assert!(oauth_provider_ready(c, "google", &key));

            let raw_stored: String = c
                .query_row("SELECT value_enc FROM app_settings WHERE key = 'oauth_google_client_secret'", [], |r| r.get(0))
                .unwrap();
            assert_ne!(raw_stored, "supersecret9876");

            let items = list_admin_settings(c, &key);
            let sec_item = items.iter().find(|i| i.key == "oauth_google_client_secret").unwrap();
            assert!(sec_item.value.is_none());
            assert!(sec_item.has_value);
            assert_eq!(sec_item.masked, "••••9876");
        });
    }
}

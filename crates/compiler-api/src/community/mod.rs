mod classes;
mod feed;

pub use classes::*;
pub use feed::*;

use axum::{
    http::{HeaderMap, StatusCode},
    Json,
};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use uuid::Uuid;

use crate::{
    auth::{resolve_caller, AuthUser},
    projects::ApiError,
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
pub(super) const INVITE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

pub(super) fn err(status: StatusCode, msg: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { error: msg }))
}

pub(super) fn require_user(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<AuthUser, (StatusCode, Json<ApiError>)> {
    resolve_caller(state, headers)
        .user
        .ok_or_else(|| err(StatusCode::UNAUTHORIZED, "Silakan masuk terlebih dahulu."))
}

pub(super) fn parse_category(raw: Option<&str>) -> &'static str {
    let norm = raw.unwrap_or("umum").trim().to_ascii_lowercase();
    VALID_CATEGORIES
        .iter()
        .copied()
        .find(|c| *c == norm.as_str())
        .unwrap_or("umum")
}

pub(super) fn gen_invite_code() -> String {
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
pub(super) fn extract_bom_and_thumb(payload_json: &str) -> (String, String, i64, i64) {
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


#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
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

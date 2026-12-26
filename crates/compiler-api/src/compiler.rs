use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    net::IpAddr,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::process::Command;
use uuid::Uuid;

pub const ALLOWED_BOARDS: &[&str] = &[
    "arduino:avr:uno",
    "arduino:avr:nano",
    "arduino:avr:mega",
    "esp8266:esp8266:nodemcuv2",
    "esp8266:esp8266:d1_mini",
    "esp32:esp32:esp32",
    "esp32:esp32:esp32cam",
    "rp2040:rp2040:rpipico",
    "STMicroelectronics:stm32:GenF1:pnum=BLUEPILL_F103C8",
];
pub const MAX_SKETCH_BYTES: usize = 65_536;
const COMPILE_TIMEOUT: Duration = Duration::from_secs(110);
const QUEUE_WAIT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct CompilerConfig {
    pub arduino_cli_bin: String,
    pub arduino_data_dir: String,
    pub arduino_user_dir: String,
    pub arduino_downloads_dir: String,
}

impl CompilerConfig {
    pub fn from_env() -> Self {
        Self {
            arduino_cli_bin: std::env::var("ARDUINO_CLI_BIN")
                .unwrap_or_else(|_| "/usr/local/bin/arduino-cli".to_string()),
            arduino_data_dir: std::env::var("ARDUINO_DIRECTORIES_DATA")
                .unwrap_or_else(|_| "/opt/arduino-data".to_string()),
            arduino_user_dir: std::env::var("ARDUINO_DIRECTORIES_USER")
                .unwrap_or_else(|_| "/opt/arduino-user".to_string()),
            arduino_downloads_dir: std::env::var("ARDUINO_DIRECTORIES_DOWNLOADS")
                .unwrap_or_else(|_| "/opt/arduino-downloads".to_string()),
        }
    }
}

pub struct RateLimiter {
    max_requests: usize,
    window: Duration,
    hits: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl RateLimiter {
    pub fn new(max_requests: usize, window: Duration) -> Self {
        Self {
            max_requests,
            window,
            hits: Mutex::new(HashMap::new()),
        }
    }

    pub fn allow(&self, key: &str) -> bool {
        self.allow_with_limit(key, self.max_requests)
    }

    pub fn allow_with_limit(&self, key: &str, max_requests: usize) -> bool {
        if max_requests == 0 {
            return false;
        }
        let now = Instant::now();
        let mut map = self.hits.lock().unwrap_or_else(|e| e.into_inner());
        let queue = map.entry(key.to_string()).or_default();
        while let Some(&front) = queue.front() {
            if now.duration_since(front) >= self.window {
                queue.pop_front();
            } else {
                break;
            }
        }
        if queue.len() >= max_requests {
            return false;
        }
        queue.push_back(now);
        true
    }
}

pub fn extract_client_ip(headers: &HeaderMap, peer: Option<IpAddr>) -> String {
    for name in ["cf-connecting-ip", "x-real-ip"] {
        if let Some(val) = headers.get(name).and_then(|v| v.to_str().ok()) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    if let Some(val) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = val.split(',').next().map(str::trim).filter(|s| !s.is_empty()) {
            return first.to_string();
        }
    }
    peer.map(|ip| ip.to_string()).unwrap_or_else(|| "unknown".to_string())
}

pub fn validate_compile_input(sketch: &str, board: &str) -> Result<(), (StatusCode, &'static str)> {
    if !ALLOWED_BOARDS.contains(&board) {
        return Err((StatusCode::BAD_REQUEST, "Board FQBN tidak diizinkan."));
    }
    if sketch.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Kode sketch tidak boleh kosong."));
    }
    if sketch.len() > MAX_SKETCH_BYTES {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "Ukuran sketch melebihi batas 64 KB."));
    }
    Ok(())
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Deserialize)]
pub struct CompileRequest {
    pub sketch: String,
    #[serde(default = "default_board")]
    pub board: String,
}

fn default_board() -> String {
    "arduino:avr:uno".to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileResponse {
    pub ok: bool,
    pub board: String,
    pub hex: Option<String>,
    pub hex_base64: Option<String>,
    pub bin_base64: Option<String>,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u128,
    pub error: Option<String>,
}

fn err_response(
    status: StatusCode,
    board: String,
    msg: impl Into<String>,
    stdout: String,
    stderr: String,
    duration_ms: u128,
) -> (StatusCode, Json<CompileResponse>) {
    (
        status,
        Json(CompileResponse {
            ok: false,
            board,
            hex: None,
            hex_base64: None,
            bin_base64: None,
            stdout,
            stderr,
            duration_ms,
            error: Some(msg.into()),
        }),
    )
}

async fn read_optional_bytes(path: &Path) -> Option<Vec<u8>> {
    tokio::fs::read(path).await.ok()
}

pub async fn compile_handler(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    Json(req): Json<CompileRequest>,
) -> (StatusCode, Json<CompileResponse>) {
    let start = Instant::now();
    let board = req.board.trim().to_string();

    if let Err((status, msg)) = validate_compile_input(&req.sketch, &board) {
        return err_response(status, board, msg, String::new(), String::new(), 0);
    }

    let ip = extract_client_ip(&headers, Some(addr.ip()));
    let (compiler_on, compile_limit) = state.projects.with_conn(|conn| {
        (
            crate::settings::get_bool_setting(conn, "flag_compiler_enabled", &state.master_key, true),
            crate::settings::get_usize_setting(conn, "rate_compile_per_min", &state.master_key, 20, 1, 300),
        )
    });
    if !compiler_on {
        return err_response(
            StatusCode::SERVICE_UNAVAILABLE,
            board,
            "Layanan compiler sedang dinonaktifkan sementara oleh admin.",
            String::new(),
            String::new(),
            0,
        );
    }
    if !state.compile_limiter.allow_with_limit(&ip, compile_limit) {
        return err_response(
            StatusCode::TOO_MANY_REQUESTS,
            board,
            "Terlalu banyak permintaan compile. Coba lagi sebentar.",
            String::new(),
            String::new(),
            0,
        );
    }

    let permit = match tokio::time::timeout(QUEUE_WAIT_TIMEOUT, state.compile_semaphore.acquire()).await {
        Ok(Ok(p)) => p,
        _ => {
            return err_response(
                StatusCode::SERVICE_UNAVAILABLE,
                board,
                "Antrean compiler penuh. Silakan coba lagi.",
                String::new(),
                String::new(),
                start.elapsed().as_millis(),
            );
        }
    };

    let work_root = std::env::temp_dir().join(format!("compile-{}", Uuid::new_v4()));
    let _guard = TempDirGuard(work_root.clone());
    let sketch_dir = work_root.join("sketch");
    let out_dir = work_root.join("out");
    let build_dir = work_root.join("build");

    if let Err(e) = tokio::fs::create_dir_all(&sketch_dir).await
        .and(tokio::fs::create_dir_all(&out_dir).await)
        .and(tokio::fs::create_dir_all(&build_dir).await)
    {
        return err_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            board,
            format!("Gagal menyiapkan sandbox sementara: {e}"),
            String::new(),
            String::new(),
            start.elapsed().as_millis(),
        );
    }

    let sketch_file = sketch_dir.join("sketch.ino");
    if let Err(e) = tokio::fs::write(&sketch_file, req.sketch.as_bytes()).await {
        return err_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            board,
            format!("Gagal menulis file sketch: {e}"),
            String::new(),
            String::new(),
            start.elapsed().as_millis(),
        );
    }

    let mut cmd = Command::new(&state.compiler.arduino_cli_bin);
    cmd.kill_on_drop(true)
        .arg("compile")
        .arg("--fqbn")
        .arg(&board)
        .arg("--no-color")
        .arg("--output-dir")
        .arg(&out_dir)
        .arg("--build-path")
        .arg(&build_dir)
        .arg(&sketch_dir)
        .env("ARDUINO_DIRECTORIES_DATA", &state.compiler.arduino_data_dir)
        .env("ARDUINO_DIRECTORIES_USER", &state.compiler.arduino_user_dir)
        .env("ARDUINO_DIRECTORIES_DOWNLOADS", &state.compiler.arduino_downloads_dir)
        .env("HOME", &work_root);

    let output = match tokio::time::timeout(COMPILE_TIMEOUT, cmd.output()).await {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => {
            drop(permit);
            return err_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                board,
                format!("Gagal menjalankan compiler: {e}"),
                String::new(),
                String::new(),
                start.elapsed().as_millis(),
            );
        }
        Err(_) => {
            drop(permit);
            return err_response(
                StatusCode::GATEWAY_TIMEOUT,
                board,
                "Kompilasi melebihi batas waktu 110 detik.",
                String::new(),
                String::new(),
                start.elapsed().as_millis(),
            );
        }
    };
    drop(permit);

    let prefix = format!("{}/", sketch_dir.display());
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).replace(&prefix, "");
    let elapsed = start.elapsed().as_millis();

    if !output.status.success() {
        return err_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            board,
            "Kompilasi sketch gagal. Periksa pesan error.",
            stdout,
            stderr,
            elapsed,
        );
    }

    let hex_bytes = read_optional_bytes(&out_dir.join("sketch.ino.hex")).await;
    let bin_bytes = if board.starts_with("rp2040:") {
        match read_optional_bytes(&out_dir.join("sketch.ino.uf2")).await {
            Some(b) => Some(b),
            None => read_optional_bytes(&out_dir.join("sketch.ino.bin")).await,
        }
    } else {
        read_optional_bytes(&out_dir.join("sketch.ino.bin")).await
    };
    if hex_bytes.is_none() && bin_bytes.is_none() {
        return err_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            board,
            "Berkas keluaran firmware (.hex/.bin) tidak ditemukan.",
            stdout,
            stderr,
            elapsed,
        );
    }

    (
        StatusCode::OK,
        Json(CompileResponse {
            ok: true,
            board,
            hex: hex_bytes.as_deref().map(|b| String::from_utf8_lossy(b).into_owned()),
            hex_base64: hex_bytes.as_deref().map(|b| B64.encode(b)),
            bin_base64: bin_bytes.as_deref().map(|b| B64.encode(b)),
            stdout,
            stderr,
            duration_ms: elapsed,
            error: None,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_disallowed_fqbn() {
        let err = validate_compile_input("void setup(){} void loop(){}", "illegal:board:fqbn").unwrap_err();
        assert_eq!(err.0, StatusCode::BAD_REQUEST);
    }

    #[test]
    fn rejects_oversized_and_empty_sketch() {
        assert_eq!(validate_compile_input("   ", "arduino:avr:uno").unwrap_err().0, StatusCode::BAD_REQUEST);
        let big = "a".repeat(MAX_SKETCH_BYTES + 1);
        assert_eq!(validate_compile_input(&big, "arduino:avr:uno").unwrap_err().0, StatusCode::PAYLOAD_TOO_LARGE);
        assert!(validate_compile_input("void setup(){} void loop(){}", "arduino:avr:uno").is_ok());
        assert!(validate_compile_input("void setup(){} void loop(){}", "esp8266:esp8266:nodemcuv2").is_ok());
        assert!(validate_compile_input("void setup(){} void loop(){}", "esp8266:esp8266:d1_mini").is_ok());
        assert!(validate_compile_input("void setup(){} void loop(){}", "esp32:esp32:esp32").is_ok());
        assert!(validate_compile_input("void setup(){} void loop(){}", "esp32:esp32:esp32cam").is_ok());
        assert!(validate_compile_input("void setup(){} void loop(){}", "rp2040:rp2040:rpipico").is_ok());
        assert!(validate_compile_input("void setup(){} void loop(){}", "STMicroelectronics:stm32:GenF1:pnum=BLUEPILL_F103C8").is_ok());
    }

    #[test]
    fn rate_limiter_blocks_after_limit() {
        let lim = RateLimiter::new(2, Duration::from_secs(60));
        assert!(lim.allow("1.2.3.4"));
        assert!(lim.allow("1.2.3.4"));
        assert!(!lim.allow("1.2.3.4"));
        assert!(lim.allow("5.6.7.8"));
    }
}

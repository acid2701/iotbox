use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use axum::http::{header, HeaderMap, HeaderValue};
use base64::{engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64_URL}, Engine as _};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const GUEST_COOKIE_NAME: &str = "iot_guest";
pub const SESSION_COOKIE_NAME: &str = "iot_session";
pub const OAUTH_STATE_COOKIE_NAME: &str = "iot_oauth_state";
pub const GUEST_COOKIE_MAX_AGE: i64 = 365 * 24 * 3600;
pub const SESSION_COOKIE_MAX_AGE: i64 = 14 * 24 * 3600;
pub const OAUTH_STATE_COOKIE_MAX_AGE: i64 = 600;

pub fn pkce_code_challenge_s256(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    B64_URL.encode(digest)
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}

pub fn const_time_eq(a: &str, b: &str) -> bool {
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

pub fn random_token() -> String {
    format!(
        "{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    )
}

pub fn parse_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(raw) = value.to_str() else { continue };
        for part in raw.split(';') {
            let trimmed = part.trim();
            if let Some((k, v)) = trimmed.split_once('=') {
                if k.trim() == name {
                    let val = v.trim();
                    if !val.is_empty() && val.len() <= 256 {
                        return Some(val.to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn is_cookie_secure(headers: &HeaderMap) -> bool {
    if let Ok(v) = std::env::var("COOKIE_SECURE") {
        let low = v.trim().to_ascii_lowercase();
        if low == "0" || low == "false" || low == "no" {
            return false;
        }
        if low == "1" || low == "true" || low == "yes" {
            return true;
        }
    }
    if let Some(proto) = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
    {
        return proto.trim().eq_ignore_ascii_case("https");
    }
    if let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
        let h = host.trim().to_ascii_lowercase();
        if h.starts_with("localhost") || h.starts_with("127.0.0.1") {
            return false;
        }
    }
    true
}

pub fn build_set_cookie(name: &str, value: &str, max_age_secs: i64, secure: bool) -> Option<HeaderValue> {
    let sec = if secure { "; Secure" } else { "" };
    let cookie = format!("{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{sec}");
    HeaderValue::from_str(&cookie).ok()
}

pub fn build_clear_cookie(name: &str, secure: bool) -> Option<HeaderValue> {
    build_set_cookie(name, "", 0, secure)
}

pub fn sanitize_return_to(raw: Option<&str>) -> String {
    let s = raw.unwrap_or("/").trim();
    if s.starts_with('/') && !s.starts_with("//") && !s.contains('\\') && s.len() <= 256 {
        s.to_string()
    } else {
        "/".to_string()
    }
}

pub fn mask_secret(plaintext: &str) -> String {
    let chars: Vec<char> = plaintext.chars().collect();
    if chars.len() >= 8 {
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("••••{tail}")
    } else if chars.is_empty() {
        String::new()
    } else {
        "••••".to_string()
    }
}

#[derive(Clone)]
pub struct MasterKey {
    bytes: [u8; 32],
    pub configured: bool,
}

impl MasterKey {
    pub fn from_env() -> Self {
        if let Ok(raw) = std::env::var("SETTINGS_MASTER_KEY") {
            let trimmed = raw.trim();
            if let Some(bytes) = decode_32_bytes(trimmed) {
                return Self { bytes, configured: true };
            }
            eprintln!("PERINGATAN: SETTINGS_MASTER_KEY tidak valid (harus 64 hex atau base64 32 byte). Memakai kunci sementara di memori.");
        } else {
            eprintln!("PERINGATAN: SETTINGS_MASTER_KEY belum diatur. Rahasia OAuth yang disimpan akan memakai kunci sementara di memori.");
        }
        let mut bytes = [0u8; 32];
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        bytes[..16].copy_from_slice(a.as_bytes());
        bytes[16..].copy_from_slice(b.as_bytes());
        Self { bytes, configured: false }
    }

    #[cfg(test)]
    pub fn test_key() -> Self {
        Self {
            bytes: [7u8; 32],
            configured: true,
        }
    }

    pub fn encrypt(&self, plaintext: &str) -> Result<String, &'static str> {
        let cipher = Aes256Gcm::new_from_slice(&self.bytes)
            .map_err(|_| "Kunci enkripsi tidak valid.")?;
        let nonce_uuid = Uuid::new_v4();
        let nonce_bytes: [u8; 12] = nonce_uuid.as_bytes()[..12]
            .try_into()
            .map_err(|_| "Gagal membuat nonce.")?;
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|_| "Gagal mengenkripsi rahasia.")?;
        let mut out = Vec::with_capacity(12 + ciphertext.len());
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(B64.encode(out))
    }

    pub fn decrypt(&self, encoded: &str) -> Option<String> {
        let raw = B64.decode(encoded.trim()).ok()?;
        if raw.len() <= 12 {
            return None;
        }
        let (nonce_bytes, ciphertext) = raw.split_at(12);
        let cipher = Aes256Gcm::new_from_slice(&self.bytes).ok()?;
        let plain = cipher.decrypt(Nonce::from_slice(nonce_bytes), ciphertext).ok()?;
        String::from_utf8(plain).ok()
    }
}

fn decode_32_bytes(s: &str) -> Option<[u8; 32]> {
    if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut out = [0u8; 32];
        for i in 0..32 {
            out[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
        }
        return Some(out);
    }
    let decoded = B64.decode(s).ok()?;
    if decoded.len() == 32 {
        let mut out = [0u8; 32];
        out.copy_from_slice(&decoded);
        return Some(out);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aes_gcm_roundtrip_and_mask() {
        let key = MasterKey::test_key();
        let enc = key.encrypt("dummy_secret_value_1234").unwrap();
        assert_ne!(enc, "dummy_secret_value_1234");
        assert_eq!(key.decrypt(&enc).as_deref(), Some("dummy_secret_value_1234"));
        assert_eq!(mask_secret("dummy_secret_value_1234"), "••••1234");
        assert_eq!(mask_secret("abc"), "••••");
    }

    #[test]
    fn cookie_parsing_and_return_to() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, "foo=bar; iot_guest=tok123; baz=1".parse().unwrap());
        assert_eq!(parse_cookie(&h, GUEST_COOKIE_NAME).as_deref(), Some("tok123"));
        assert_eq!(sanitize_return_to(Some("/admin")), "/admin");
        assert_eq!(sanitize_return_to(Some("//evil.com")), "/");
        assert_eq!(sanitize_return_to(Some("https://evil.com")), "/");
    }

    #[test]
    fn pkce_s256_matches_rfc7636_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_code_challenge_s256(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}

//! Phần thuần Rust, có kiểm thử
use sha2::{Digest, Sha256};

/// Loại yêu cầu Zalo Web cần chặn (cùng luật với bản Electron)
pub fn zalo_block_kind(url: &str, seen: bool, typing: bool, online: bool) -> Option<&'static str> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let zalo = ["zalo.me", "zaloapp.com"].iter().any(|d| host == *d || host.ends_with(&format!(".{d}")));
    if !zalo {
        return None;
    }
    let path = path.split('?').next().unwrap_or("");
    if seen && ["api/message/seenv2", "api/message/deliveredv2", "api/group/seenv2", "api/group/deliveredv2"].contains(&path) {
        return Some("seen");
    }
    if typing && ["api/message/typing", "api/group/typing"].contains(&path) {
        return Some("typing");
    }
    if online && path == "api/social/profile/ping" {
        return Some("online");
    }
    None
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn pin_hash(pin: &str, salt: &str) -> String {
    let mut h = Sha256::digest(format!("{salt}:{pin}").as_bytes());
    for _ in 0..200_000 {
        h = Sha256::digest(&h);
    }
    hex(&h)
}

/// Số tin chưa đọc từ tiêu đề dạng "(3) Zalo"
pub fn unread(title: &str) -> u64 {
    title.strip_prefix('(').and_then(|s| s.split_once(')')).and_then(|(n, _)| n.trim_end_matches('+').parse().ok()).unwrap_or(0)
}

pub fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules() {
        assert_eq!(zalo_block_kind("https://tt-chat2-wpa.chat.zalo.me/api/message/seenv2?x=1", true, true, true), Some("seen"));
        assert_eq!(zalo_block_kind("https://tt-group-wpa.chat.zalo.me/api/group/typing", true, true, true), Some("typing"));
        assert_eq!(zalo_block_kind("https://tt-chat2-wpa.chat.zalo.me/api/message/sms", true, true, true), None);
        assert_eq!(zalo_block_kind("https://evilzalo.me/api/message/seenv2", true, true, true), None);
        assert_eq!(zalo_block_kind("https://chat.zalo.me/api/message/seenv2", false, true, true), None);
    }
    #[test]
    fn small() {
        assert_eq!(unread("(12) Messenger"), 12);
        assert_eq!(unread("Zalo"), 0);
        assert!(version_key("0.1.10") > version_key("0.1.9"));
        assert_ne!(pin_hash("1234", "a"), pin_hash("1234", "b"));
    }
}

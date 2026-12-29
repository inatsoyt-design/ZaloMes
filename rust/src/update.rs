//! Tự cập nhật từ GitHub Releases (các bản gắn thẻ rs-v*)
use crate::logic::{hex, version_key};
use sha2::{Digest, Sha256};

const API: &str = "https://api.github.com/repos/inatsoyt-design/ZaloMes/releases?per_page=30";

/// Trả về Some(phiên bản) nếu đã tải và thay file exe xong
pub fn check(current: &str, on_found: impl Fn(&str)) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let text = ureq::get(API).header("User-Agent", "ZaloMes").call()?.body_mut().read_to_string()?;
    let list: serde_json::Value = serde_json::from_str(&text)?;
    let best = list.as_array().into_iter().flatten()
        .filter_map(|r| Some((r["tag_name"].as_str()?.strip_prefix("rs-v")?.to_string(), r)))
        .max_by_key(|(v, _)| version_key(v));
    let Some((version, release)) = best else { return Ok(None) };
    if version_key(&version) <= version_key(current) {
        return Ok(None);
    }
    let asset = release["assets"].as_array().into_iter().flatten()
        .find(|a| a["name"] == "ZaloMes-rs.exe").ok_or("thiếu file cập nhật")?;
    let digest = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).ok_or("thiếu mã kiểm tra")?;
    let url = asset["browser_download_url"].as_str().ok_or("thiếu đường dẫn")?;
    on_found(&version);
    let data = ureq::get(url).header("User-Agent", "ZaloMes").call()?.body_mut()
        .with_config().limit(100 << 20).read_to_vec()?;
    if hex(&Sha256::digest(&data)) != digest {
        return Err("file tải về không khớp mã kiểm tra".into());
    }
    let tmp = std::env::temp_dir().join("ZaloMes-update.exe");
    std::fs::write(&tmp, &data)?;
    self_replace::self_replace(&tmp)?;
    let _ = std::fs::remove_file(tmp);
    Ok(Some(version))
}

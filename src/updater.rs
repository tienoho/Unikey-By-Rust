//! Kiểm tra và tự động cập nhật từ GitHub Releases qua WinHTTP + xác thực SHA-256.

use crate::winutil::{canonical_exe_path, wide};
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::fmt::Write;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::*;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct ReleaseManifest {
    pub version: String,
    #[serde(default)]
    pub tag: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    UpToDate,
    Available(ReleaseManifest),
    NoReleaseYet,
}

fn sibling_path(exe: &Path, suffix: &str) -> PathBuf {
    let mut s = exe.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

/// Xoá các file `.exe.old` / `.exe.new` còn sót sau khi cập nhật.
pub fn cleanup_old_files() {
    let Some(exe) = canonical_exe_path() else {
        return;
    };
    let _ = fs::remove_file(sibling_path(&exe, ".old"));
    let _ = fs::remove_file(sibling_path(&exe, ".new"));
}

fn parse_semver(s: &str) -> Option<(u32, u32, u32)> {
    let core = s
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut it = core.split('.');
    let major = it.next()?.parse::<u32>().ok()?;
    let minor = it.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = it.next().unwrap_or("0").parse::<u32>().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, remote: &str) -> bool {
    match (parse_semver(current), parse_semver(remote)) {
        (Some(c), Some(r)) => r > c,
        _ => false,
    }
}

fn parse_github_https_url(url: &str) -> Result<(String, String), String> {
    let rest = url
        .trim()
        .strip_prefix("https://")
        .ok_or_else(|| "Chỉ chấp nhận URL HTTPS".to_string())?;
    let (host, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let host_lc = host.to_ascii_lowercase();
    if host_lc.is_empty() || host_lc.contains(['@', ':']) {
        return Err("Tên miền không hợp lệ".into());
    }
    let allowed = host_lc == "github.com"
        || host_lc == "api.github.com"
        || host_lc.ends_with(".githubusercontent.com");
    if !allowed {
        return Err(format!("Từ chối tên miền không tin cậy: {host_lc}"));
    }
    Ok((host_lc, path.to_string()))
}

struct HttpHandle(*mut c_void);

impl Drop for HttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn http_get(url: &str, max_bytes: usize) -> Result<(u32, Vec<u8>), String> {
    let (host, path) = parse_github_https_url(url)?;
    unsafe {
        let agent = wide("Unikey-rs-Updater");
        let mut sess = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        );
        if sess.is_null() {
            sess = WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                null(),
                null(),
                0,
            );
        }
        if sess.is_null() {
            return Err("Không khởi tạo được WinHTTP".into());
        }
        let session = HttpHandle(sess);
        WinHttpSetTimeouts(session.0, 5000, 6000, 10000, 20000);

        let host_w = wide(&host);
        let conn_ptr = WinHttpConnect(session.0, host_w.as_ptr(), 443, 0);
        if conn_ptr.is_null() {
            return Err("Không kết nối được máy chủ GitHub".into());
        }
        let conn = HttpHandle(conn_ptr);

        let verb = wide("GET");
        let path_w = wide(&path);
        let req_ptr = WinHttpOpenRequest(
            conn.0,
            verb.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        );
        if req_ptr.is_null() {
            return Err("Không tạo được yêu cầu HTTPS".into());
        }
        let req = HttpHandle(req_ptr);

        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0 {
            return Err("Gửi yêu cầu mạng thất bại".into());
        }
        if WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return Err("Không nhận được phản hồi từ máy chủ".into());
        }

        let mut status: u32 = 0;
        let mut status_len = size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &mut status as *mut u32 as *mut c_void,
            &mut status_len,
            null_mut(),
        ) == 0
        {
            return Err("Không đọc được mã trạng thái HTTP".into());
        }

        let mut out = Vec::new();
        let mut buf = [0u8; 16 * 1024];
        loop {
            let mut read: u32 = 0;
            if WinHttpReadData(
                req.0,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut read,
            ) == 0
            {
                return Err("Lỗi khi tải dữ liệu cập nhật".into());
            }
            if read == 0 {
                break;
            }
            if out.len().saturating_add(read as usize) > max_bytes {
                return Err("Dung lượng tệp vượt quá giới hạn cho phép".into());
            }
            out.extend_from_slice(&buf[..read as usize]);
        }
        Ok((status, out))
    }
}

pub fn check_latest(repo: &str) -> Result<CheckOutcome, String> {
    let repo = repo.trim().trim_matches('/');
    let mut parts = repo.split('/');
    let valid = matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(o), Some(r), None) if !o.is_empty() && !r.is_empty() && !repo.contains(['?', '#', ' '])
    );
    if !valid {
        return Err("Tên kho GitHub không hợp lệ".into());
    }
    let url = format!("https://github.com/{repo}/releases/latest/download/latest.json");
    let (status, body) = http_get(&url, 64 * 1024)?;
    if status == 404 {
        return Ok(CheckOutcome::NoReleaseYet);
    }
    if status != 200 {
        return Err(format!("Máy chủ trả về HTTP {status}"));
    }
    let manifest: ReleaseManifest = serde_json::from_slice(&body)
        .map_err(|_| "Tệp latest.json không đúng định dạng".to_string())?;
    if is_newer_version(env!("CARGO_PKG_VERSION"), &manifest.version) {
        Ok(CheckOutcome::Available(manifest))
    } else {
        Ok(CheckOutcome::UpToDate)
    }
}

pub fn download_and_stage(m: &ReleaseManifest) -> Result<PathBuf, String> {
    if m.sha256.len() != 64 || !m.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Mã kiểm tra SHA-256 trong bản phát hành không hợp lệ".into());
    }
    let (status, bytes) = http_get(&m.url, 32 * 1024 * 1024)?;
    if status != 200 {
        return Err(format!("Tải bản cập nhật thất bại (HTTP {status})"));
    }
    if bytes.len() < 200 * 1024 || !bytes.starts_with(b"MZ") {
        return Err("Tệp tải về không phải tệp thực thi Windows hợp lệ".into());
    }
    let digest = sha256_hex(&bytes);
    if !digest.eq_ignore_ascii_case(&m.sha256) {
        return Err("Xác thực SHA-256 thất bại, đã huỷ cập nhật".into());
    }

    let exe =
        canonical_exe_path().ok_or_else(|| "Không xác định được đường dẫn exe".to_string())?;
    let new_path = sibling_path(&exe, ".new");
    let old_path = sibling_path(&exe, ".old");
    fs::write(&new_path, &bytes).map_err(|e| format!("Không ghi được tệp mới: {e}"))?;
    let _ = fs::remove_file(&old_path);
    if let Err(e) = fs::rename(&exe, &old_path) {
        let _ = fs::remove_file(&new_path);
        return Err(format!("Không thể thay thế tệp đang chạy: {e}"));
    }
    if let Err(e) = fs::rename(&new_path, &exe) {
        let _ = fs::rename(&old_path, &exe);
        return Err(format!("Không thể kích hoạt bản mới: {e}"));
    }
    Ok(exe)
}

// ---------------------------------------------------------------- SHA-256

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (slot, chunk) in w[..16].iter_mut().zip(block.chunks_exact(4)) {
            *slot = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        let delta = [a, b, c, d, e, f, g, hh];
        for (acc, v) in h.iter_mut().zip(delta) {
            *acc = acc.wrapping_add(v);
        }
    }

    let mut out = String::with_capacity(64);
    for word in h {
        let _ = write!(out, "{word:08x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn semver_comparison() {
        assert!(is_newer_version("0.2.0", "0.2.1"));
        assert!(is_newer_version("0.2.9", "v0.10.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.3.0", "0.2.9"));
        assert!(!is_newer_version("0.2.0", "invalid"));
    }

    #[test]
    fn github_url_guard() {
        assert_eq!(
            parse_github_https_url("https://github.com/tienoho/Unikey-By-Rust/releases/latest"),
            Ok((
                "github.com".into(),
                "/tienoho/Unikey-By-Rust/releases/latest".into()
            ))
        );
        assert!(parse_github_https_url("https://objects.githubusercontent.com/abc").is_ok());
        assert!(parse_github_https_url("http://github.com/a/b").is_err());
        assert!(parse_github_https_url("https://evil.com/unikey.exe").is_err());
        assert!(parse_github_https_url("https://github.com@evil.com/unikey.exe").is_err());
    }
}

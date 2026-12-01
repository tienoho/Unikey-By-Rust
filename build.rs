//! Nhúng icon, manifest (DPI per-monitor, UTF-8) và thông tin phiên bản vào file .exe.

#[path = "src/iconart.rs"]
#[allow(dead_code)]
mod iconart;

use std::{env, fs, path::PathBuf};

/// ICO gồm các ảnh BMP 32 bit (đủ tốt cho 16..64 px).
fn build_ico(sizes: &[usize]) -> Vec<u8> {
    let mut images: Vec<Vec<u8>> = Vec::new();
    for &s in sizes {
        let rgba = iconart::render(s, true);
        let mut img = Vec::new();
        img.extend_from_slice(&40u32.to_le_bytes());
        img.extend_from_slice(&(s as u32).to_le_bytes());
        img.extend_from_slice(&((s * 2) as u32).to_le_bytes());
        img.extend_from_slice(&1u16.to_le_bytes());
        img.extend_from_slice(&32u16.to_le_bytes());
        img.extend_from_slice(&[0u8; 24]);
        for y in (0..s).rev() {
            for x in 0..s {
                let o = (y * s + x) * 4;
                img.extend_from_slice(&[rgba[o + 2], rgba[o + 1], rgba[o], rgba[o + 3]]);
            }
        }
        img.extend(std::iter::repeat_n(0u8, s.div_ceil(32) * 4 * s));
        images.push(img);
    }
    let mut ico = vec![0, 0, 1, 0];
    ico.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len();
    for (i, &s) in sizes.iter().enumerate() {
        ico.extend_from_slice(&[s as u8, s as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(images[i].len() as u32).to_le_bytes());
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += images[i].len();
    }
    for img in images {
        ico.extend_from_slice(&img);
    }
    ico
}

fn parse_github_slug(url: &str) -> Option<String> {
    let u = url.trim().trim_end_matches('/');
    let rest = if let Some(i) = u.find("github.com:") {
        &u[i + "github.com:".len()..]
    } else if let Some(i) = u.find("github.com/") {
        &u[i + "github.com/".len()..]
    } else {
        return None;
    };
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let mut parts = rest.split('/');
    let owner = parts.next().filter(|s| !s.is_empty())?;
    let repo = parts.next().filter(|s| !s.is_empty())?;
    if parts.next().is_some() {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

fn detect_repo() -> String {
    for key in ["UNIKEY_REPO", "GITHUB_REPOSITORY"] {
        if let Ok(val) = env::var(key) {
            let t = val.trim();
            if t.contains('/') && !t.is_empty() {
                return t.to_string();
            }
        }
    }
    if let Ok(out) = std::process::Command::new("git")
        .args(["config", "--get", "remote.origin.url"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            if let Some(slug) = parse_github_slug(&s) {
                return slug;
            }
        }
    }
    "tienoho/Unikey-By-Rust".to_string()
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/iconart.rs");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    if std::path::Path::new(".git/config").exists() {
        println!("cargo:rerun-if-changed=.git/config");
    }
    println!("cargo:rerun-if-env-changed=UNIKEY_REPO");
    println!("cargo:rerun-if-env-changed=GITHUB_REPOSITORY");
    println!("cargo:rustc-env=UNIKEY_REPO={}", detect_repo());
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ico = out.join("icon.ico");
    fs::write(&ico, build_ico(&[16, 24, 32, 48, 64])).unwrap();

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("assets")
        .join("app.manifest");
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let nums: Vec<String> = version.split('.').map(str::to_string).collect();
    let (a, b, c) = (&nums[0], &nums[1], &nums[2]);
    let fwd = |p: &PathBuf| p.display().to_string().replace('\\', "/");
    let rc = format!(
        r#"1 ICON "{ico}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},0
PRODUCTVERSION {a},{b},{c},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Unikey-rs - Bo go tieng Viet"
      VALUE "ProductName", "Unikey-rs"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "unikey.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#,
        ico = fwd(&ico),
        manifest = fwd(&manifest),
    );
    let rc_path = out.join("app.rc");
    fs::write(&rc_path, rc).unwrap();
    embed_resource::compile(rc_path, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}

//! Tiện ích Windows dùng chung cho tiến trình nền và cửa sổ cài đặt.

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const DAEMON_CLASS: &str = "UnikeyRsWindow";
pub const SETTINGS_TITLE: &str = "Unikey-rs – Cài đặt";
pub const WM_RELOAD: u32 = WM_APP + 3;
pub const WM_OPEN_SETTINGS: u32 = WM_APP + 4;
pub const WM_QUIT_DAEMON: u32 = WM_APP + 5;
pub const WM_UPDATE_STAGED: u32 = WM_APP + 6;

pub fn acquire_mutex_with_retry(name: &str, retry: bool) -> Option<usize> {
    let attempts = if retry { 30 } else { 1 };
    let wname = wide(name);
    for i in 0..attempts {
        unsafe {
            let m = CreateMutexW(null(), 0, wname.as_ptr());
            if m as usize == 0 {
                return None;
            }
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return Some(m as usize);
            }
            CloseHandle(m as _);
            if retry && i + 1 < attempts {
                Sleep(60);
            }
        }
    }
    None
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Cắt hậu tố `.old` (nếu có) khỏi đường dẫn `.exe` khi tiến trình vừa được hoán đổi lúc đang chạy.
pub fn strip_old_exe_suffix(path: PathBuf) -> PathBuf {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        let bytes = name.as_bytes();
        if bytes.len() > 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".old") {
            let trimmed = &name[..name.len() - 4];
            return path.with_file_name(trimmed);
        }
    }
    path
}

/// Đường dẫn chuẩn tới file `.exe` gốc (không bị dính `.old` sau khi tự cập nhật).
pub fn canonical_exe_path() -> Option<PathBuf> {
    std::env::current_exe().ok().map(strip_old_exe_suffix)
}

/// Chuẩn hoá tên file .exe người dùng nhập (hoặc dán đường dẫn) để loại trừ.
/// Tự bổ sung `.exe` nếu thiếu phần mở rộng và chặn chính `unikey.exe`.
pub fn normalize_exe_name(input: &str) -> Option<String> {
    let trimmed = input.trim().trim_matches('"').trim();
    let base = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if base.is_empty() || base == "unikey" || base == "unikey.exe" {
        return None;
    }
    if base.contains('.') {
        Some(base)
    } else {
        Some(format!("{base}.exe"))
    }
}

/// Tên file .exe (chữ thường) của tiến trình sở hữu cửa sổ; rỗng nếu không đọc được.
pub fn exe_of_window(hwnd: usize) -> String {
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd as HWND, &mut pid);
        if pid == 0 {
            return String::new();
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h as usize == 0 {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase()
    }
}

/// Danh sách tên .exe của các cửa sổ đang hiển thị (đã bỏ trùng, lọc `unikey.exe`, sắp xếp).
pub fn running_apps() -> Vec<String> {
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        if IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 {
            let list = &mut *(lparam as *mut Vec<String>);
            let exe = exe_of_window(hwnd as usize);
            if !exe.is_empty() && exe != "unikey.exe" {
                list.push(exe);
            }
        }
        1
    }
    let mut list: Vec<String> = Vec::new();
    unsafe {
        EnumWindows(Some(cb), &mut list as *mut _ as LPARAM);
    }
    list.sort();
    list.dedup();
    list
}

pub fn find_daemon() -> usize {
    unsafe { FindWindowW(wide(DAEMON_CLASS).as_ptr(), null()) as usize }
}

pub fn post_to_daemon(msg: u32) -> bool {
    let h = find_daemon();
    h != 0 && unsafe { PostMessageW(h as HWND, msg, 0, 0) != 0 }
}

/// Đồng bộ màu thanh tiêu đề & bo góc Windows 11 với giao diện tối/sáng qua `dwmapi.dll`.
/// An toàn trên Windows 10 (thuộc tính mới được hệ thống bỏ qua nhẹ nhàng).
pub fn sync_window_chrome(title: &str, dark: bool, bg: [u8; 3], text: [u8; 3]) -> bool {
    unsafe {
        let hwnd = FindWindowW(null(), wide(title).as_ptr());
        if hwnd as usize == 0 {
            return false;
        }
        let lib = LoadLibraryW(wide("dwmapi.dll").as_ptr());
        if lib as usize == 0 {
            return true;
        }
        if let Some(proc) = GetProcAddress(lib, c"DwmSetWindowAttribute".as_ptr().cast::<u8>()) {
            let set_attr: unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32 =
                std::mem::transmute(proc);
            let dark_val: i32 = i32::from(dark);
            if set_attr(
                hwnd,
                20,
                &dark_val as *const _ as *const c_void,
                size_of::<i32>() as u32,
            ) < 0
            {
                let _ = set_attr(
                    hwnd,
                    19,
                    &dark_val as *const _ as *const c_void,
                    size_of::<i32>() as u32,
                );
            }
            let corner_round: i32 = 2; // DWMWCP_ROUND
            let _ = set_attr(
                hwnd,
                33,
                &corner_round as *const _ as *const c_void,
                size_of::<i32>() as u32,
            );
            let colorref =
                |rgb: [u8; 3]| (rgb[0] as u32) | ((rgb[1] as u32) << 8) | ((rgb[2] as u32) << 16);
            let bg_ref = colorref(bg);
            let text_ref = colorref(text);
            let _ = set_attr(
                hwnd,
                35,
                &bg_ref as *const _ as *const c_void,
                size_of::<u32>() as u32,
            );
            let _ = set_attr(
                hwnd,
                36,
                &text_ref as *const _ as *const c_void,
                size_of::<u32>() as u32,
            );
        }
        FreeLibrary(lib);
        true
    }
}

// ------------------------------------------------------------- autostart

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_NAME: &str = "UnikeyRs";

pub fn autostart_enabled() -> bool {
    unsafe {
        let mut key: HKEY = zeroed();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            0,
            KEY_READ,
            &mut key,
        ) != 0
        {
            return false;
        }
        let r = RegQueryValueExW(
            key,
            wide(RUN_NAME).as_ptr(),
            null(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        RegCloseKey(key);
        r == 0
    }
}

pub fn set_autostart(on: bool) {
    unsafe {
        let mut key: HKEY = zeroed();
        let name = wide(RUN_NAME);
        if on {
            let Some(exe) = canonical_exe_path() else {
                return;
            };
            let value = wide(&format!("\"{}\"", exe.display()));
            if RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(RUN_KEY).as_ptr(),
                0,
                null(),
                0,
                KEY_SET_VALUE,
                null(),
                &mut key,
                null_mut(),
            ) == 0
            {
                RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    value.as_ptr() as *const u8,
                    (value.len() * 2) as u32,
                );
                RegCloseKey(key);
            }
        } else if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut key,
        ) == 0
        {
            RegDeleteValueW(key, name.as_ptr());
            RegCloseKey(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{normalize_exe_name, strip_old_exe_suffix};
    use std::path::PathBuf;

    #[test]
    fn strip_old_suffix_cases() {
        assert_eq!(
            strip_old_exe_suffix(PathBuf::from(r"C:\Tools\unikey.exe.old")),
            PathBuf::from(r"C:\Tools\unikey.exe")
        );
        assert_eq!(
            strip_old_exe_suffix(PathBuf::from(r"C:\Tools\Unikey.EXE.OLD")),
            PathBuf::from(r"C:\Tools\Unikey.EXE")
        );
        assert_eq!(
            strip_old_exe_suffix(PathBuf::from(r"C:\Tools\unikey.exe")),
            PathBuf::from(r"C:\Tools\unikey.exe")
        );
    }

    #[test]
    fn normalize_exe_cases() {
        assert_eq!(normalize_exe_name("notepad"), Some("notepad.exe".into()));
        assert_eq!(normalize_exe_name("  Code.EXE "), Some("code.exe".into()));
        assert_eq!(
            normalize_exe_name(r#""C:\Program Files\App\Game.exe""#),
            Some("game.exe".into())
        );
        assert_eq!(normalize_exe_name(""), None);
        assert_eq!(normalize_exe_name("   "), None);
        assert_eq!(normalize_exe_name("unikey.exe"), None);
        assert_eq!(normalize_exe_name("Unikey"), None);
    }
}

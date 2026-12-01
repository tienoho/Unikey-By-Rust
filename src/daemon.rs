//! Tiến trình nền: hook bàn phím/chuột, icon khay, thông báo chuyển chế độ.
//!
//! Chỉ làm việc nhẹ trên luồng này để hook luôn phản hồi tức thì; cửa sổ cài đặt
//! là tiến trình riêng (`unikey --settings`) trao đổi qua file cấu hình.

use crate::iconart;
use crate::updater::{self, CheckOutcome};
use crate::winutil::*;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use unikey_rs::{Engine, Hotkey, KeyResult, Method, Settings};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
const WM_TOGGLE: u32 = WM_APP + 2;
const ID_TOGGLE: usize = 1;
const ID_TELEX: usize = 2;
const ID_VNI: usize = 3;
const ID_EXIT: usize = 4;
const ID_SETTINGS: usize = 6;
const TIMER_REHOOK: usize = 1;
const TIMER_UPDATE_INIT: usize = 2;
const TIMER_UPDATE_PERIODIC: usize = 3;
const TIMER_APPLY_STAGED: usize = 4;

static CHECKING_UPDATE: AtomicBool = AtomicBool::new(false);

/// Đánh dấu các phím do chính chương trình gửi để hook bỏ qua (tránh vòng lặp).
const MARK: usize = 0x554E_4B52;

struct State {
    settings: Settings,
    engine: Engine,
    combo: bool,            // Ctrl+Shift đang giữ mà chưa có phím nào khác
    swallowed: [bool; 256], // phím đã bị nuốt keydown -> nuốt cả keyup
    hwnd: usize,
    icon_v: usize,
    icon_e: usize,
    taskbar_created: u32,
    fg: usize, // cửa sổ đang focus (đã tính toán)
    fg_excluded: bool,
    hook_kb: usize,
    hook_ms: usize,
    mutex: usize,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        settings: Settings::default(),
        engine: Engine::new(Method::Telex),
        combo: false,
        swallowed: [false; 256],
        hwnd: 0,
        icon_v: 0,
        icon_e: 0,
        taskbar_created: 0,
        fg: 0,
        fg_excluded: false,
        hook_kb: 0,
        hook_ms: 0,
        mutex: 0,
    });
}

// ----------------------------------------------------------------- icons

unsafe fn make_icon(vietnamese: bool) -> usize {
    let n = (GetSystemMetrics(SM_CXSMICON).max(16)) as usize;
    let rgba = iconart::render(n, vietnamese);
    // BGRA nhân trước alpha
    let mut bgra = vec![0u8; n * n * 4];
    for i in 0..n * n {
        let a = rgba[i * 4 + 3] as u32;
        for c in 0..3 {
            bgra[i * 4 + c] = ((rgba[i * 4 + 2 - c] as u32 * a + 127) / 255) as u8;
        }
        bgra[i * 4 + 3] = a as u8;
    }
    let mask = vec![0u8; n * n / 8 + n];
    let color = CreateBitmap(n as i32, n as i32, 1, 32, bgra.as_ptr() as *const c_void);
    let mask = CreateBitmap(n as i32, n as i32, 1, 1, mask.as_ptr() as *const c_void);
    let info = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask,
        hbmColor: color,
    };
    let icon = CreateIconIndirect(&info);
    DeleteObject(color as _);
    DeleteObject(mask as _);
    icon as usize
}

// ------------------------------------------------------------------ tray

unsafe fn tray_data(hwnd: usize) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = zeroed();
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd as HWND;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    let (enabled, method, iv, ie) = STATE.with(|s| {
        let s = s.borrow();
        (s.settings.enabled, s.settings.method, s.icon_v, s.icon_e)
    });
    nid.hIcon = (if enabled { iv } else { ie }) as HICON;
    let mode = if method == Method::Vni {
        "VNI"
    } else {
        "Telex"
    };
    let tip = if enabled {
        format!("Unikey-rs · Tiếng Việt ({mode})")
    } else {
        "Unikey-rs · English".to_string()
    };
    for (i, u) in tip.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = u;
    }
    nid
}

unsafe fn tray_add(hwnd: usize) {
    let nid = tray_data(hwnd);
    Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn tray_update(hwnd: usize) {
    let nid = tray_data(hwnd);
    Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn tray_remove(hwnd: usize) {
    let mut nid: NOTIFYICONDATAW = zeroed();
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd as HWND;
    nid.uID = 1;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

/// Áp dụng cấu hình đã lưu trên đĩa vào bộ gõ.
unsafe fn reload(hwnd: usize) {
    let new = Settings::load();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.engine.set_method(new.method);
        s.engine.set_options(new.engine_options());
        s.settings = new;
        s.fg = 0;
        s.combo = false;
    });
    tray_update(hwnd);
}

/// Sửa cấu hình theo kiểu đọc-sửa-ghi để không ghi đè thay đổi mới từ cửa sổ cài đặt.
unsafe fn update_settings(hwnd: usize, f: impl FnOnce(&mut Settings)) {
    let mut cfg = Settings::load();
    f(&mut cfg);
    let _ = cfg.save();
    reload(hwnd);
}

unsafe fn toggle(hwnd: usize) {
    update_settings(hwnd, |c| c.enabled = !c.enabled);
    let (enabled, method, toast) = STATE.with(|s| {
        let s = s.borrow();
        (s.settings.enabled, s.settings.method, s.settings.show_toast)
    });
    if toast {
        show_toast(enabled, method);
    }
}

unsafe fn open_settings() {
    let existing = FindWindowW(null(), wide(SETTINGS_TITLE).as_ptr());
    if existing as usize != 0 {
        if IsIconic(existing) != 0 {
            ShowWindow(existing, SW_RESTORE);
        }
        SetForegroundWindow(existing);
        return;
    }
    if let Some(exe) = canonical_exe_path() {
        let _ = std::process::Command::new(exe).arg("--settings").spawn();
    }
}

unsafe fn show_menu(hwnd: HWND) {
    let (enabled, method) = STATE.with(|s| {
        let s = s.borrow();
        (s.settings.enabled, s.settings.method)
    });
    let chk = |b: bool| if b { MF_CHECKED } else { MF_UNCHECKED };
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, ID_SETTINGS, wide("Cài đặt…").as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(
        menu,
        MF_STRING | chk(enabled),
        ID_TOGGLE,
        wide("Gõ tiếng Việt").as_ptr(),
    );
    AppendMenuW(
        menu,
        MF_STRING | chk(method == Method::Telex),
        ID_TELEX,
        wide("Telex").as_ptr(),
    );
    AppendMenuW(
        menu,
        MF_STRING | chk(method == Method::Vni),
        ID_VNI,
        wide("VNI").as_ptr(),
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, ID_EXIT, wide("Thoát").as_ptr());
    SetMenuDefaultItem(menu, ID_SETTINGS as u32, 0);
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
}

/// Menu theo giao diện tối của hệ thống (uxtheme ordinal 135/136, Windows 10 1903+).
unsafe fn enable_dark_menus() {
    let lib = LoadLibraryW(wide("uxtheme.dll").as_ptr());
    if lib as usize == 0 {
        return;
    }
    if let Some(f) = GetProcAddress(lib, 135 as *const u8) {
        let set_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
        set_mode(1); // AllowDark: theo cài đặt hệ thống
    }
    if let Some(f) = GetProcAddress(lib, 136 as *const u8) {
        let flush: unsafe extern "system" fn() = std::mem::transmute(f);
        flush();
    }
}

// ----------------------------------------------------------------- toast

const TOAST_CLASS: &str = "UnikeyRsToast";

fn pill_sdf(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let dx = (px - cx).abs() - (hx - r);
    let dy = (py - cy).abs() - (hy - r);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

unsafe fn show_toast(vietnamese: bool, method: Method) {
    let old = FindWindowW(wide(TOAST_CLASS).as_ptr(), null());
    if old as usize != 0 {
        DestroyWindow(old);
    }
    let dpi = (GetDpiForSystem() as f32 / 96.0).max(1.0);
    let pill_w = (232.0 * dpi).round() as i32;
    let pill_h = (48.0 * dpi).round() as i32;
    let pad = (12.0 * dpi).round() as i32;
    let w = pill_w + pad * 2;
    let h = pill_h + pad * 2;

    let mut work: RECT = zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as *mut c_void, 0);
    let x = (work.left + work.right - w) / 2;
    let y = work.bottom - h - (76.0 * dpi) as i32;
    let hinst = GetModuleHandleW(null());
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
        wide(TOAST_CLASS).as_ptr(),
        null(),
        WS_POPUP,
        x,
        y,
        w,
        h,
        0 as _,
        0 as _,
        hinst,
        null(),
    );
    if hwnd as usize == 0 {
        return;
    }

    let mem_dc = CreateCompatibleDC(0 as _);
    if mem_dc as usize == 0 {
        DestroyWindow(hwnd);
        return;
    }
    let mut bmi: BITMAPINFO = zeroed();
    bmi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h, // top-down DIB
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..zeroed()
    };
    let mut bits_ptr: *mut c_void = null_mut();
    let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, 0 as _, 0);
    if dib as usize == 0 || bits_ptr.is_null() {
        if dib as usize != 0 {
            DeleteObject(dib as _);
        }
        DeleteDC(mem_dc);
        DestroyWindow(hwnd);
        return;
    }
    let old_bmp = SelectObject(mem_dc, dib as _);
    let total_px = (w * h) as usize;
    let pixels = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, total_px * 4);
    pixels.fill(0);

    // Vẽ chữ trắng trên nền đen để lấy bản đồ độ phủ (tránh GDI xoá kênh alpha).
    let font = CreateFontW(
        -((16.5 * dpi).round() as i32),
        0,
        0,
        0,
        600,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        ANTIALIASED_QUALITY as u32,
        0,
        wide("Segoe UI").as_ptr(),
    );
    let old_font = SelectObject(mem_dc, font as _);
    SetBkMode(mem_dc, TRANSPARENT as i32);
    SetTextColor(mem_dc, 0x00FF_FFFF);
    let label = if vietnamese {
        match method {
            Method::Telex => "Tiếng Việt · Telex",
            Method::Vni => "Tiếng Việt · VNI",
        }
    } else {
        "English · Tắt gõ Việt"
    };
    let mut text_rc = RECT {
        left: pad + (46.0 * dpi).round() as i32,
        top: pad,
        right: w - pad - (14.0 * dpi).round() as i32,
        bottom: pad + pill_h,
    };
    let mut wide_label = wide(label);
    DrawTextW(
        mem_dc,
        wide_label.as_mut_ptr(),
        -1,
        &mut text_rc,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    GdiFlush();

    let mut text_cov = vec![0u8; total_px];
    for (cov, px) in text_cov.iter_mut().zip(pixels.chunks_exact(4)) {
        let sum = px[0] as u16 + px[1] as u16 + px[2] as u16;
        *cov = (sum / 3) as u8;
    }

    let icon_px = (26.0 * dpi).round().max(16.0) as usize;
    let icon_rgba = iconart::render(icon_px, vietnamese);
    let icon_x0 = pad + (11.0 * dpi).round() as i32;
    let icon_y0 = pad + (pill_h - icon_px as i32) / 2;

    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let hx = pill_w as f32 * 0.5;
    let hy = pill_h as f32 * 0.5;
    let r = hy;
    let rim_w = 1.25 * dpi;
    let shadow_dy = 2.5 * dpi;
    let shadow_blur = 9.0 * dpi;
    let rim_col: [f32; 3] = if vietnamese {
        [228.0, 74.0, 62.0]
    } else {
        [86.0, 94.0, 114.0]
    };
    let rim_strength = if vietnamese { 0.52 } else { 0.42 };

    for py_i in 0..h {
        for px_i in 0..w {
            let idx = (py_i * w + px_i) as usize;
            let px = px_i as f32 + 0.5;
            let py = py_i as f32 + 0.5;

            let dist = pill_sdf(px, py, cx, cy, hx, hy, r);
            let pill_cov = (0.5 - dist).clamp(0.0, 1.0);

            let sdist = pill_sdf(px, py, cx, cy + shadow_dy, hx, hy, r);
            let shadow_a = if sdist > -1.0 && sdist < shadow_blur {
                let t = (1.0 - sdist.max(0.0) / shadow_blur).clamp(0.0, 1.0);
                t * t * 0.28
            } else {
                0.0
            };

            let pill_a = pill_cov * 0.95;
            let out_a = pill_a + shadow_a * (1.0 - pill_a);
            let o = idx * 4;
            if out_a <= 0.001 {
                pixels[o..o + 4].fill(0);
                continue;
            }

            // Nền viên thuốc than chì tối + viền mảnh
            let mut pr = 24.0f32;
            let mut pg = 26.0f32;
            let mut pb = 33.0f32;
            if dist > -rim_w {
                let rt = (1.0 - ((-dist).max(0.0) / rim_w)).clamp(0.0, 1.0) * rim_strength;
                pr = pr * (1.0 - rt) + rim_col[0] * rt;
                pg = pg * (1.0 - rt) + rim_col[1] * rt;
                pb = pb * (1.0 - rt) + rim_col[2] * rt;
            }

            // Pha icon squircle
            let ix = px_i - icon_x0;
            let iy = py_i - icon_y0;
            if ix >= 0 && iy >= 0 && (ix as usize) < icon_px && (iy as usize) < icon_px {
                let io = (iy as usize * icon_px + ix as usize) * 4;
                let ia = icon_rgba[io + 3] as f32 / 255.0;
                if ia > 0.0 {
                    pr = pr * (1.0 - ia) + icon_rgba[io] as f32 * ia;
                    pg = pg * (1.0 - ia) + icon_rgba[io + 1] as f32 * ia;
                    pb = pb * (1.0 - ia) + icon_rgba[io + 2] as f32 * ia;
                }
            }

            // Pha chữ
            let ta = text_cov[idx] as f32 / 255.0;
            if ta > 0.0 {
                pr = pr * (1.0 - ta) + 245.0 * ta;
                pg = pg * (1.0 - ta) + 247.0 * ta;
                pb = pb * (1.0 - ta) + 250.0 * ta;
            }

            // Kết hợp lên bóng đổ đen rồi nhân trước alpha (premultiplied BGRA)
            let weight = pill_a / out_a;
            let rr = (pr * weight * out_a).round().clamp(0.0, 255.0) as u8;
            let gg = (pg * weight * out_a).round().clamp(0.0, 255.0) as u8;
            let bb = (pb * weight * out_a).round().clamp(0.0, 255.0) as u8;
            let aa = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            pixels[o] = bb;
            pixels[o + 1] = gg;
            pixels[o + 2] = rr;
            pixels[o + 3] = aa;
        }
    }

    let pt_dst = POINT { x, y };
    let pt_src = POINT { x: 0, y: 0 };
    let size = SIZE { cx: w, cy: h };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    UpdateLayeredWindow(
        hwnd, 0 as _, &pt_dst, &size, mem_dc, &pt_src, 0, &blend, ULW_ALPHA,
    );

    SelectObject(mem_dc, old_font);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(font as _);
    DeleteObject(dib as _);
    DeleteDC(mem_dc);

    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    SetTimer(hwnd, 1, 900, None);
}

unsafe extern "system" fn toast_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            KillTimer(hwnd, 1);
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ---------------------------------------------------------------- window

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY => {
            match (lparam as u32) & 0xFFFF {
                WM_LBUTTONUP => toggle(hwnd as usize),
                WM_LBUTTONDBLCLK => open_settings(),
                WM_RBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_TOGGLE => {
            toggle(hwnd as usize);
            0
        }
        WM_RELOAD => {
            reload(hwnd as usize);
            0
        }
        WM_OPEN_SETTINGS => {
            open_settings();
            0
        }
        WM_QUIT_DAEMON => {
            DestroyWindow(hwnd);
            0
        }
        WM_UPDATE_STAGED => {
            apply_staged_update(hwnd);
            0
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                ID_TOGGLE => toggle(hwnd as usize),
                ID_TELEX => update_settings(hwnd as usize, |c| {
                    c.method = Method::Telex;
                    c.enabled = true;
                }),
                ID_VNI => update_settings(hwnd as usize, |c| {
                    c.method = Method::Vni;
                    c.enabled = true;
                }),
                ID_SETTINGS => open_settings(),
                ID_EXIT => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_TIMER if wparam == TIMER_REHOOK => {
            reinstall_keyboard_hook();
            0
        }
        WM_TIMER if wparam == TIMER_UPDATE_INIT => {
            KillTimer(hwnd, TIMER_UPDATE_INIT);
            updater::cleanup_old_files();
            spawn_update_check(hwnd as usize);
            0
        }
        WM_TIMER if wparam == TIMER_UPDATE_PERIODIC => {
            spawn_update_check(hwnd as usize);
            0
        }
        WM_TIMER if wparam == TIMER_APPLY_STAGED => {
            apply_staged_update(hwnd);
            0
        }
        // Hook có thể bị hệ thống gỡ sau khi ngủ/khoá máy: cài lại khi thức dậy
        WM_POWERBROADCAST => {
            if wparam as u32 == PBT_APMRESUMEAUTOMATIC || wparam as u32 == PBT_APMRESUMESUSPEND {
                reinstall_keyboard_hook();
            }
            1
        }
        WM_DESTROY => {
            tray_remove(hwnd as usize);
            PostQuitMessage(0);
            0
        }
        _ => {
            // Explorer khởi động lại: thêm lại icon khay
            let tb = STATE.with(|s| s.try_borrow().map(|s| s.taskbar_created).unwrap_or(0));
            if tb != 0 && msg == tb {
                tray_add(hwnd as usize);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

// ----------------------------------------------------------------- hooks

fn kbd_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    let mut i: INPUT = unsafe { zeroed() };
    i.r#type = INPUT_KEYBOARD;
    i.Anonymous.ki = KEYBDINPUT {
        wVk: vk,
        wScan: scan,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: MARK,
    };
    i
}

unsafe fn send_replace(backspaces: usize, text: &str) {
    let mut inputs: Vec<INPUT> = Vec::with_capacity(backspaces * 2 + text.len() * 4);
    for _ in 0..backspaces {
        inputs.push(kbd_input(VK_BACK, 0, 0));
        inputs.push(kbd_input(VK_BACK, 0, KEYEVENTF_KEYUP));
    }
    for u in text.encode_utf16() {
        inputs.push(kbd_input(0, u, KEYEVENTF_UNICODE));
        inputs.push(kbd_input(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    SendInput(
        inputs.len() as u32,
        inputs.as_ptr(),
        size_of::<INPUT>() as i32,
    );
}

fn key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16) & 0x8000 != 0 }
}

/// Bố cục bàn phím đang dùng trong cửa sổ có phải chữ Latin không?
/// (Nga, Hy Lạp, Ả Rập, IME Đông Á... thì không can thiệp.)
fn layout_is_latin(hwnd: usize) -> bool {
    unsafe {
        let tid = GetWindowThreadProcessId(hwnd as HWND, null_mut());
        let hkl = GetKeyboardLayout(tid);
        let ch = MapVirtualKeyExW(b'A' as u32, MAPVK_VK_TO_CHAR, hkl) & 0x7FFF_FFFF;
        ch == b'A' as u32
    }
}

/// Chuyển phím vật lý thành ký tự đã tính Shift/CapsLock.
fn vk_to_char(vk: u16, shift: bool) -> Option<char> {
    match vk {
        0x41..=0x5A => {
            let caps = unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0;
            let c = (vk as u8 - 0x41 + b'a') as char;
            Some(if shift ^ caps {
                c.to_ascii_uppercase()
            } else {
                c
            })
        }
        0x30..=0x39 if !shift => Some((vk as u8) as char),
        _ => None,
    }
}

/// Cập nhật thông tin cửa sổ đang focus; đổi cửa sổ thì kết thúc từ đang gõ.
fn refresh_foreground(s: &mut State) {
    let hwnd = unsafe { GetForegroundWindow() } as usize;
    if hwnd != s.fg {
        s.fg = hwnd;
        s.engine.reset();
        s.fg_excluded = s.settings.is_excluded(&exe_of_window(hwnd));
    }
}

enum Decision {
    Pass,
    SwallowUp,
    Replace(usize, String),
    Toggle,
    ToggleSwallow,
}

fn decide(msg: u32, vk: u16) -> Decision {
    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let is_ctrl = matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL);
    let is_shift = matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT);
    let is_alt = matches!(vk, VK_MENU | VK_LMENU | VK_RMENU);
    let is_win = matches!(vk, VK_LWIN | VK_RWIN);

    STATE.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else {
            return Decision::Pass;
        };
        let s = &mut *s;

        // keyup của phím đã bị nuốt keydown: nuốt luôn để ứng dụng không thấy keyup lẻ
        if up && vk < 256 && s.swallowed[vk as usize] {
            s.swallowed[vk as usize] = false;
            return Decision::SwallowUp;
        }

        if is_ctrl || is_shift {
            if s.settings.hotkey == Hotkey::CtrlShift {
                if down {
                    // dùng trạng thái thật của hệ thống (tránh kẹt khi lỡ mất sự kiện)
                    let both =
                        (is_ctrl || key_down(VK_CONTROL)) && (is_shift || key_down(VK_SHIFT));
                    if both {
                        s.combo = true;
                    }
                } else if up && s.combo {
                    s.combo = false;
                    return Decision::Toggle;
                }
            }
            return Decision::Pass;
        }
        if is_alt || is_win {
            if down {
                s.combo = false;
                s.engine.reset();
            }
            return Decision::Pass;
        }
        if !down {
            return Decision::Pass;
        }
        s.combo = false;

        let ctrl = key_down(VK_CONTROL);
        let shift = key_down(VK_SHIFT);
        let alt = key_down(VK_MENU);
        let win = key_down(VK_LWIN) || key_down(VK_RWIN);

        let hotkey = match s.settings.hotkey {
            Hotkey::AltZ => vk == 0x5A && alt && !ctrl && !shift,
            Hotkey::CtrlSpace => vk == VK_SPACE && ctrl && !alt && !shift,
            _ => false,
        };
        if hotkey {
            if vk < 256 {
                s.swallowed[vk as usize] = true;
            }
            return Decision::ToggleSwallow;
        }

        if !s.settings.enabled {
            return Decision::Pass;
        }
        refresh_foreground(s);
        if s.fg_excluded || ctrl || alt || win {
            s.engine.reset();
            return Decision::Pass;
        }
        if vk == VK_BACK {
            s.engine.backspace();
            return Decision::Pass;
        }
        // gõ tắt: mở rộng khi nhấn Space sau từ vừa gõ
        if vk == VK_SPACE && !shift {
            let word = s.engine.shown().to_string();
            if let Some(text) = s.settings.expand(&word) {
                // đếm ký tự xoá và mã hoá chuỗi mới theo bảng mã đang dùng
                let units = s.engine.screen_len();
                let out = s.engine.encode_str(&format!("{text} "));
                s.engine.reset();
                if vk < 256 {
                    s.swallowed[vk as usize] = true;
                }
                return Decision::Replace(units, out);
            }
        }
        if !layout_is_latin(s.fg) {
            s.engine.reset();
            return Decision::Pass;
        }
        let Some(ch) = vk_to_char(vk, shift) else {
            s.engine.reset();
            return Decision::Pass;
        };
        match s.engine.process(ch) {
            KeyResult::Pass => Decision::Pass,
            KeyResult::Replace { backspaces, text } => {
                if vk < 256 {
                    s.swallowed[vk as usize] = true;
                }
                Decision::Replace(backspaces, text)
            }
        }
    })
}

unsafe extern "system" fn kb_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
        if kb.dwExtraInfo != MARK {
            // một lỗi bất ngờ không được phép làm sập bộ gõ: bỏ qua phím đó
            let d = catch_unwind(AssertUnwindSafe(|| decide(wparam as u32, kb.vkCode as u16)))
                .unwrap_or(Decision::Pass);
            match d {
                Decision::Pass => {}
                Decision::SwallowUp => return 1,
                Decision::Replace(bs, text) => {
                    send_replace(bs, &text);
                    return 1;
                }
                Decision::Toggle | Decision::ToggleSwallow => {
                    let hwnd = STATE.with(|s| s.try_borrow().map(|s| s.hwnd).unwrap_or(0));
                    if hwnd != 0 {
                        PostMessageW(hwnd as HWND, WM_TOGGLE, 0, 0);
                    }
                    if matches!(d, Decision::ToggleSwallow) {
                        // nhả Alt đơn lẻ sẽ kích hoạt menu hệ thống của cửa sổ; chèn một phím
                        // không gán (VK 0xE8) để huỷ chế độ đó
                        if key_down(VK_MENU) {
                            let mask = [kbd_input(0xE8, 0, 0), kbd_input(0xE8, 0, KEYEVENTF_KEYUP)];
                            SendInput(2, mask.as_ptr(), size_of::<INPUT>() as i32);
                        }
                        return 1;
                    }
                }
            }
        }
    }
    CallNextHookEx(0 as _, code, wparam, lparam)
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0
        && matches!(
            wparam as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
    {
        STATE.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.engine.reset();
                s.combo = false; // Ctrl+Shift+click không phải phím tắt đổi chế độ
            }
        });
    }
    CallNextHookEx(0 as _, code, wparam, lparam)
}

unsafe fn reinstall_keyboard_hook() {
    let hinst = GetModuleHandleW(null());
    let new = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_proc), hinst, 0);
    if new as usize == 0 {
        return;
    }
    let old = STATE.with(|s| std::mem::replace(&mut s.borrow_mut().hook_kb, new as usize));
    if old != 0 {
        UnhookWindowsHookEx(old as HHOOK);
    }
}

// ------------------------------------------------------------------ update

fn spawn_update_check(hwnd: usize) {
    let (auto, repo) = STATE.with(|s| {
        let s = s.borrow();
        (
            s.settings.auto_update,
            s.settings.effective_repo().to_string(),
        )
    });
    if !auto || CHECKING_UPDATE.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        if let Ok(CheckOutcome::Available(manifest)) = updater::check_latest(&repo) {
            if updater::download_and_stage(&manifest).is_ok() {
                unsafe {
                    PostMessageW(hwnd as HWND, WM_UPDATE_STAGED, 0, 0);
                }
            }
        }
        CHECKING_UPDATE.store(false, Ordering::Release);
    });
}

unsafe fn apply_staged_update(hwnd: HWND) {
    let mid_word = STATE.with(|s| !s.borrow().engine.shown().is_empty());
    if mid_word {
        SetTimer(hwnd, TIMER_APPLY_STAGED, 1500, None);
        return;
    }
    KillTimer(hwnd, TIMER_APPLY_STAGED);
    let (kb, ms, mutex) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        (
            std::mem::take(&mut s.hook_kb),
            std::mem::take(&mut s.hook_ms),
            std::mem::take(&mut s.mutex),
        )
    });
    if kb != 0 {
        UnhookWindowsHookEx(kb as HHOOK);
    }
    if ms != 0 {
        UnhookWindowsHookEx(ms as HHOOK);
    }
    tray_remove(hwnd as usize);
    if mutex != 0 {
        CloseHandle(mutex as _);
    }
    if let Some(exe) = canonical_exe_path() {
        let _ = std::process::Command::new(exe).arg("--restart").spawn();
    }
    DestroyWindow(hwnd);
}

// ------------------------------------------------------------------ main

pub fn run(first_instance_args: bool, restart: bool) {
    unsafe {
        let Some(mutex) = acquire_mutex_with_retry("Local\\UnikeyRsSingleton", restart) else {
            if !restart {
                // đã có bản đang chạy: mở cửa sổ cài đặt của nó
                post_to_daemon(WM_OPEN_SETTINGS);
            }
            return;
        };
        updater::cleanup_old_files();
        enable_dark_menus();
        let hinst = GetModuleHandleW(null());

        let class = wide(DAEMON_CLASS);
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);

        let toast_class = wide(TOAST_CLASS);
        let mut tc: WNDCLASSW = zeroed();
        tc.lpfnWndProc = Some(toast_proc);
        tc.hInstance = hinst;
        tc.lpszClassName = toast_class.as_ptr();
        RegisterClassW(&tc);

        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("Unikey-rs").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            0 as _,
            0 as _,
            hinst,
            null(),
        );
        if hwnd as usize == 0 {
            return;
        }
        let first_run = !Settings::exists();
        let cfg = Settings::load();
        let taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        let (icon_v, icon_e) = (make_icon(true), make_icon(false));
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.engine.set_method(cfg.method);
            s.engine.set_options(cfg.engine_options());
            s.settings = cfg;
            s.hwnd = hwnd as usize;
            s.icon_v = icon_v;
            s.icon_e = icon_e;
            s.taskbar_created = taskbar_created;
            s.mutex = mutex;
        });
        // giữ đường dẫn autostart đúng nếu file .exe được di chuyển
        if autostart_enabled() {
            set_autostart(true);
        }
        tray_add(hwnd as usize);

        let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_proc), hinst, 0);
        let ms = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hinst, 0);
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.hook_kb = kb as usize;
            s.hook_ms = ms as usize;
        });
        // làm mới hook định kỳ phòng khi hệ thống âm thầm gỡ nó
        SetTimer(hwnd, TIMER_REHOOK, 5 * 60 * 1000, None);
        SetTimer(hwnd, TIMER_UPDATE_INIT, 25 * 1000, None);
        SetTimer(hwnd, TIMER_UPDATE_PERIODIC, 6 * 60 * 60 * 1000, None);

        if first_run || first_instance_args {
            open_settings();
        }

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let (kb, ms, mutex) = STATE.with(|s| {
            let mut s = s.borrow_mut();
            (
                std::mem::take(&mut s.hook_kb),
                std::mem::take(&mut s.hook_ms),
                std::mem::take(&mut s.mutex),
            )
        });
        if kb != 0 {
            UnhookWindowsHookEx(kb as HHOOK);
        }
        if ms != 0 {
            UnhookWindowsHookEx(ms as HHOOK);
        }
        if mutex != 0 {
            CloseHandle(mutex as _);
        }
    }
}

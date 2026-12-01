#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("unikey-rs chỉ chạy trên Windows.");
}

#[cfg(windows)]
mod daemon;
#[cfg(windows)]
mod iconart;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod winutil;

/// `unikey`            : chạy nền (hook bàn phím + icon khay)
/// `unikey --settings` : mở cửa sổ cài đặt
#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--settings") {
        // `--tab macros|apps|about` mở thẳng một tab (dùng khi kiểm thử giao diện)
        let tab = args.iter().position(|a| a == "--tab").and_then(|i| args.get(i + 1)).cloned();
        ui::run(tab.as_deref());
    } else {
        daemon::run(false);
    }
}

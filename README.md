# unikey-rs

Bộ gõ tiếng Việt (Telex / VNI) cho Windows, viết bằng Rust. Một file `.exe` ~3,7 MB, chạy nền ở khay hệ thống,
có cửa sổ cài đặt hiện đại (tự theo giao diện sáng/tối của Windows).

## Chạy

```powershell
cargo build --release
.\target\release\unikey.exe
```

- Lần chạy đầu tự mở cửa sổ **Cài đặt**. Mở lại bằng: double-click icon khay, menu chuột phải → *Cài đặt…*,
  hoặc chạy `unikey.exe` lần nữa.
- Click trái icon khay (hoặc phím tắt) để chuyển Việt/Anh. Icon đỏ **V** là tiếng Việt, icon xám **E** là tiếng Anh.
- `unikey.exe --settings` mở thẳng cửa sổ cài đặt (`--tab macros|apps|about` mở thẳng một tab).

## Tính năng

- **Telex và VNI**, đặt dấu kiểu mới (hoà, thuỷ) hoặc kiểu cũ (hòa, thùy).
- **Bảng mã**: Unicode, **TCVN3 (ABC)** và **VNI Windows** (chọn trong Cài đặt → Chung → Bảng mã).
  Hai bảng mã cũ gửi ký tự Latin-1 nên cần phông tương ứng (`.VnTime`, `VNI-Times`...) mới hiển thị đúng.
- **Kiểm tra chính tả**: từ không thể là tiếng Việt (`first`, `window`, `github`, `Google`...) được khôi phục nguyên dạng.
- **Phím tắt chuyển chế độ** tuỳ chọn: Ctrl+Shift, Alt+Z, Ctrl+Space hoặc không dùng.
- **Gõ tắt**: gõ `tks` rồi Space thành `cảm ơn`.
- **Loại trừ ứng dụng**: tự tắt trong game, IDE... (chọn từ danh sách ứng dụng đang mở hoặc nhập tên `.exe`).
- Thông báo nhỏ khi chuyển chế độ, tự khởi động cùng Windows, menu khay theo giao diện tối.
- Không can thiệp khi bố cục bàn phím không phải chữ Latin (Nga, Hy Lạp, IME Đông Á...).

## Quy tắc gõ

| | Telex | VNI |
|---|---|---|
| Dấu sắc / huyền / hỏi / ngã / nặng | `s f r x j` | `1 2 3 4 5` |
| Xoá dấu thanh | `z` | `0` |
| â ê ô | `aa ee oo` | `6` |
| ă | `aw` | `8` |
| ơ ư | `ow uw` (`w` đứng riêng = ư) | `7` |
| đ | `dd` | `9` |

Gõ lại phím dấu để hoàn tác (`aaa` → `aa`, `ass` → `as`). `uow` / `uwo` tự thành `ươ` khi sau đó có chữ cái (dược, ước).

## Cấu trúc

| File | Vai trò |
|---|---|
| `src/engine.rs` | Engine gõ thuần (không phụ thuộc Windows), có test đơn vị và fuzz |
| `src/settings.rs` | Cấu hình JSON dùng chung, ghi nguyên tử, chịu BOM, sao lưu file hỏng |
| `src/daemon.rs` | Tiến trình nền: hook bàn phím/chuột, khay, thông báo, phím tắt |
| `src/ui.rs` | Cửa sổ cài đặt (egui), tiến trình riêng nên hook không bao giờ bị trễ khi vẽ UI |
| `src/updater.rs` | Kiểm tra & tự cập nhật qua WinHTTP + xác thực SHA-256 từ GitHub Releases |
| `src/winutil.rs` | Tiện ích Windows: tên exe, danh sách cửa sổ, autostart, IPC |
| `src/iconart.rs`, `build.rs` | Vẽ icon vector, nhúng icon/manifest (DPI per-monitor, UTF-8) vào exe |

Cấu hình ở `%APPDATA%\unikey-rs\config.json`. Cửa sổ cài đặt tự lưu và báo cho tiến trình nền nạp lại.

## Tự động cập nhật & CI/CD

- **Tự cập nhật trong ứng dụng**: Khi bật *Tự động cập nhật* (mặc định bật), bộ gõ kiểm tra `latest.json` trên GitHub Releases, đối chiếu mã băm SHA-256 và tự hoán đổi tệp + khởi động lại khi rảnh gõ từ. Bạn cũng có thể bấm *Kiểm tra cập nhật* ở thanh chân cửa sổ Cài đặt.
- **GitHub Actions CI/CD**:
  - `.github/workflows/ci.yml`: tự kiểm tra `cargo fmt`, `cargo clippy`, `cargo test` và build release trên mỗi PR/push.
  - `.github/workflows/release.yml`: khi push lên `main`, tự tăng phiên bản theo Conventional Commits (`feat:` → `minor`, `!:`/`BREAKING CHANGE:` → `major`, còn lại → `patch`) qua `scripts/bump-version.ps1`, tạo tag `vX.Y.Z` và phát hành `unikey.exe`, `.zip`, `SHA256SUMS.txt`, `latest.json` lên GitHub Releases.
  - Tăng phiên bản thủ công tại máy: `.\scripts\bump-version.ps1 -Bump patch|minor|major` (hỗ trợ `-DryRun`).

```powershell
cargo test
cargo clippy --all-targets
```

## Độ bền

- Hook chạy trong `catch_unwind`: lỗi bất ngờ chỉ bỏ qua phím đó, không sập bộ gõ.
- Hook bàn phím được cài lại mỗi 5 phút và sau khi máy thức dậy (Windows đôi khi âm thầm gỡ hook).
- Phím do chính chương trình gửi được đánh dấu để không bị xử lý lại; keyup của phím đã nuốt cũng bị nuốt.
- Phím tắt Alt+Z chèn phím đệm để Windows không bật menu hệ thống khi nhả Alt.

## Hạn chế đã biết

- Bảng mã: chưa có VIQR, VISCII, VPS, BK HCM... (chỉ Unicode, TCVN3, VNI Windows).
- TCVN3: chữ hoa có dấu thanh dùng mã của chữ thường (TCVN3 ABC không có mã riêng; hiển thị chữ hoa bằng phông `.VnTimeH`).
- VNI Windows: một chữ có dấu gồm 2 ký tự, nên Backspace giữa chừng một chữ có dấu sẽ bắt đầu từ mới.
- Bảng TCVN3/VNI Windows được đối chiếu với các chuỗi tham chiếu và một phần mã nguồn Unikey, chưa đối chiếu
  với bảng đầy đủ của một nguồn chính thức duy nhất; hãy kiểm tra bằng phông thật trước khi dùng cho văn bản quan trọng.
- Chỉ hỗ trợ bố cục phím US/Latin.
- Không nhận phím trong ứng dụng chạy quyền Administrator trừ khi chạy unikey bằng quyền Administrator.
- Từ tiếng Anh trùng âm tiết hợp lệ vẫn bị biến đổi (ví dụ `Rust` → `Rút`, `pass` → `pas`); gõ lại phím dấu để hoàn tác.
- Ô nhập có tự hoàn thành (thanh địa chỉ trình duyệt) có thể xoá nhầm ký tự gợi ý khi thay chữ.
- Không chạy cùng lúc với Unikey/EVKey/IME tiếng Việt khác (sẽ xử lý phím hai lần).
- Chưa kiểm thử thủ công trên Word, Chrome, terminal... (đã kiểm thử tự động trên ô nhập WinForms).

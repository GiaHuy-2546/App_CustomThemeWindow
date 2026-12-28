# Win11 Theme Studio

<p align="center">
  <strong>Tùy biến Nền Desktop (Ảnh / GIF / Video GPU) & Khung Icon + Ẩn Mũi tên Shortcut cho Windows 11 — 1 file EXE duy nhất, gọn nhẹ, tiết kiệm CPU</strong>
</p>

<p align="center">
  <a href="https://github.com/GiaHuy-2546/App_CustomThemeWindow/releases/latest">
    <img src="https://img.shields.io/badge/Tải_Xuống-Win11ThemeStudio.exe_(1_file_duy_nhất)-1C64C4?style=for-the-badge&logo=windows11&logoColor=white" alt="Download Win11ThemeStudio.exe">
  </a>
  <img src="https://img.shields.io/badge/Rust-Native_Windows_11-555555?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
</p>

![Giao diện Win11 Theme Studio phong cách sáng thoáng kiểu Windows 11 Fluent](docs/screenshots/desktop_theme_showcase.png)

---

## Tải về & Cài đặt (Chỉ 1 file `.exe` duy nhất)

Mọi thứ (giao diện, trình phát Video GPU Windows Media Foundation, khung Icon, bộ ẩn/đổi mũi tên Shortcut, cài đặt & gỡ cài đặt chuẩn Windows 11) đều nằm gọn trong **duy nhất 1 tệp `Win11ThemeStudio.exe`** (~7.5 MB):

1. Vào mục **[Releases (Bản phát hành mới nhất)](https://github.com/GiaHuy-2546/App_CustomThemeWindow/releases/latest)**.
2. Bấm tải tệp **`Win11ThemeStudio.exe`**.
3. Nhấp đúp mở **`Win11ThemeStudio.exe`**:
   - Bấm **"Cài đặt ngay (1 bước)"** ở thanh trên cùng để tự động cài vào Windows 11 (tạo biểu tượng ở Start Menu, Desktop và đăng ký gỡ cài đặt trong *Windows Settings → Apps*).
   - Hoặc bấm **"Để sau"** nếu chỉ muốn dùng thử ngay mà không cần cài.
4. **Khi muốn gỡ cài đặt:** Mở **Windows Settings → Apps → Installed Apps → Win11 Theme Studio → Uninstall** *(hoặc gỡ trong tab **Cài đặt & Hệ thống**)*. Ứng dụng sẽ tự động khôi phục ảnh nền gốc và mũi tên Shortcut mặc định của Windows 11.

> **Lưu ý khi mở lần đầu:** Nếu Windows Defender SmartScreen hiện cảnh báo ứng dụng mã nguồn mở chưa ký số, bấm **More info (Thông tin thêm)** → **Run anyway (Vẫn chạy)**.

---

## Tính năng nổi bật

### 1. Nền Desktop Tĩnh & Động (Tối ưu GPU & Tiết kiệm CPU/RAM)
- Hỗ trợ **Ảnh tĩnh** (`PNG`, `JPG`, `WEBP`, `BMP`), **Ảnh động `GIF`**, **Video động** (`MP4`, `MOV`, `WMV`, `AVI`) và **Màu đơn / Gradient**.
- **Tách riêng tiến trình chạy nền siêu nhẹ (`--daemon`):** sau khi bấm **Áp dụng lên Desktop**, bạn có thể **đóng cửa sổ Studio** để giải phóng toàn bộ RAM giao diện OpenGL — chế độ ảnh tĩnh + khung icon chỉ tốn **~0% CPU và < 1 MB RAM**; chế độ Video động tự tạm dừng về **0% CPU** ngay khi bạn phóng to cửa sổ làm việc hay chơi game.
- **Giải mã phần cứng GPU bằng Windows 11 Media Foundation tích hợp sẵn:** không cần cài thêm FFmpeg, hỗ trợ chọn mức tiết kiệm CPU/RAM (`720p 24 FPS` / `1080p 24 FPS` / `Gốc`), dùng bảng tra màu LUT 256 mức siêu nhẹ.
- Tương thích hoàn toàn **Windows 11 21H2–26H2 (build 26100–26300+)**.

---

### 2. Khung Icon Desktop (Màu / Ảnh / GIF) & Ẩn / Đổi Mũi tên Shortcut

![Khung Icon Desktop và các chế độ Mũi tên Shortcut](docs/screenshots/icon_frames_and_arrows.png)

- **Khung Icon trực tiếp phía sau icon Desktop:** tự tạo bằng màu đơn / Gradient / bo góc / viền / đổ bóng, hoặc chọn **Ảnh tĩnh / Ảnh động `GIF`** làm khung nền; tự động bám theo vị trí khi bạn kéo thả icon ngoài màn hình.
- **Xem trước trực tiếp tỷ lệ 1:1 (Live Preview):** thay đổi kích thước khung, bo góc, màu sắc hay ảnh GIF thấy ngay kết quả trước khi áp dụng.
- **Ẩn hoặc thay đổi mũi tên Shortcut nhỏ ở góc trái dưới mỗi app:**
  - Ẩn hoàn toàn, hoặc đổi sang chấm tròn nhỏ, mũi tên dịu màu, ngôi sao nhỏ hay file `.png`/`.ico` tự chọn.
  - Xuất chuẩn `.ico` 32-bit DIB + AND mask (không bị ô vuông đen trên Windows 11), tự động xin quyền UAC, xóa bộ nhớ đệm `iconcache*.db` và làm mới Windows Explorer để áp dụng ngay lập tức.

---

### 3. Giao diện đơn giản, thoáng, dịu mắt & Quản lý Theme linh hoạt
- Phong cách **Windows 11 Fluent tối giản**, mặc định tông **Sáng nhẹ** và có nút đổi nhanh sang **Tối dịu mắt** (không màu neon chói mắt).
- Tạo theme mới, lưu chỉnh sửa, nhân bản, xóa, xuất/nhập file `.json`, kèm sẵn 4 bộ theme dịu mắt (*Sương Sớm*, *Giấy Ấm*, *Đêm Dịu*, *Windows 11 Mặc định*) và biểu tượng **System Tray** gọn nhẹ.

---

## Dành cho lập trình viên (Tự biên dịch từ mã nguồn)

```powershell
git clone https://github.com/GiaHuy-2546/App_CustomThemeWindow.git
cd App_CustomThemeWindow
cargo test
cargo build --release
.\target\release\Win11ThemeStudio.exe
```

### Tham số dòng lệnh tích hợp sẵn

| Tham số | Chức năng |
|---|---|
| *(không tham số)* | Mở giao diện Studio + chạy System Tray |
| `--daemon` | Chạy nền không mở cửa sổ (khi khởi động cùng Windows) |
| `--apply "<Tên Theme>"` | Áp dụng nhanh một bộ theme đã lưu |
| `--install --desktop-shortcut --autostart` | Cài đặt chuẩn Windows 11 từ dòng lệnh |
| `--uninstall` | Gỡ cài đặt sạch sẽ & khôi phục Windows 11 mặc định |
| `--restore-defaults` | Khôi phục ảnh nền gốc & mũi tên Shortcut mặc định |

# 🎨 Win11 Theme Studio

<p align="center">
  <strong>Ứng dụng tùy biến giao diện Desktop Windows 11 viết bằng Rust — Nhẹ, Mượt, An Toàn & Đầy Đủ Tính Năng</strong>
</p>

<p align="center">
  <a href="https://github.com/GiaHuy-2546/App_CustomThemeWindow/releases/latest">
    <img src="https://img.shields.io/badge/Tải_Xuống-Windows_11_(x64)-0078D4?style=for-the-badge&logo=windows11&logoColor=white" alt="Download Windows 11">
  </a>
  <img src="https://img.shields.io/badge/Viết_bằng-Rust_Native-orange?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/Hệ_điều_hành-Windows_11_(21H2–25H2)-2ea44f?style=for-the-badge" alt="Windows 11">
</p>

![Tổng quan giao diện Win11 Theme Studio trên Desktop Windows 11](docs/screenshots/desktop_theme_showcase.png)

---

## 📥 Hướng dẫn tải & sử dụng nhanh (Dành cho người dùng thường)

Bạn **không cần cài Rust hay biết lập trình** để sử dụng ứng dụng:

1. Truy cập trang **[Releases (Tải bản mới nhất)](https://github.com/GiaHuy-2546/App_CustomThemeWindow/releases/latest)** ở cột bên phải kho lưu trữ.
2. Tải tệp **`Win11ThemeStudio-Windows-x64.zip`** (hoặc chạy trực tiếp **`win11-theme-studio.exe`**).
3. Giải nén tệp `.zip`, sau đó chọn 1 trong 2 cách:
   - **Cách 1 — Chạy ngay (Portable):** Nhấp đúp `win11-theme-studio.exe`.
   - **Cách 2 — Cài đặt chuẩn vào Windows 11:** Nhấp chuột phải vào `installer\install.ps1` → chọn **Run with PowerShell** *(hoặc mở ứng dụng → vào tab **⚙ Cài đặt & Windows** → bấm **Cài đặt vào Windows 11**)*.
4. Khi muốn gỡ bỏ hoàn toàn: Vào **Windows Settings → Apps → Installed Apps → Win11 Theme Studio → Uninstall** *(hoặc chạy `installer\uninstall.ps1`)*. Ứng dụng sẽ **tự động khôi phục nền Desktop, Taskbar và mũi tên Shortcut về mặc định Windows 11** trước khi gỡ sạch.

> **Lưu ý nhỏ khi mở lần đầu:** Vì ứng dụng mã nguồn mở chưa mua chứng chỉ ký số trả phí, Windows SmartScreen có thể hiện cảnh báo màu xanh → bấm **More info (Thông tin thêm)** → **Run anyway (Vẫn chạy)**.

---

## ✨ Tính năng nổi bật

### 1. 🖼 Tùy chỉnh Nền Desktop (Ảnh / GIF / Video / Gradient)
- Hỗ trợ **Màu đơn / Dải màu Gradient**, **Ảnh tĩnh** (`PNG`, `JPG`, `WEBP`, `BMP`), **Ảnh động `GIF`**, và **Video động** (`MP4`, `WEBM`, `MKV`, `MOV`, `AVI`).
- Hiển thị trực tiếp trên lớp nền Desktop phía sau các icon (tương thích cả **Windows 11 24H2 / 25H2+** và **21H2–23H2**).
- Tùy chỉnh chi tiết: **Độ sáng (Brightness)**, **Độ tương phản (Contrast)**, **Độ bão hòa (Saturation)**, **Xoay tông màu (Hue)**, **Phủ màu (Tint)**, **Độ mờ đục (Opacity)**, chế độ vừa khung (`Fill / Fit / Stretch / Center / Tile`), tỷ lệ phóng (Scale), vị trí X/Y, FPS và tốc độ phát.
- **Tự động tạm dừng Video** khi chơi game hoặc mở video toàn màn hình để tiết kiệm CPU/Pin.

---

### 2. ▬ Tùy chỉnh Thanh Taskbar & 📊 Hiển thị Hiệu năng (CPU, RAM, Disk, Mạng...)

![Các chế độ hiển thị hiệu năng trên thanh Taskbar](docs/screenshots/taskbar_performance_modes.png)

- **Giao diện Taskbar linh hoạt:** Mặc định Windows 11, Trong suốt hoàn toàn, Kính mờ (Blur), Kính Acrylic, Màu đơn, Dải màu Gradient, Ảnh nền, Ảnh động GIF và Video nền động.
- **Thiết kế Floating Dock:** Tùy chỉnh chiều cao nền, bo tròn góc, thu lề hai bên (Margin X), nâng cách đáy (Margin Bottom), viền sáng, căn giữa / căn trái, tự động ẩn và đầy đủ thông số màu sắc / độ sáng.
- **📊 Hiển thị Hiệu năng hệ thống trực tiếp trên Taskbar:**
  - Tự do **bật / tắt từng chỉ số** muốn hiện: **CPU (%)**, **RAM / Memory (%)**, **Dung lượng RAM (GB)**, **Ổ đĩa C (%)**, **Tốc độ Mạng (↓ / ↑)**, **Pin Laptop (%)**.
  - **5 kiểu hiển thị đa dạng:**
    1. *Chỉ số & Phần trăm gọn nhẹ* (`CPU 32% | RAM 58% | NET ↓2.4M`)
    2. *Số % + Thanh tiến trình động* (đổi màu cảnh báo khi tải > 75–85%)
    3. *Số % + Sóng năng lượng động phản ứng theo % tải*
    4. *Số % + Linh vật chạy động theo CPU (RunCat-style)* — CPU càng cao chạy càng nhanh!
    5. *Số % + Ảnh động GIF tùy chọn* — hỗ trợ tự tăng tốc GIF theo % tải CPU/RAM!
  - Tùy chỉnh vị trí (cạnh khay hệ thống / bên trái / giữa lệch trái), cỡ chữ, bo góc, màu chữ, màu nhấn, màu cảnh báo và chu kỳ cập nhật.

---

### 3. ❖ Khung Icon Desktop (Màu / Ảnh / GIF) & Ẩn / Sửa Mũi tên Shortcut

![Khung Icon Desktop và các chế độ Mũi tên Shortcut](docs/screenshots/icon_frames_and_arrows.png)

- **Khung Icon trực tiếp ngoài Desktop:** Tự tạo bằng màu đơn / Gradient / bo góc / viền sáng / đổ bóng, hoặc chọn **Ảnh tĩnh** / **Ảnh động `GIF`** làm khung nền cho từng icon ngoài Desktop.
- **Xem trước trực tiếp tỷ lệ 1:1 (Live Preview):** Kéo thanh trượt kích thước khung, bo góc, độ sáng, màu sắc hay chọn GIF là thấy ngay kết quả trực tiếp trên 3 icon mẫu trước khi áp dụng.
- **Ẩn hoặc thay đổi Icon mũi tên Shortcut góc trái dưới mỗi app:**
  - **Ẩn hoàn toàn** mũi tên nhỏ ở góc trái dưới mọi shortcut.
  - Hoặc thay bằng **Chấm tròn tối giản**, **Mũi tên hiện đại tùy chỉnh màu**, **Ngôi sao / Kim cương**, hoặc **ảnh `.png` / `.ico` tự chọn**.
  - Tự động xin quyền Quản trị viên (UAC) khi cập nhật `Shell Icons\29` và có nút làm mới Explorer ngay trong ứng dụng.

---

### 4. 🎨 Quản lý Theme linh hoạt & System Tray
- Tạo theme mới, lưu chỉnh sửa, tạo bản sao (Duplicate), đổi tên, xóa, **Nhập / Xuất file Theme (`.json`)** để chia sẻ dễ dàng.
- Kèm sẵn 4 bộ giao diện mẫu: *Midnight Neon*, *Sakura Glass*, *Emerald Cyber* và *Windows 11 Mặc định*.
- **Khay hệ thống (System Tray):** Thu gọn chạy nền nhẹ nhàng, chuột phải để mở Studio, tạm dừng/tiếp tục hiệu ứng, khôi phục giao diện mặc định hoặc thoát.

---

## ⚙️ Ghi chú về nền Video (FFmpeg)

- **Ảnh tĩnh, Gradient, Acrylic/Blur, Thanh Hiệu năng, Khung Icon & Ảnh động GIF** hoạt động **100% độc lập**, không cần cài thêm phần mềm nào.
- Nếu muốn dùng **Video MP4 / WEBM / MKV** làm nền Desktop hoặc nền Taskbar, máy cần có `ffmpeg.exe` (ứng dụng tự động nhận diện trong `PATH` hoặc `C:\FFmpeg`, hoặc bạn có thể chọn đường dẫn trong tab **⚙ Cài đặt & Windows**). Có thể cài nhanh FFmpeg bằng lệnh:
  ```powershell
  winget install Gyan.FFmpeg
  ```

---

## 🛠️ Dành cho lập trình viên (Tự biên dịch từ mã nguồn)

### Yêu cầu
- Windows 11 (x64)
- [Rust Toolchain](https://rustup.rs/) (`stable`)

### Lệnh biên dịch & kiểm thử

```powershell
# Clone dự án
git clone https://github.com/GiaHuy-2546/App_CustomThemeWindow.git
cd App_CustomThemeWindow

# Chạy unit test
cargo test

# Biên dịch bản Release tối ưu
cargo build --release

# Chạy ứng dụng
.\target\release\win11-theme-studio.exe
```

### Các tham số dòng lệnh hỗ trợ (CLI)

| Lệnh | Công dụng |
|---|---|
| `win11-theme-studio.exe` | Mở giao diện Studio + chạy System Tray |
| `--daemon` | Chạy nền không mở cửa sổ (dùng cho tự khởi động cùng Windows) |
| `--apply "<Tên/ID Theme>"` | Áp dụng nhanh một bộ theme đã lưu |
| `--install --desktop-shortcut --autostart` | Cài đặt chuẩn Windows 11 (Start Menu, Desktop, Apps & Features) |
| `--uninstall` | Gỡ cài đặt hoàn toàn & khôi phục Windows 11 mặc định |
| `--restore-defaults` | Khôi phục nền, Taskbar và mũi tên Shortcut về mặc định |

---

## 📁 Cấu trúc mã nguồn

```text
├── .github/workflows/release.yml   # Tự động build & phát hành bản tải xuống Windows (.exe / .zip)
├── docs/screenshots/               # Ảnh minh họa giao diện và tính năng
├── installer/                      # Script cài đặt/gỡ cài đặt PowerShell & Inno Setup
└── src/
    ├── main.rs                     # Điểm khởi chạy, xử lý CLI & System Tray
    ├── theme/                      # Mô hình dữ liệu Theme & ThemeManager
    ├── image_proc/                 # Xử lý ảnh, GIF, Video FFmpeg, HUD Hiệu năng & tạo ICO
    ├── win32/                      # Engine Desktop (Progman/WorkerW), Taskbar, Hiệu năng, Shortcut Arrow & Installer
    └── ui/                         # Giao diện Studio (eframe/egui) & Live Preview trực tiếp
```

# Win11 Theme Studio

<p align="center">
  <strong>Tùy biến Nền Desktop (Ảnh / GIF / Video GPU Direct3D 11) & Khung Icon + Ẩn Mũi tên Shortcut cho Windows 11 — Cài đặt chuẩn Windows, siêu nhẹ (~0.14% CPU, ~13 MB RAM)</strong>
</p>

<p align="center">
  <a href="https://github.com/GiaHuy-2546/App_CustomThemeWindow/releases/latest">
    <img src="https://img.shields.io/badge/Tải_Bộ_Cài_Đặt-Win11ThemeStudio--Setup.exe-1C64C4?style=for-the-badge&logo=windows11&logoColor=white" alt="Download Win11ThemeStudio Setup">
  </a>
  <img src="https://img.shields.io/badge/GPU_Direct3D_11-0.14%25_CPU_•_13_MB_RAM-2E8B57?style=for-the-badge" alt="GPU Performance">
  <img src="https://img.shields.io/badge/Rust-Native_Windows_11-555555?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
</p>

![Giao diện Win11 Theme Studio phong cách sáng thoáng kiểu Windows 11 Fluent](docs/screenshots/desktop_theme_showcase.png)

---

## Tải về & Cài đặt (Bộ cài đặt chuẩn Windows 11 như Lively Wallpaper)

1. Vào mục **[Releases (Bản phát hành mới nhất)](https://github.com/GiaHuy-2546/App_CustomThemeWindow/releases/latest)**.
2. Tải tệp **`Win11ThemeStudio-Setup-v1.7.0.exe`** *(trình cài đặt hoàn chỉnh cho Windows 11)*.
3. Nhấp đúp chạy trình cài đặt:
   - Chọn thư mục cài đặt (mặc định `%LocalAppData%\Programs\Win11ThemeStudio`, không cần quyền Admin để cài).
   - Tích chọn tạo biểu tượng ngoài **Desktop** và **Tự động chạy nền nhẹ cùng Windows 11** nếu muốn.
   - Nhấn **Install** → hoàn tất và mở ngay **Win11 Theme Studio** từ Start Menu / Desktop.
4. **Khi muốn gỡ cài đặt:** Mở **Windows Settings → Apps → Installed Apps → Win11 Theme Studio → Uninstall**. Trình gỡ cài đặt sẽ tự động tắt tiến trình nền, khôi phục hình nền gốc và mũi tên Shortcut mặc định của Windows 11.

> **Lưu ý khi mở lần đầu:** Nếu Windows Defender SmartScreen hiện cảnh báo ứng dụng mã nguồn mở chưa ký số, bấm **More info (Thông tin thêm)** → **Run anyway (Vẫn chạy)**.

---

## Hiệu năng thực tế (Đo trên Windows 11 26H2, 1920×1080)

Sau khi bấm **Áp dụng lên Desktop**, bạn có thể **đóng cửa sổ Studio** — chỉ còn tiến trình nền siêu nhẹ `--daemon` chạy ở khay hệ thống (System Tray):

| Chế độ đang chạy nền (`--daemon`) | CPU sử dụng | RAM (Working Set) | Ghi chú |
|---|---:|---:|---|
| **Ngăn kéo Icon (đang ẩn / chờ ở rìa màn hình)** | **0.0%** | **~2–4 MB** | Thuần Win32 `GetMessageW`, không dùng WebView/Chromium |
| **Ảnh tĩnh + 18 Khung Icon** | **0.0%** | **~0.5 MB** | GDI tĩnh siêu nhẹ |
| **Video động (GPU Direct3D 11) + 18 Khung Icon** | **~0.14%** | **~12.8 MB** | Giải mã H.264/HEVC & vẽ khung 100% trên GPU |
| **Khi phóng to cửa sổ làm việc / chơi game** | **0.0%** | **~12.8 MB** | Tự động tạm dừng hoàn toàn khi Desktop bị che |

---

## Tính năng nổi bật

### 1. Xem trước trực tiếp Y HỆT Desktop thật ngay trong Studio (Live Demo 1:1)
- Tự động đọc **độ phân giải màn hình, tỷ lệ DPI, toàn bộ vị trí & biểu tượng thật của các app trên Desktop của bạn** và **cỡ icon hiện tại** (*Nhỏ / Vừa / Lớn*).
- **Phát trực tiếp Video động & GIF ngay trong khung xem trước** với đầy đủ chế độ căn khung (*Fill / Fit / Stretch / Center*), tỷ lệ phóng, độ sáng, tương phản, màu phủ và khung icon trước khi bấm Áp dụng.
- Hỗ trợ chuyển nhanh chế độ xem thử **Khớp Desktop thật / Nhỏ (32px) / Vừa (48px) / Lớn (96px)** và nút **Làm mới Desktop**.

---

### 2. Nền Desktop Tĩnh & Động (GPU Direct3D 11 + Windows Media Foundation)
- Hỗ trợ **Ảnh tĩnh** (`PNG`, `JPG`, `WEBP`, `BMP`), **Ảnh động `GIF`**, **Video động** (`MP4`, `MOV`, `WMV`, `AVI`) và **Màu đơn / Gradient**.
- **Đường ống 100% GPU Direct3D 11 + `IMFDXGIDeviceManager`:** giải mã phần cứng video, đổi màu NV12→RGB, chỉnh màu sắc bằng HLSL Pixel Shader và ghép khung icon trực tiếp trong VRAM — **không cần cài thêm FFmpeg**, giảm CPU gấp **56×** và giảm RAM gấp **8×** so với dựng bằng CPU/GDI.
- Tương thích hoàn toàn **Windows 11 21H2–26H2 (build 26100–26300+)**.

---

### 3. Khung Icon theo 3 kích thước chuẩn Windows 11 & Ẩn / Đổi Mũi tên Shortcut

![Khung Icon Desktop và các chế độ Mũi tên Shortcut](docs/screenshots/icon_frames_and_arrows.png)

- **3 kích thước khung mặc định khớp 3 cỡ icon Windows 11** + chế độ **Tự động (Auto)** tự co giãn theo DPI:
  - **Nhỏ (Small — 32px)**, **Vừa (Medium — 48px)**, **Lớn (Large — 96px)**, hỗ trợ tùy chọn *Bao khung cả tên app*.
  - Mục **Nâng cao** cho phép chỉnh kích thước cụ thể (Width/Height), bo góc, viền, đổ bóng, dịch chuyển X/Y và màu sắc chi tiết.
- Hỗ trợ khung bằng **Màu / Gradient**, **Ảnh tĩnh** hoặc **Ảnh động `GIF`**.
- **Ẩn hoặc thay đổi mũi tên Shortcut góc trái dưới mỗi app:**
  - Xuất chuẩn `.ico` **ARGB 32-bit đa độ phân giải** (`16/20/24/32/40/48/64/256 px`) tương thích mọi mức DPI Windows 11, **khắc phục triệt để lỗi ô vuông đen** khi ẩn mũi tên.
  - Tự động xin quyền UAC nhanh, xóa bộ nhớ đệm `iconcache*.db` và làm mới Windows Explorer để áp dụng ngay.

---

### 4. Ngăn kéo Icon kính mờ không màu 120 FPS (Cập nhật lớn ở v1.7.0!)
- **Tối ưu mượt 120 FPS:** dùng bộ đệm `HBITMAP` + `base_bgra` cố định + cache từng ô icon/label + `UpdateLayeredWindowIndirect` theo vùng thay đổi (`dirty_rect`) — **< 0.25 ms** mỗi khung kéo/hover, **0.0% CPU** khi chờ!
- **Kính mờ không màu phần cứng Windows 11** (`ACCENT_ENABLE_BLURBEHIND` + bo góc `SetWindowRgn`), tự động áp dụng **Khung Icon của Theme** lên từng icon trong Ngăn kéo và hỗ trợ **4 kiểu màu 1 chạm** (*Kính mờ không màu / Sáng mờ dịu / Tối mờ dịu / Kem ấm nhẹ*).
- **Chỉ hiện ở nền Desktop theo mặc định** (thuộc sở hữu `Progman`, không đè lên trình duyệt/VS Code/game trừ khi bật *Luôn nổi trên tất cả ứng dụng*).
- **Điều chỉnh mượt ngay bên ngoài không cần mở GUI:** nút **`− 52px +`** & **`Ctrl + Cuộn chuột`** đổi kích thước icon tức thì, **kéo góc dưới phải** co giãn kích thước vùng mờ, **`Ngang ↔ Dọc`**, **`+ Vùng`**, nháy đúp sửa tên vùng tiếng Việt (IME), gộp vùng không mất icon, kéo thả tự nhiên giữa các vùng.
- **Chuột phải lên app giống hệt Windows 11 Desktop** (`IContextMenu` / `IContextMenu2` / `IContextMenu3` gốc + menu con *Ngăn kéo Icon*), dùng trực tiếp icon thật của Windows Shell.
- **Nút bật/tắt nhanh độc lập** ngay trên thanh bên GUI (*Nền Desktop* / *Khung Icon* / *Ngăn kéo Icon*) giúp dùng riêng từng tính năng cực gọn.

---

### 5. Giao diện tối giản, thoáng, dịu mắt & Quản lý Theme linh hoạt
- Phong cách **Windows 11 Fluent tối giản**, mặc định tông **Sáng dịu** và nút đổi nhanh sang **Tối dịu mắt** (không màu neon chói mắt).
- Tạo theme mới, lưu chỉnh sửa, nhân bản, xóa, xuất/nhập file `.json`, kèm sẵn 4 bộ theme dịu mắt (*Sương Sớm*, *Giấy Ấm*, *Đêm Dịu*, *Windows 11 Mặc định*) và biểu tượng **System Tray** gọn nhẹ.

---

## Dành cho lập trình viên (Tự biên dịch & đóng gói Installer)

```powershell
git clone https://github.com/GiaHuy-2546/App_CustomThemeWindow.git
cd App_CustomThemeWindow
cargo test
cargo build --release
.\target\release\Win11ThemeStudio.exe --export-icon assets\app_icon.ico
# Đóng gói thành Win11ThemeStudio-Setup-v1.5.0.exe bằng Inno Setup 6:
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\Win11ThemeStudio.iss
```

### Tham số dòng lệnh tích hợp sẵn

| Tham số | Chức năng |
|---|---|
| *(không tham số)* | Mở giao diện Studio |
| `--daemon` | Chạy tiến trình nền siêu nhẹ + System Tray (không tốn RAM OpenGL) |
| `--apply "<Tên Theme>"` | Áp dụng nhanh một bộ theme đã lưu |
| `--restore-defaults` | Khôi phục ảnh nền gốc & mũi tên Shortcut mặc định |
| `--export-icon <path>` | Xuất file biểu tượng `app_icon.ico` đa phân giải |

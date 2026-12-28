# Win11 Theme Studio

<p align="center">
  <strong>Tùy biến giao diện Desktop Windows 11 chỉ với 1 tệp EXE duy nhất — Đơn giản, Thoáng mắt, Dễ cài & Dễ gỡ</strong>
</p>

<p align="center">
  <a href="https://github.com/GiaHuy-2546/App_CustomThemeWindow/releases/latest">
    <img src="https://img.shields.io/badge/Tải_Xuống-Win11ThemeStudio.exe_(1_file_duy_nhất)-1C64C4?style=for-the-badge&logo=windows11&logoColor=white" alt="Download Win11ThemeStudio.exe">
  </a>
  <img src="https://img.shields.io/badge/Rust-Native_Windows_11-555555?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
</p>

![Giao diện Win11 Theme Studio phong cách sáng thoáng kiểu Windows 11 Fluent](docs/screenshots/desktop_theme_showcase.png)

---

## Tải về & Cài đặt (Chỉ 1 file `.exe` duy nhất — Dành cho mọi người dùng)

Mọi thứ (giao diện, công cụ áp dụng theme, bộ cài đặt và gỡ cài đặt chuẩn Windows 11) đều đã được đóng gói gọn trong **duy nhất 1 tệp `Win11ThemeStudio.exe`** (~7 MB), không cần giải nén, không cần file phụ hay cài thêm thư viện:

1. Vào mục **[Releases (Bản phát hành mới nhất)](https://github.com/GiaHuy-2546/App_CustomThemeWindow/releases/latest)**.
2. Bấm tải tệp **`Win11ThemeStudio.exe`**.
3. Nhấp đúp mở **`Win11ThemeStudio.exe`**:
   - Ngay phía trên màn hình sẽ có nút **"Cài đặt ngay (1 bước)"** để tự động cài vào Windows 11 (tạo biểu tượng ở Start Menu, Desktop và thêm vào *Windows Settings → Apps*).
   - Hoặc bấm **"Để sau"** nếu chỉ muốn dùng thử ngay mà không cần cài đặt.
4. **Khi muốn gỡ cài đặt:** Mở **Windows Settings → Apps → Installed Apps → Win11 Theme Studio → Uninstall** *(hoặc gỡ ngay trong tab **Cài đặt & Hệ thống** của ứng dụng)*. Ứng dụng sẽ tự động khôi phục nền Desktop, Taskbar và mũi tên Shortcut về mặc định của Windows 11.

> **Lưu ý khi mở lần đầu:** Nếu Windows Defender SmartScreen hiện thông báo ứng dụng chưa ký số, bấm **More info (Thông tin thêm)** → **Run anyway (Vẫn chạy)**.

---

## Tính năng chính

### 1. Giao diện đơn giản, thoáng, dịu mắt (Hỗ trợ Sáng / Tối)
- Thiết kế theo phong cách **Windows 11 Fluent tối giản**, khoảng trống thoáng, chữ rõ ràng, **không dùng màu neon chói mắt**.
- Mặc định tông **Sáng nhẹ** sạch sẽ và có nút chuyển nhanh sang tông **Tối dịu mắt** ở góc trên bên trái.
- Các tùy chọn phổ biến đặt ngay phía trước; các thông số chuyên sâu (Hue, Contrast, Offset X/Y...) được gập gọn trong mục **Tùy chỉnh nâng cao** để tránh rối mắt.

---

### 2. Nền Desktop (Ảnh tĩnh / GIF / Video / Màu dịu)
- Chọn **Ảnh** (`PNG`, `JPG`, `WEBP`, `BMP`), **Ảnh động `GIF`**, **Video** (`MP4`, `WEBM`, `MKV`, `MOV`, `AVI`) hoặc **Màu đơn / Gradient**.
- Hiển thị trực tiếp phía sau icon Desktop (tương thích Windows 11 21H2–25H2+).
- Chỉnh độ sáng, tương phản, bão hòa, tông màu, phủ màu, chế độ vừa khung (`Fill/Fit/Stretch/Center/Tile`), tỷ lệ phóng và tự động tạm dừng video khi mở game/ứng dụng toàn màn hình.

---

### 3. Thanh Taskbar & Hiển thị Hiệu năng (CPU, RAM, Disk, Mạng...)

![Các chế độ hiển thị hiệu năng trên thanh Taskbar](docs/screenshots/taskbar_performance_modes.png)

- Tùy chỉnh thanh Taskbar: Trong suốt hoàn toàn, Kính mờ (Blur), Kính Acrylic, Màu đơn, Gradient, Ảnh tĩnh, GIF hoặc Video; tùy chỉnh bo góc kiểu Floating Dock, chiều cao, lề, viền nhẹ và căn giữa/trái.
- **Hiển thị Hiệu năng trực tiếp trên Taskbar:**
  - Tự chọn **bật hoặc tắt từng chỉ số**: **CPU (%)**, **RAM (%)**, **Dung lượng RAM (GB)**, **Ổ đĩa C (%)**, **Tốc độ Mạng (↓ / ↑)**, **Pin Laptop (%)**.
  - **5 kiểu hiển thị linh hoạt:**
    1. Chỉ số & Phần trăm gọn nhẹ (`CPU 28% | RAM 54% | NET ↓2.1M`)
    2. Số % kèm thanh tiến trình dịu mắt (tự báo đỏ khi tải cao > 75–85%)
    3. Số % kèm sóng năng lượng chuyển động theo % tải
    4. Số % kèm linh vật chạy nhanh dần theo % CPU (kiểu RunCat)
    5. Số % kèm ảnh động **GIF tự chọn** (tự tăng tốc theo % tải)

---

### 4. Khung Icon Desktop (Màu / Ảnh / GIF) & Ẩn / Đổi Mũi tên Shortcut

![Khung Icon Desktop và các chế độ Mũi tên Shortcut](docs/screenshots/icon_frames_and_arrows.png)

- **Thêm khung nền cho Icon Desktop:** tự tạo bằng màu/Gradient/bo góc/viền hoặc chọn **ảnh tĩnh / ảnh động GIF** làm nền khung.
- **Xem trước trực tiếp tỷ lệ 1:1** ngay trong ứng dụng khi kéo chỉnh kích thước, bo góc, màu sắc và ảnh GIF.
- **Ẩn hoặc thay đổi mũi tên Shortcut nhỏ ở góc trái dưới mỗi app:** ẩn hoàn toàn, đổi sang chấm tròn nhỏ, mũi tên dịu màu, ngôi sao nhỏ hoặc chọn file `.png`/`.ico` bất kỳ (tự xin quyền UAC khi áp dụng).

---

### 5. Quản lý nhiều bộ Theme & System Tray
- Tạo theme mới, lưu chỉnh sửa, nhân bản, xóa, nhập/xuất file `.json` để sao lưu hoặc chia sẻ.
- Kèm sẵn 4 bộ theme dịu mắt: *Sương Sớm (Morning Mist)*, *Giấy Ấm (Warm Linen)*, *Đêm Dịu (Calm Slate)* và *Windows 11 Mặc định*.
- Có biểu tượng ở khay hệ thống (System Tray) để mở nhanh, tạm dừng hiệu ứng hoặc khôi phục mặc định Windows 11.

---

## Phát nền Video không cần cài thêm phần mềm
- Ứng dụng tích hợp trực tiếp **Windows 11 Media Foundation** ngay trong `Win11ThemeStudio.exe`: phát mượt **Video MP4 (H.264), MOV, WMV, AVI** làm nền Desktop và nền Taskbar **ngay lập tức mà không cần tải hay cài FFmpeg**.
- Ảnh tĩnh, Gradient, Acrylic/Blur, Thanh Hiệu năng, Khung Icon và Ảnh động GIF cũng hoạt động **100% độc lập trong 1 file `.exe`**.
- *(Tùy chọn)* Nếu bạn dùng các định dạng đặc thù như `.mkv` hoặc `.webm`, ứng dụng sẽ tự động tận dụng `ffmpeg.exe` nếu máy có sẵn.

---

## Dành cho lập trình viên (Tự biên dịch từ mã nguồn)

```powershell
git clone https://github.com/GiaHuy-2546/App_CustomThemeWindow.git
cd App_CustomThemeWindow
cargo test
cargo build --release
.\target\release\Win11ThemeStudio.exe
```

### Tham số dòng lệnh tích hợp sẵn trong `Win11ThemeStudio.exe`

| Tham số | Chức năng |
|---|---|
| *(không tham số)* | Mở giao diện Studio + chạy System Tray |
| `--daemon` | Chạy nền không mở cửa sổ (dùng khi khởi động cùng Windows) |
| `--apply "<Tên Theme>"` | Áp dụng nhanh một bộ theme đã lưu |
| `--install --desktop-shortcut --autostart` | Cài đặt chuẩn Windows 11 từ dòng lệnh |
| `--uninstall` | Gỡ cài đặt sạch sẽ & khôi phục Windows 11 mặc định |
| `--restore-defaults` | Khôi phục toàn bộ giao diện về mặc định Windows 11 |

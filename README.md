# Win11 Theme Studio

<p align="center">
  <strong>Tùy biến hình nền động, khung icon, ẩn mũi tên shortcut và gom icon gọn gàng như điện thoại trên Windows 11.</strong><br>
  Siêu nhẹ, dễ dùng, cài đặt nhanh chỉ với 1 file.
</p>

<p align="center">
  <a href="https://github.com/GiaHuy-2546/App_CustomThemeWindow/releases/latest">
    <img src="https://img.shields.io/badge/Tải_ngay-Win11ThemeStudio--Setup.exe-1C64C4?style=for-the-badge&logo=windows11&logoColor=white" alt="Tải Win11 Theme Studio">
  </a>
</p>

<p align="center">
  <img src="docs/screenshots/demo.gif" alt="Minh họa cách hoạt động của Win11 Theme Studio" width="100%">
</p>

---

## Cài đặt trong 1 phút

1. Bấm nút **Tải ngay** ở trên (hoặc vào mục **[Releases](https://github.com/GiaHuy-2546/App_CustomThemeWindow/releases/latest)**) và tải file **`Win11ThemeStudio-Setup-v1.8.0.exe`**.
2. Nhấp đúp vào file vừa tải → nhấn **Install** là xong *(không cần cài thêm phần mềm phụ như FFmpeg)*.
3. Mở **Win11 Theme Studio**, chọn kiểu bạn thích rồi bấm **Áp dụng lên Desktop**. Có thể đóng cửa sổ app — hiệu ứng vẫn chạy nền rất nhẹ ở khay hệ thống.

> **Mẹo nhỏ:** Nếu Windows hiện cảnh báo khi mở lần đầu (do app miễn phí chưa mua chữ ký số), chọn **More info (Thông tin thêm)** → **Run anyway (Vẫn chạy)**.
>
> **Gỡ cài đặt:** Vào **Settings → Apps → Installed Apps → Win11 Theme Studio → Uninstall**. Máy sẽ tự khôi phục nền và mũi tên mặc định.

---

## Có gì hay?

- **Nền Desktop ảnh & video:** Dùng ảnh tĩnh, GIF hoặc video MP4 làm hình nền, tự tạm dừng khi bạn mở toàn màn hình làm việc hoặc chơi game.
- **Khung icon & ẩn mũi tên shortcut:** Thêm khung màu/ảnh/GIF theo đúng 3 cỡ icon Windows 11 (*Nhỏ / Vừa / Lớn*) và ẩn hoặc đổi mũi tên góc trái dưới mà không bị ô đen.
- **Ngăn kéo Icon như điện thoại:** Gom các icon thật vào nút nhỏ ở rìa màn hình; bấm mở ra nền kính mờ bo góc gọn đẹp, kéo thả chia nhóm, đổi tên tiếng Việt trực tiếp và chuyển bố cục ngang/dọc mượt mà.
- **Nhẹ & dịu mắt:** Giao diện sáng/tối nhẹ nhàng, lưu nhiều bộ theme để chuyển đổi nhanh. Khi chạy nền chờ gần như **0% CPU**; phát video nền cũng chỉ khoảng **0.14% CPU**.

<p align="center">
  <img src="docs/screenshots/icon_frames_and_arrows.png" alt="Các mẫu khung icon và kiểu mũi tên shortcut" width="92%">
</p>

---

## Mẹo dùng nhanh Ngăn kéo Icon

- **Đổi tên nhóm:** Bấm trực tiếp vào tên nhóm (hoặc nút **Sửa**) → gõ tên mới → **Enter**.
- **Thêm / gộp nhóm:** Bấm **`+ Vùng`** hoặc chuột phải vào vùng trống *(gộp vùng không làm mất icon)*.
- **Đổi cỡ icon:** Bấm **`−` / `+`** ở góc trên phải hoặc giữ **`Ctrl` + cuộn chuột**.
- **Đổi ngang / dọc:** Bấm **`Ngang ↔ Dọc`**; kéo góc dưới phải để chỉnh kích thước bảng.
- **Chuột phải lên icon:** Mở menu Windows 11 quen thuộc y như ngoài Desktop.

---

<details>
<summary><b>Dành cho lập trình viên (tự build từ mã nguồn)</b></summary>

```powershell
git clone https://github.com/GiaHuy-2546/App_CustomThemeWindow.git
cd App_CustomThemeWindow
cargo test
cargo build --release
```

Đóng gói trình cài đặt bằng Inno Setup 6: `installer\Win11ThemeStudio.iss`.

</details>

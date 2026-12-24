# gotiengviet

Bộ gõ tiếng Việt cho Windows 10/11 (64-bit). Một file exe nhỏ, viết bằng Rust, giao diện và cách gõ theo EVKey.

Đang ở giai đoạn beta. Gặp lỗi thì báo ở [Issues](https://github.com/n3d06/gtv/issues).

## Cài đặt

Tải ở [trang phát hành](https://github.com/n3d06/gtv/releases):

- `gotiengviet-...-setup.exe`: bản cài, có tự cập nhật từ 0.1.0-beta.13. Mặc định cài cho riêng bạn, không cần quyền admin.
- `gotiengviet.exe`: chạy luôn, không cần cài.

Exe chưa ký số nên SmartScreen có thể cảnh báo: chọn **More info > Run anyway**.

## Dùng nhanh

App nằm ở khay hệ thống. Icon chữ **V** là đang gõ tiếng Việt, chữ **E** là tiếng Anh. Bấm vào icon để chuyển E/V, bấm chuột phải để mở menu, nhấp đúp để mở bảng điều khiển.

| Phím mặc định | Việc |
|---|---|
| `Ctrl + Shift` | Chuyển tiếng Việt / tiếng Anh |
| `Shift + Alt` | Trả từ đang gõ về đúng những phím đã bấm |
| `Ctrl + Shift + Alt + F5` | Mở bảng điều khiển |
| `Ctrl + Shift + Alt + F7` | Chuyển mã đoạn chữ trong Clipboard |
| `Ctrl + Shift + Alt + F8` | Mở bảng gõ tắt |

Các phím này và những phím F còn lại đổi được trong tab **Phím tắt**.

## Tính năng

- **Kiểu gõ:** Telex, Telex đơn giản, VNI, Telex + VNI, VIQR, Microsoft VI Layout, tự định nghĩa.
- **Bảng mã:** Unicode, TCVN3 (ABC), VNI Windows và 14 bảng khác.
- **Chuyển mã** cho Clipboard và file `.txt`, `.rtf`, giữ định dạng và tự đổi phông.
- **Gõ tắt** có biến: ngày giờ, Clipboard, số đếm, đọc số thành chữ.
- **Loại trừ ứng dụng** theo tên file hoặc tiêu đề cửa sổ, và tự tắt trong game.
- **Kiểm tra chính tả**, tự viết hoa đầu câu, tự khôi phục từ sai.
- **Sửa lỗi dấu** trên thanh địa chỉ trình duyệt và ô gợi ý của Excel.
- **Nền sáng, nền tối** theo Windows.

Telex đơn giản khác Telex ở chỗ phím `w` đứng một mình vẫn là `w`, không thành `ư`.

## Gõ tắt

Mỗi dòng gồm chữ tắt và nội dung. Bấm **Chèn biến** trong bảng gõ tắt để thêm phần tự thay đổi:

| Nội dung | Ra |
|---|---|
| `ngày %dd/MM/yyyy%` | ngày 24/12/2026 |
| `%dddd%, %HH:mm%` | Thứ Năm, 09:05 |
| `HD%COUNTER:000%` | HD001, lần sau HD002 |

## Câu hỏi thường gặp

**Không gõ được trong app chạy quyền admin?** Bật **Chạy với quyền admin** trong tab Hệ thống. Windows không cho app quyền thường gửi phím vào cửa sổ quyền admin.

**Chữ bị lặp hoặc sai dấu trên thanh địa chỉ?** Trong tab Cơ bản, đổi từ **Sửa lỗi dấu của Gợi ý 1** (mặc định) sang **Gợi ý 2**.

**Tự nhiên không bỏ dấu được?** Bấm `Ctrl + Shift + Alt + F12` để khởi động lại phần bắt phím.

**App có gửi gì ra ngoài không?** App không ghi phím bấm ra file và không gửi đi đâu. App chỉ kết nối tới GitHub để kiểm tra và tải bản mới; tắt được ở mục **Kiểm tra cập nhật lúc khởi động**.

**Dữ liệu lưu ở đâu?** Cài đặt ở registry `HKCU\Software\gotiengviet`, danh sách gõ tắt và app loại trừ ở `%APPDATA%\gotiengviet`.

## Tự build

Cần [Rust](https://rustup.rs) và Visual Studio Build Tools (C++). Có thêm Inno Setup 6 thì tạo luôn bộ cài.

```powershell
.\build.bat
```

Cấu trúc code và quy ước nằm trong [agent.md](agent.md).

## Giấy phép

[MIT](LICENSE)

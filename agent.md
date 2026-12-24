# gotiengviet: hướng dẫn cho người và agent sửa code

Bộ gõ tiếng Việt cho Windows 10/11 (x64), viết bằng Rust, gọi thẳng Win32 qua `windows-sys`. Không dùng TSF, không dùng framework giao diện. Giao diện và cách hoạt động lấy EVKey 5.0.1 làm mẫu.

## Lệnh thường dùng

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
.\build.bat
```

- `build.bat` chạy test, build release ra `build\gotiengviet.exe`, và tạo bản cài nếu máy có Inno Setup 6.
- `gotiengviet.exe --log` in sự kiện phím ra console. `--selftest` gõ thử vào cửa sổ thật: nó chiếm bàn phím vài chục giây, và phải thoát bộ gõ đang chạy trước.
- Mỗi lúc chỉ chạy được một bản. Mở bản thứ hai chỉ hiện bảng điều khiển của bản đầu.
- Phát hành: sửa `.github/release-notes.md`, rồi đẩy tag `v*`. Tag có dấu `-` là bản thử. Số phiên bản lấy từ biến `GTV_VERSION`, không có thì là `0.0.0-dev`.

## Đường đi của một phím

```text
Windows -> input/hook.rs -> input/engine.rs -> input/telex.rs
                                 |
                                 v
                           input/emit.rs -> SendInput (hoặc input/clip.rs)
```

1. `hook.rs` nhận phím từ hook toàn hệ thống, bỏ qua phím do chính mình gửi (nhận ra bằng `MAGIC`).
2. `engine.rs` xử lý phím tắt, gõ tắt, tự viết hoa, app loại trừ, rồi đưa chữ cho `telex.rs`.
3. `telex.rs` trả về `Edit`: cần xóa những chữ nào và gõ thêm gì. `None` là cho phím đi qua.
4. `emit.rs` gửi Backspace và chữ mới trên luồng riêng. Khi còn phím chờ gửi, phím gõ tiếp cũng xếp hàng để không đảo thứ tự.

## Thư mục

| File | Việc |
|---|---|
| `src/main.rs` | Khởi động, chỉ cho một bản chạy |
| `src/input/telex.rs` | Luật đặt dấu, chung cho mọi kiểu gõ. Không gọi Windows |
| `src/input/methods.rs` | Mỗi kiểu gõ là một bảng phím -> hành động (`Act`) |
| `src/input/engine.rs` | Tùy chọn (`OPT_*`, `SETTINGS`), phím tắt, trạng thái từ. Hỏi Windows qua trait `Host` |
| `src/input/hook.rs` | Hook bàn phím và chuột, nhận diện app |
| `src/input/emit.rs`, `clip.rs` | Gửi phím; gửi qua clipboard |
| `src/data/` | `macro.txt` (gõ tắt), `exclude.txt` (app loại trừ) |
| `src/data/vars.rs`, `number.rs` | Biến trong gõ tắt; đọc số thành chữ |
| `src/data/charset.rs` | Bảng mã (TCVN3, VNI...), chuyển mã. Không gọi Windows |
| `src/data/rich.rs` | Chuyển mã cho HTML và RTF, giữ định dạng. Không gọi Windows |
| `src/sys/` | Registry, tự khởi động, danh sách game của Windows, quyền admin, kiểm tra bản mới |
| `src/ui/window.rs` | Khung cửa sổ chung: tỉ lệ DPI, nền tối, phông |
| `src/ui/settings.rs` | Bảng điều khiển |
| `src/ui/macro_editor.rs` | Bảng gõ tắt |
| `src/ui/list_editor.rs` | Danh sách app loại trừ |
| `src/ui/game_list.rs` | Danh sách game Windows đã nhận ra |
| `src/ui/method_editor.rs` | Kiểu gõ tự định nghĩa |
| `src/ui/converter.rs` | Công cụ chuyển mã |
| `src/ui/list_view.rs` | Lệnh dùng chung cho các danh sách trên |
| `src/ui/tray.rs` | Icon khay, menu, lưu cài đặt |
| `src/selftest.rs` | Chế độ `--selftest`, không phải unit test |

Unit test nằm riêng trong `tests.rs`, cạnh phần nó kiểm tra: `src/input/telex.rs` có `src/input/telex/tests.rs`.

## Dữ liệu của người dùng

- Cài đặt: registry `HKCU\Software\gotiengviet`.
- Danh sách: `%APPDATA%\gotiengviet\macro.txt` và `exclude.txt`, cứ 3 giây kiểm tra một lần và tự nạp lại nếu bị sửa ngoài app. File được ghi ra `.tmp` rồi mới thay file cũ.
- `OPT_NO_*`, `OPT_OLD_STYLE`, `OPT_STRICT_MARKS` là bit **tắt** của mục mặc định bật. Nhờ vậy cài đặt của bản cũ vẫn đúng. Thêm tùy chọn mới thì dùng bit mới, không đổi nghĩa bit cũ, và cập nhật `OPT_ALL`.
- Dòng `app.exe | mẫu;mẫu` trong `exclude.txt` chỉ loại trừ cửa sổ có tiêu đề khớp (`*`, `?`; mẫu không có hai dấu này thì chỉ cần nằm trong tiêu đề). Luật có tiêu đề chỉ xét ở `tray.rs`, vì chỉ ở đó biết lúc tiêu đề đổi; `hook.rs` chỉ xét luật cho cả app.
- `OPT_GAMES` coi game là app loại trừ, mặc định tắt. Danh sách lấy từ `HKCU\System\GameConfigStore`, so theo đường dẫn đầy đủ; Windows có thể nhận nhầm, nên nút Xem cho bỏ dấu từng game; game bị bỏ dấu ghi trong `typed_games.txt` theo tên file, vì có game (Roblox) đổi thư mục mỗi lần cập nhật.
- Biến trong gõ tắt (`%dd/MM/yyyy%`, `%CLIPBOARD%`...) nằm ở `src/data/vars.rs`. Luồng gửi phím mới tính giá trị, không tính trong hook, vì đọc clipboard có thể chậm. Chữ giữa hai dấu `%` mà không phải biến thì để nguyên; muốn gõ đúng dấu `%` thì viết `\%`. Chưa có âm lịch. `%COUNTER%` nhớ trong khóa `Counters`, xóa dòng gõ tắt rồi lưu thì đếm lại từ đầu.
- Mỗi dòng `macro.txt` là `chữ tắt - nội dung`. Chỗ xuống dòng ghi là `⏎`. Cũng đọc được `:`, `=`, và `||` của EVKey. Chữ tắt gồm chữ cái và chữ số, có ít nhất một chữ cái. Với VNI, phím số nào đang là dấu thì vẫn thành dấu, nên `2a1` không gõ ra được.

## Kiểu gõ và bảng mã

- Kiểu gõ nằm trong `Options`: Telex, VNI và Telex đơn giản giữ bit của bản cũ, các kiểu khác dùng ba bit `OPT_METHOD`. Đọc và ghi qua `method_of`, `with_method`. Thêm kiểu gõ thì thêm vào cuối `NAMES`.
- Kiểu gõ tự định nghĩa lưu ở `method.txt`, mỗi dòng `HÀNH_ĐỘNG = phím`, tên hành động giống EVKey. File trống thì gõ như Telex.
- Phím không phải chữ và số đi qua `symbol`. Trả về `None` là phím không bỏ dấu, khi đó mới xét gõ tắt rồi gọi `end`.
- VIQR: `chao.` ra `chạo`, muốn có dấu chấm thì gõ `chao\.`. Dấu `\` chỉ mất đi khi phím sau nó đáng lẽ bỏ dấu, nên `c:\data` vẫn nguyên.
- Các bảng mã đã chọn nằm trong giá trị `Charsets`: năm bit mỗi bảng (`Pick`), từ bit 20 là tùy chọn của công cụ chuyển mã. Số của bảng mã là vị trí trong `charset::NAMES`, chỉ thêm vào cuối.
- `telex.rs` luôn làm việc với Unicode. `engine.rs` tính số Backspace theo bảng mã (`charset::width`), `emit.rs` đổi chữ sang bảng mã lúc gửi.
- Chữ mã cũ được gửi dưới dạng Unicode như Windows hiểu theo bảng 1252: byte B8 là `¸`.
- `charset/tables.txt`: mỗi dòng một bảng, mỗi chữ có dấu là các byte hex, cùng thứ tự với `LETTERS`. Lấy từ EVKey, có hai chỗ đã sửa vì bản gốc trùng mã hoặc không đổi được ra byte: `Ặ` của BK HCM 1 là 9E, `Ỉ` của VPS là B7. Cả hai suy từ thứ tự của bảng, chưa đối chiếu với phông thật.
- TCVN3, Vietware F, VNU dùng chung mã cho chữ hoa và chữ thường có dấu, nên chuyển về Unicode ra chữ thường.
- Khi chuyển sang VIQR, dấu câu sau nguyên âm được thêm `\` để đọc lại không thành dấu thanh.
- Chuyển clipboard thì chuyển cả bản chữ trơn, HTML và RTF; các định dạng khác bị bỏ vì vẫn là chữ cũ. `rich.rs` chỉ đổi chữ và tên phông, phần còn lại giữ nguyên từng byte. Dữ liệu sai dạng thì bỏ riêng bản đó.
- Trong HTML và RTF, phông cho biết bảng mã: `.Vn` là TCVN3, `VNI-` là VNI, `VPS ` là VPS. Phông `.Vn...H` và `VPS ... Hoa` chỉ có chữ hoa nên đổi luôn thành chữ hoa. Phông ký hiệu (Symbol, Wingdings) không được đụng vào, nếu không dấu đầu dòng sẽ thành chữ.
- Chữ ư của TCVN3 là AD, trùng với gạch nối ẩn: RichEdit ghi thành `\-`, Word ghi `\'ad`. File có `\'ad` thì `\-` mới là gạch nối.
- Clipboard vừa chuyển xong mà chuyển lần nữa thì coi như đang ở bảng mã đích, để không giải mã hai lần.
- File bảng mã cũ ghi theo byte, còn lại ghi UTF-8.
- F3, F4 đổi bảng mã đang gõ. Không có X UTF-8 vì trên Windows nó giống hệt Unicode. Chưa có bảng mã theo từng app.

## Luật đặt dấu dễ nhầm

- Từ kết thúc bằng `c`, `ch`, `p`, `t` chỉ nhận dấu sắc, nặng. Nhờ đó `metro`, `matrix` không bị đặt dấu.
- "uơ" đứng cuối từ giữ nguyên (`thuở`, `huơ`), gõ thêm chữ thì thành "ươ" (`thương`). Thêm mũ cho "ươ" thì ra "uô".
- `giếng`: chữ `i` thuộc phụ âm đầu `gi`, nên phần vần chỉ còn `ê`.
- Gõ lại phím dấu thì bỏ dấu và in phím đó ra: `ass` ra `as`.
- `dead`: từ đã phục hồi hoặc quá dài, không đặt dấu nữa cho tới hết từ.
- `raw` giữ các phím đã gõ để phục hồi từ. Xóa lùi giữa từ có dấu thì `raw` là `None`, vì không biết phím nào còn.
- Tắt kiểm tra chính tả (`no_spell`) thì đặt dấu cả vào từ sai chính tả, kể cả `càt`.
- Cố ý khác EVKey: `[` và `]` không thành ơ, ư trong Telex; `khuow` ra `khuơ`.

## Gửi phím

- Thanh địa chỉ và Excel bôi đen phần gợi ý, nên Backspace đầu chỉ xóa phần đó. `Fix::Pad` gõ thêm dấu cách rồi xóa thêm một chữ. `Fix::Select` dùng Shift+Trái, không dùng được cho Excel vì ở đó là chọn ô.
- Gửi qua clipboard: mượn clipboard, chờ 100 ms như EVKey rồi mới dán bằng Shift+Insert, ngừng gõ 0,5 giây thì trả lại. Không sao lưu được nội dung cũ thì gửi như thường. Người dùng vừa chép thứ khác thì giữ thứ mới. Phải chờ vì Explorer và lịch sử clipboard mở clipboard ngay khi nó đổi, dán đúng lúc đó thì mất chữ; chờ thêm sau khi dán không giúp được.
- Xuống dòng trong gõ tắt gửi bằng Shift+Enter, vì Enter làm app chat gửi tin đi.
- `SendInput` gửi thiếu thì gửi tiếp phần còn lại, tối đa 11 lần, cách nhau 1 ms.
- "Gợi ý 2" dùng Shift+Trái. Tiêu đề cửa sổ là bảng tính (Google Sheets, Excel Online) thì đổi sang ký tự tạm, vì ở đó Shift+Trái là chọn ô.
- Phục hồi từ phải chờ nhả hết phím bổ trợ, vì Backspace khi còn giữ Ctrl, Alt là lệnh khác.
- Quyền thường không gửi được phím vào cửa sổ quyền admin.

## Hook

- Hàm hook phải trả về nhanh. Windows có thể lặng lẽ gỡ hook chậm, nên đổi cửa sổ là cài lại hook.
- Raw Input báo có phím mà hook im hơn 0,5 giây thì chờ thêm 0,3 giây; hook vẫn im thì cài lại. Phím làm lộ ra hook chết không được bỏ dấu.
- Không thấy lúc nhả phím khi có Win+L hoặc UAC, nên phải đối chiếu lại phím bổ trợ đang giữ.
- Bàn phím không phải Latin, hoặc AZERTY ở hàng số, cho ra chữ khác mã phím: `types_ascii` lo việc này.

## Giao diện

- Tọa độ trong `CTLS` là pixel ở 96 DPI; `Win` tự nhân tỉ lệ. Bảng điều khiển và bảng gõ tắt lấy vị trí theo EVKey.
- Bảng điều khiển được dựng sẵn 3 giây sau khi chạy; đóng chỉ là ẩn đi. Muốn biết nó có đang hiện không thì dùng `is_open`, còn `exists` là đã dựng.
- `Win::show` che cửa sổ (DWM cloak) tới khi vẽ xong, để không nháy trắng ở nền tối.
- Trong `settings.rs`, số của control cho biết tab: 100 là Cơ bản, 200 là Phím tắt, 300 là Hệ thống. Mục chưa làm thì khai báo bằng `off(...)` để mờ đi.
- Bảng điều khiển đổi mục nào lưu ngay mục đó. Riêng bảng gõ tắt chỉ ghi khi bấm Lưu, và khóa cửa sổ chủ để việc hỏi lưu không bị bỏ qua.
- Theme của Windows luôn vẽ chữ ô chọn màu đen, nên nền tối phải tự vẽ chữ.
- Mô tả khi rê chuột khai báo trong `TIPS` (`settings.rs`, `list_editor.rs`). Thêm mục mới thì thêm mô tả; mục chưa làm thì ghi "(chưa hỗ trợ)". Mô tả dài tối đa hai dòng và không chứa `\n`: có ngắt dòng thì Windows vẽ khung vuông thay cho bóng.
- Tooltip cũng gửi `NM_CUSTOMDRAW` về cửa sổ, nên phải so `hwndFrom` trước khi tự vẽ ô.
- Sửa giao diện thì xem cả nền sáng lẫn nền tối.

## Quyền admin

- Tự khởi động quyền thường dùng khóa `Run`. Quyền admin dùng scheduled task, và chỉ khi exe nằm trong Program Files: ở chỗ khác ai cũng thay được exe để mượn quyền.
- File XML của task ghi cạnh exe, không ghi ở `%TEMP%`. Tên người dùng lấy từ token, đường dẫn hệ thống hỏi từ Windows, không lấy từ biến môi trường.
- Bỏ quyền admin thì chạy lại qua `explorer.exe` để bản mới không thừa hưởng quyền.

## Kiểm tra bản mới

- `sys/update.rs` hỏi GitHub bản phát hành gần nhất, và chỉ cập nhật khi người dùng bấm: tải bộ cài, so SHA-256 với mã trong API của GitHub, chạy bộ cài im lặng. Bộ cài tự tắt app rồi mở bản mới. Mã này chống file hỏng, không phải chữ ký số. Bản chạy lẻ (không có `unins000.exe` cạnh exe) hoặc lúc lỗi thì mở trang tải. Không dùng địa chỉ `/latest` vì nó bỏ qua bản beta.
- `beta.10` mới hơn `beta.9`; bản chính thức mới hơn mọi bản beta cùng số.

## Quy ước

- Chú thích trong code càng ít càng tốt. Chỉ viết một dòng ngắn khi thiếu nó thì người sửa dễ làm hỏng. Giải thích dài thì viết vào file này.
- Không để hàm xem trước, mã thử hay log tạm trong `src`.
- Nhãn trên giao diện và lời commit viết tiếng Việt. Nhãn trong menu khay không kết thúc bằng "...".
- Không ghi phím bấm ra file hay gửi đi. `--log` chỉ in ra console khi người dùng tự bật.
- Sửa luật đặt dấu thì thêm ca vào `src/input/telex/tests.rs`.

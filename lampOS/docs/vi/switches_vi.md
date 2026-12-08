# Các công tắc

## Connect SDK và kit phát triển (#9438)

Connect SDK có sẵn trong ứng dụng (`control.set`) điều khiển kit. Lựa chọn
chung duy nhất là `/etc/systemd/system/lamp-control.service.d/developer.conf`,
nội dung chính xác `[Service]\nEnvironment=LAMP_CONTROL=on\n`, tệp thường
thuộc root quyền0644 trong thư mục root0755. Thiếu hoặc sai là tắt.
`lamp_msgs::kit::on()` kiểm tra chung; Bridge dùng `lamp-setup kit check` chỉ
đọc làm ExecCondition. Root có thể dùng `lamp-setup kit on|off` để đổi cùng
lựa chọn. Bỏ qua cờ cũ `/etc/lampOS/kit/on` và biến môi trường; không thêm UI
hay yêu cầu người dùng SSH.

Thao tác giữ khóa updater, dừng Bridge trước, đổi thiết lập, tải lại systemd,
khôi phục Eyes/Tasks đang chạy, khởi động lại Control rồi bật Bridge cuối cùng.
Tắt đóng Bridge và cửa local agent trước khi trả lời. Vẫn giữ phục hồi qua
developer.pending; reset xóa thiết lập và marker. Cài đặt giữ lựa chọn ứng
dụng và không tạo liên kết unit. Quyền camera, riêng tư và giới hạn chuyển
động vẫn có hiệu lực.

Xem [vòng đời kit](developer-kit-product_vi.md) và [danh mục tiếng Anh](../switches.md).

## Bộ nhớ hằng đêm

| Công tắc | Giá trị và mặc định | Người dùng nhận thấy gì |
|---|---|---|
| LAMP_MEMORY_NIGHTLY_SETTLE | Chỉ `on`, cùng với LAMP_MEMORY_NIGHTLY; tắt nếu không đặt; không unit nào đặt. Đối chiếu hằng đêm (#9682, đề xuất chờ First đồng ý; học từ add/update/delete/no-op của mem0): trong cùng lượt gọi hằng đêm, không thêm lượt gọi hay token nào vào giới hạn của đêm, Days `nightly_prepare` (gửi `settle:true`) đưa thêm `similar`: với mỗi bản ghi của ngày, theo từ ngữ của nó (luật truy vấn FTS của tìm kiếm), tối đa 8 fact, dòng hồ sơ và điều đã giữ còn hiệu lực của cùng người đó, chưa có trong `existing`, tổng cộng 32; prompt yêu cầu mỗi fact và dòng hồ sơ mới có `settle`: `add`, `update` (id cũ trong `supersedes`, có thể là một điều đã giữ), `retire` (id cũ trong `supersedes`, không ghi gì mới) hoặc `skip` (trùng lặp, bị bỏ). `nightly_apply` (gửi `settle:true`) thay thế như một chỉnh sửa hằng đêm: hàng cũ thành inactive và, với update, được nối bằng `replacements(newer, older)`; retire chỉ làm nó inactive. Một điều đã giữ (người đó yêu cầu giữ) không bao giờ bị retire, và chỉ được update khi mọi trích dẫn là bản ghi của chính người đó trong job này (không phải của phòng, không phải lời nghe lỏm như dòng của khách); ngược lại quyết định quay về add. Bị ẩn khỏi recall, tìm kiếm và note như mọi hàng bị thay thế; tìm kiếm `history` vẫn liệt kê. Chỉ hàng của chính người đó; không bao giờ của phòng, của scope luật hay của khách; hàng sức khỏe hay tiền bạc chỉ đổi từ lời người đó yêu cầu giữ. Quên nguồn của item mới sẽ xóa nó và không khôi phục gì. Journal đếm `skip` và `retire` trong các lý do. Tắt thì không dòng nào mang `settle` và đêm chạy như trước, từng byte. Cần lamp-memory cùng bản build (bản cũ từ chối trường này) | Qua đêm, khi bạn nói điều gì đã thay đổi, đèn thôi trả lời theo phiên bản cũ. |

## Lời gọi theo âm và theo chữ (#9697, `LAMP_NAME_WORDS`)

Tắt trừ khi đặt đúng `on`; không có trong unit nào; chỉ có tác dụng cùng
`LAMP_SIMPLE_CALL=on`. Khi bật, một lần lamp-name nghe thấy tên chỉ là lời gọi
khi nó nằm trong một câu mà giọng nói đã cắt (không có câu thì không bao giờ
mở lời gọi, ở bất kỳ điểm số nào) và thỏa một trong các điều sau:

- chắc chắn theo âm: điểm từ 0.999 trở lên;
- chữ của chính câu đó mở đầu bằng hey/hi/hello và Lamp/Lam/Lamb (cho phép một
  từ đệm phía trước), điểm từ 0.1 trở lên;
- câu mở đầu bằng một từ chỉ có nguyên âm rồi đến tên, điểm từ 0.5 trở lên;
- đọc lại riêng đoạn âm quanh lúc điểm tăng (1.4 s trước đến 0.45 s sau bước
  đầu tiên đạt 0.3, chỉ cắt từ âm của lượt đang nghe, vốn đã được gửi tới
  cùng dịch vụ chuyển giọng nói thành chữ) mở đầu như hai cách trên, điểm từ
  0.3 đến dưới 0.999.

Điều đầu tiên đúng sẽ quyết định, theo thứ tự: chữ của chính câu mở đầu bằng
"OK Lamp" (không bao giờ là lời gọi, ở mọi điểm số); chắc chắn theo âm; chữ của
chính câu; rồi mới đến lần đọc lại, nơi "OK Lamp" cũng không là lời gọi. Vì
vậy "OK Lamp" của lần đọc lại không bác bỏ một lần nghe chắc chắn hay một câu
mà chữ của chính nó mở đầu bằng lời gọi. Một
lần nghe ở ngưỡng của lamp-name (0.9 đến dưới 0.999) mà không thỏa điều nào
thì không còn là lời gọi. Chỉ câu do lần đọc lại quyết định mới chờ nó, tối đa
3.0 s; trễ hoặc lỗi thì không tính và được đếm trong nhật ký. Mỗi lần đọc lại
thuộc về lượt của nó: lượt kết thúc, lệnh dừng, tắt tiếng, thay đổi quyền
riêng tư hay giọng nói tắt đều kết thúc nó, sau đó không gửi thêm âm nào và
kết quả đến muộn không được tính. Nhật ký chỉ ghi lớp và số đếm, không
ghi chữ nào. lamp-name phải chạy với `--steps 0.1`.

`LAMP_NAME_WORDS_BARS` đặt sáu ngưỡng `sure,line,vowel,segment,greeting,short`,
mỗi ngưỡng là điểm từ 0.05 đến 1 hoặc `off`; mặc định
`0.999,0.1,0.5,0.3,off,off`. Hai đường `greeting` và `short` tắt theo mặc
định: trên bản ghi của chính lamp-dbda ngày 8/12, cả 4 lời gọi mở nhầm trong
cuộc họp đều đến từ hai đường này.

Kèm theo một phép đo thử, không mở lời gọi nào: với mỗi lần nghe tên từ 0.5
trở lên mà không nằm trong câu nào giọng nói đã cắt, nhật ký có một dòng chỉ
gồm số, cho biết âm đó "sáng" đến đâu (`bright_db`, `level_db`, `active`,
`window_ms`, `path=no_line`). Chỉ giữ số, không giữ âm: mỗi khối 10 ms cho ba
số (năng lượng, công suất 150 Hz đến 1 kHz, công suất 2 kHz đến 7 kHz) tính
trên 32 ms mới nhất, giữ 3.2 s trong bộ nhớ, không gửi đi, không ghi lại, và
xóa khi quyền riêng tư thay đổi hoặc âm của micrô bị ngắt quãng.

Chi tiết: [danh mục tiếng Anh](../switches.md), [second-voice.md](../second-voice.md).

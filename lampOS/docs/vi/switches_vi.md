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

Có thể thêm ngưỡng thứ bảy, `near` (mặc định tắt; sáu ngưỡng vẫn có nghĩa
như cũ): trong một câu giọng nói đã cắt, lần nghe tên đạt ngưỡng này là lời
gọi khi lần đọc thứ hai của đoạn chứa tên mở đầu gần giống lời gọi: ghép chữ
cái của hai từ đầu sau các từ đệm, tối đa 12 chữ, cách `heylamp`, `hilamp`
hoặc `hellolamp` không quá 2 lần sửa chữ. Không áp dụng khi lần đọc đó đã là
lời gọi viết đúng hoặc "OK Lamp"; "OK Lamp" ở câu hay ở đoạn vẫn từ chối.
Không bao giờ xét trên chữ của chính câu, và cần ngưỡng `segment` bật. Nhật
ký ghi `path=segment_near`, không ghi chữ nào. Số liệu (bản phát lại ngoại
tuyến của người xây đầu tiên, lamp-dbda ngày 8/12, ở 0.9): thêm 4 lời gọi
trên 400, không mở thêm câu nào không phải lời gọi, không gì trong 0.99 giờ
cuộc họp.

Kèm theo một phép đo thử, không mở lời gọi nào: với mỗi lần nghe tên từ 0.5
trở lên mà không nằm trong câu nào giọng nói đã cắt, nhật ký có một dòng chỉ
gồm số, cho biết âm đó "sáng" đến đâu (`bright_db`, `level_db`, `active`,
`window_ms`, `path=no_line`). Chỉ giữ số, không giữ âm: mỗi khối 10 ms cho ba
số (năng lượng, công suất 150 Hz đến 1 kHz, công suất 2 kHz đến 7 kHz) tính
trên 32 ms mới nhất, giữ 3.2 s trong bộ nhớ, không gửi đi, không ghi lại, và
xóa khi quyền riêng tư thay đổi hoặc âm của micrô bị ngắt quãng.

`LAMP_NAME_QUIET` (`on` đúng chữ; mặc định tắt; chỉ có tác dụng khi
`LAMP_NAME_WORDS=on`, nếu đặt riêng thì không làm gì và giọng nói báo một lần
lúc khởi động): đường cho lời gọi nhỏ. Một lần nghe tên không nằm trong câu
nào là lời gọi khi điểm cao nhất từ 0.999 trở lên, hoặc từ 0.9 trở lên và
phép đo trên đo được với `bright_db` từ -5.0 trở lên. Ngoài ra không gì mở
lời gọi: dưới 0.9, tối hơn -5.0 dB, hoặc không đo được thì vẫn đóng; lần nghe
nằm trong một câu vẫn theo quy tắc chữ như cũ. Không giữ và không gửi thêm âm
nào: chỉ dùng ba số mỗi khung 10 ms mà phép đo đã giữ. Lời gọi được báo trên
bus (`name/quiet`), và tuyến thứ hai xử lý như lần nghe 0.9 không có câu của
lamp-name khi chưa có quy tắc chữ: câu có chữ đầu tiên bắt đầu trong 15 s là
câu hỏi của lời gọi đó. Tắt micrô hoặc thay đổi quyền riêng tư thì không mở
gì. Dòng nhật ký của mỗi lần nghe ghi tầng đã mở hoặc lý do đóng, chỉ gồm số
(`quiet=call_sure`, `call_bright`, `closed_under_the_bar`, `closed_dull`,
`closed_not_measurable`, `closed_own_voice`, `closed_late`,
`closed_short_window`). Cần thêm `LAMP_SIMPLE_CALL=on` và
`LAMP_HEARD_CALL_TAKES_NEXT_LINE=on` để tuyến thứ hai xử lý được lời gọi;
thiếu một trong hai thì không lời gọi nào được xét và giọng nói báo một lần
lúc khởi động. Lần nghe bắt đầu trong chính giọng của đèn hoặc trong 1.5 s
sau đó không bao giờ là lời gọi, dù điểm cao đến đâu (#9343). Tầng "sáng" chỉ
xét trên cửa sổ trọn vẹn, liên tục của chính lần nghe đó: bước đến quá trễ
hoặc cửa sổ không đủ thì đóng. Âm của micrô bị ngắt thì bỏ luôn lần nghe đang
giữ cùng số đo của nó và mọi bước đến sau cho âm trước lúc ngắt. Khi đèn ngủ
hoặc tắt tiếng, giọng nói không nhận âm và không cắt câu nào nên không gì
được mở. Đường này không có thời gian chờ riêng giữa các lời gọi. Số liệu (bản phát lại ngoại tuyến của người xây
đầu tiên trên bản ghi lamp-dbda ngày 8/12, chưa phải chạy thật): 344 trên
400 lời gọi so với 326; 24 câu không phải lời gọi bị mở so với 22.

`LAMP_NAME_QUIET_BARS` đặt ba ngưỡng của đường này, `sure,bright,bright_db`,
chỉ được đọc khi `LAMP_NAME_QUIET=on`: mỗi ngưỡng là một số hoặc `off` (hai
điểm từ 0.5 đến 1, độ sáng từ -20 đến 20 dB). Không đặt hoặc để trống là
`0.999,0.9,-5.0`, đúng như đường này đã xây; giá trị không hợp lệ bị từ chối
một lần trong nhật ký lúc khởi động và dùng ngưỡng mặc định; giá trị có ngưỡng
`sure` thấp hơn điểm `bright` (ví dụ `0.8,0.9,-5`) cũng bị từ chối toàn bộ,
vì nó sẽ mở mọi lần nghe từ ngưỡng `sure` mà không cần đo. `off` tắt tầng
đó. Dòng lúc khởi động ghi các ngưỡng đang dùng. Mọi thứ khác giữ nguyên.
Mục đích: để lần chạy trên đèn thử tầng "sáng" từ 0.8 (bản phát lại ngoại
tuyến trên một đèn, chưa phải kết quả trên đèn: thêm 3 lời gọi trên 400,
không mở thêm câu nào không phải lời gọi, không gì trong 0.99 giờ cuộc họp).

`LAMP_NAME_WORDS` và `LAMP_NAME_QUIET` tắt cho đến khi có số liệu trên chính
chiếc đèn của người xây đầu tiên (#9697); sau đó được bật theo quy trình thông
thường: một pull request trên một chuyến tàu, cổng kiểm tra, rồi promote.

Chi tiết: [danh mục tiếng Anh](../switches.md), [second-voice.md](../second-voice.md).



## Câu tiếp lời có thể bị từ chối (#9697, `LAMP_GOING_ON_MAY_DECLINE`)

Chỉ `on`; tắt nếu không đặt; chỉ có tác dụng cùng `LAMP_SIMPLE_CALL=on`, trên
tuyến thứ hai; không nằm trong unit sản phẩm. Một câu được cho qua chỉ vì
bắt đầu trong 20 s sau lời cuối của đèn (`SIMPLE_GOING_ON`) được báo ghi chú
hội thoại (`conversation_note_for`) thay cho `SIMPLE_NOTE`, và mô hình được
phép từ chối nó (`not_for_me`). Ngoại lệ giữ nguyên: câu nhờ đèn làm việc của
nó, hoặc bắt đầu khi đèn đang trả lời, vẫn giữ `SIMPLE_NOTE`. Câu bị từ chối
thì đèn im lặng, `voice/turn` ghi `held_back`, không gia hạn gì
(`said_until_us` như trước) và không mở hội thoại, như `LAMP_DECLINE_SILENT`.
Mọi câu khác (lời gọi, câu sau lời gọi, câu hỏi của lời gọi đã nghe, lượt của
chính đèn) giữ `SIMPLE_NOTE` và không bao giờ bị từ chối: `not_for_me` của
chúng không được nhận và mô hình được hỏi lại một lần (`SAID_TO_IT_ANSWER`),
như đường không đơn giản trả lời câu gọi tên (`LAMP_NAMED_ALWAYS`). Mỗi câu
có thể bị từ chối chỉ nhận một kết quả `voice/turn`. Chỉ lời từ chối của mô
hình thay đổi kết quả: câu bị từ chối thì đèn im lặng và chỉ báo `held_back`
(hoặc `answered` nếu một công cụ đã chạy, như hiện nay). Mọi trường hợp khác,
kể cả vòng đầu lỗi (lỗi trước khi có chữ, vòng rỗng, bị cắt), vẫn như hiện
nay: một `answered`, báo khi chữ đầu tiên được nói, hoặc lúc kết thúc nếu
không có chữ nào; lượt bị bỏ trước đó (bị cắt, bị dừng, bị lượt mới thay, bị
lỗi) được báo một `answered` ngay khi bị bỏ. Lời gọi và mọi câu khi tắt công tắc vẫn được báo lúc cho
qua như cũ.
Tắt thì ghi chú, công cụ và việc từ chối như trước.

Người dùng nhận thấy: ngay sau một câu trả lời, đèn có thể im lặng bỏ qua lời
không nói với nó; mọi thứ khác như trước.

## Nhắc việc đúng giờ được nói bằng câu cố định (#9784, `LAMP_REMINDER_SAID_FIXED`)

Chỉ `on`; tắt nếu không đặt; không nằm trong unit sản phẩm; chỉ đến worker của
tuyến thứ hai, và chỉ có tác dụng khi tuyến đó nói nhắc việc
(`LAMP_VOICE_ROUTE=second`, `LAMP_SCHEDULE_SPEAK`). Một nhắc việc hoặc hẹn giờ đến hạn đúng
giờ (biết độ trễ và trễ dưới 3 phút), một mình (không ghép cái nào) và không
phải nói lại sau khi bị cắt (`provider_worker::reminder_plain`) được nói như
câu của chính đèn, không hỏi chat (`second_provider::say_reminder_fixed`):
đúng lời của chuông ngoại tuyến (`language::ring_words`: "You have a reminder.",
với hẹn giờ là "Your timer is done.", theo ngôn ngữ của chủ, rồi nội dung của nó), phát dần từ giọng như một câu cố
định, giữ trong luồng hội thoại là lời của đèn, và kết thúc như một lượt đã trả
lời, nên coordinator hoàn tất mục đó như với câu của chat. Nhắc việc trễ, nhắc
việc ghép và lần nói lại vẫn do chat diễn đạt như trước; hẹn giờ một mình cũng
được nói bằng câu cố định, vì món uống nước trong cảnh nói chuyện là hẹn giờ và
câu chỉ-cho-nhắc-việc bật 0 lần trong 2/2 block có bật công tắc (Nova, 10/12,
~/lamp-rows/seventh-9784/out-74ff-1210-090714-live). Journal ghi
`request N: a due reminder is said as the lamp's own line, no chat asked
(LAMP_REMINDER_SAID_FIXED)`. Tắt thì mọi nhắc việc do chat diễn đạt như trước.

Lý do: do chat diễn đạt, lời nhắc đến quá muộn so với khoảng lặng khi mọi người
nói chuyện trong phòng (trung vị 4.1 s, n=3888): câu tiếp theo của người bắt đầu
0.0-1.3 s sau khi lời nhắc bắt đầu phát (n=22; 22 trên 23 câu đèn tự nói đè lên
người, 20.53 giờ cảnh, 8-9/12, một đèn; ~/lamp-rows/seventh-goal2/REMINDER-FIGURES-1209.md). Hiệu quả chỉ là
ước tính, chưa đo trên đèn.

Người dùng nhận thấy: nhắc việc đến hạn được nói ngay bằng câu cố định "You have
a reminder." và nội dung, vừa với một khoảng lặng trong cuộc nói chuyện.

Chi tiết: [danh mục tiếng Anh](../switches.md), [second-voice.md](../second-voice.md).

## Xếp theo số từ khớp (#9762, `LAMP_MEMORY_RANK_MATCH_FIRST`)

Tắt trừ khi đặt đúng `on`; không có trong unit nào; lamp-memory tự đọc từ môi
trường của nó khi khởi động (cần `--memory-days`). Khi bật, một lần tìm theo
từ (`search`, tức gợi ý của một lượt, và `recall` có từ) đọc tối đa 200 kết
quả của chỉ mục, rồi xếp theo số từ nội dung khác nhau của câu hỏi mà mỗi mục
chứa, nhiều nhất trước; cùng số thì giữ thứ tự chỉ mục (điểm, rồi mới nhất),
mỗi ngày một mục trước rồi đến phần còn lại. Giới hạn (tối đa 50) và số byte
giữ nguyên; bộ lọc người, phạm vi, ngày và loại không đổi. Tắt thì kết quả
giống hệt trước. Số liệu (bộ kiểm 30 ngày): mục đã lưu có trong kết quả tra
cứu ở 59% câu hỏi dưới 15 ngày và 41% trên 15 ngày; các lần trượt dài hạn là
do dòng mới hơn chứa một từ xếp trên, không phải do cửa sổ ngày.

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory-days.md](../memory-days.md).

## Câu chờ khi tra trí nhớ, thời gian ngồi bàn hoặc danh sách nhắc chậm (#9784, `LAMP_RECALL_CHECKING_LINE`)

Tắt trừ khi đặt đúng `on`; không có trong unit nào; chạy trên tuyến thứ hai.
Khi bật, một lượt nói mà vòng 1 chỉ gọi `recall`, `desk_time` hoặc
`list_reminders` (`recall_line_read`; không có `remember`, `forget`, công cụ
ứng dụng hay công cụ nào khác bên cạnh), không có lời riêng
và chưa nói gì, sẽ nói một câu ngắn ("Let me check." hoặc "Let me think.", đổi
theo lượt, bằng ngôn ngữ của chủ) đúng một lần nếu 1.5 s sau khi người nói
xong (`APP_WAIT_LINE_AFTER`, cùng ngưỡng với câu chờ của ứng dụng) vẫn chưa có
gì được nói: trong lúc các lệnh đọc chạy (vòng sau được báo là câu đã nói)
hoặc, khi chúng xong nhanh, trong lúc vòng 2 chưa bắt đầu. Lượt có câu trả lời bắt đầu
trong 1.5 s thì không có câu chờ. Nhật ký ghi một dòng, không có lời của
người, kèm tên lệnh gọi và tên công tắc. Tắt: như cũ, từng byte.

Chi tiết: [danh mục tiếng Anh](../switches.md).

## Bộ nhớ hằng đêm

| Công tắc | Giá trị và mặc định | Người dùng nhận thấy gì |
|---|---|---|
| LAMP_MEMORY_NIGHTLY_SETTLE | Chỉ `on`, cùng với LAMP_MEMORY_NIGHTLY; tắt nếu không đặt; không unit nào đặt. Đối chiếu hằng đêm (#9682, đề xuất chờ First đồng ý; học từ add/update/delete/no-op của mem0): trong cùng lượt gọi hằng đêm, không thêm lượt gọi hay token nào vào giới hạn của đêm, Days `nightly_prepare` (gửi `settle:true`) đưa thêm `similar`: với mỗi bản ghi của ngày, theo từ ngữ của nó (luật truy vấn FTS của tìm kiếm), tối đa 8 fact, dòng hồ sơ và điều đã giữ còn hiệu lực của cùng người đó, chưa có trong `existing`, tổng cộng 32 và 16 KiB (phần còn lại của 64 KiB dành cho các bản ghi); prompt yêu cầu mỗi fact và dòng hồ sơ mới có `settle`: `add`, `update` (id cũ trong `supersedes`, có thể là một điều đã giữ), `retire` (id cũ trong `supersedes`, không ghi gì mới) hoặc `skip` (trùng lặp, bị bỏ). `nightly_apply` (gửi `settle:true`) thay thế như một chỉnh sửa hằng đêm: hàng cũ thành inactive và, với update, được nối bằng `replacements(newer, older)`; retire chỉ làm nó inactive. Update hay retire chỉ đổi một id mà `existing` hoặc `similar` của đêm đó đã đưa cho chính người đó; id khác thì quay về add. Một điều đã giữ (người đó yêu cầu giữ) không bao giờ bị retire, và chỉ được update khi mọi trích dẫn là bản ghi của chính người đó trong job này (không phải của phòng, không phải lời nghe lỏm như dòng của khách); ngược lại quyết định quay về add. Bị ẩn khỏi recall, tìm kiếm và note như mọi hàng bị thay thế; tìm kiếm `history` vẫn liệt kê. Chỉ hàng của chính người đó; không bao giờ của phòng, của scope luật hay của khách; hàng sức khỏe hay tiền bạc chỉ đổi từ lời người đó yêu cầu giữ. Quên nguồn của item mới sẽ xóa nó và không khôi phục gì. Journal đếm `skip` và `retire` trong các lý do. Tắt thì không dòng nào mang `settle` và đêm chạy như trước, từng byte. Cần lamp-memory cùng bản build (bản cũ từ chối trường này) | Qua đêm, khi bạn nói điều gì đã thay đổi, đèn thôi trả lời theo phiên bản cũ. |

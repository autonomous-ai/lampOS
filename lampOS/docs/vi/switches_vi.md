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

## Tên sau lời chào cũng là gọi tên (#9995, `LAMP_NAME_ALONE_GREETED`)

Tắt trừ khi đặt đúng `on`; không nằm trong unit sản phẩm; chỉ có tác dụng cùng
`LAMP_SECOND_NAME_CARRIES=on` trên route thứ hai, được truyền cho worker của nó.
Khi bật, một câu chỉ có tên đèn sau các lời chào mà phần chú ý bỏ qua, trong đó
có hey, hi hoặc hello (`attention::HEY_GREETINGS`: "Hi Lamp.", "Hello, Lamp.",
"Oh hi Lamp"), tên nói hai lần hoặc nghe thành "Lamb" sau lời chào ("Hi
Lamb."), không bao giờ là "Lamb." trơn hay "Okay, lamb." (món ăn, câu trả lời
cho "chicken or lamb?"), tối đa 4 từ (`greeted_name_alone`), được coi
là chỉ gọi tên, như một lời gọi: nó chờ câu nói tiếp theo
(`LAMP_SECOND_NAME_CARRIES`), và cùng `LAMP_NAME_ALONE_LOOKS` thì bị giữ lại,
đèn chỉ nhìn sang, câu bắt đầu trong 5 s sau đó được coi là nói kèm tên. Câu có
thêm bất kỳ từ nào khác ("Hi Lamp, what time is it?") vẫn được hỏi như trước.
Tắt thì như hiện nay.

Lý do: `name_alone` chỉ bỏ qua "hey" và "ok", nên trong cửa sổ 20 s, nơi câu
không kết thúc bằng thời gian chờ của lời gọi và bộ điều phối không gửi
`Called`, "Hi Lamp." được trả lời ngay và câu trả lời có thể rơi đúng lúc người
hỏi tiếp sau một quãng ngừng; đây là hành vi của code (bài test cho thấy), không
phải một câu đã nghe được trên đèn. Trên Finn (cặp 1–7 của B-9941), 5 trong 11
lần trả lời cho tên rơi vào câu hỏi là đi qua cửa sổ 20 s, không phải lời gọi
(thư mục cặp của Seventh out-b028-1209-190540-live đến out-b028-1210-033453-live,
bộ phân loại overlap_causes.py O1). Số từ nghe được của 5 lần đó là 3, 2, 2, 1, 1
(oc_dbg.py trên các khối B1); nội dung từ không được giữ lại. Hai lần một từ là tên
bị nghe nhầm mà công tắc này không bắt được; chưa biết các lần 2–3 từ có phải tên
sau lời chào hay không. Mặc định
cho sản phẩm do lần ROW lại của #9941 trên Finn quyết định (#9995).

## Gọi tên rồi chỉ nhìn (#9784, `LAMP_NAME_ALONE_LOOKS`)

Tắt trừ khi đặt đúng `on`; chỉ có tác dụng cùng `LAMP_SECOND_NAME_CARRIES=on`
trên route thứ hai. Khi bật, ban ngày cũng như ban đêm
(`LAMP_REST_THROUGH_SOUNDS`), một câu chỉ có tên đèn ("Hey Lamp") không được
trả lời bằng lời ("Yes?"): đèn chỉ nhìn sang (lamp-body quay theo tên). Câu bắt
đầu trong 5 s sau tên (`NIGHT_NAME_CARRIES_FOR`) được coi là nói kèm tên và
được trả lời. Câu bắt đầu trong khoảng đó mà không có gì cho thấy cùng một người nói (giọng không thấy mặt) thì được xét như câu riêng; nếu bị giữ, tên được trả lời thay cho nó như khi tắt công tắc, khi quy tắc cho câu của chính tên đi qua (chỉ giấc ngủ ban đêm vẫn giữ tên lại, `name_alone_held`; ROW FAIL của Seventh trên Finn, #9784, 10/12: 6 trên 40 lời gọi cảnh B được trả lời, so với 20 khi tắt, ~/lamp-rows/seventh-9784/out-b028-1210-144325-live; kiểm thử `name_carries::looking_at_its_name_a_heard_call_is_still_answered_in_a_held_lines_place`). Gọi tên lần nữa trong lúc đang giữ (tên trơn, hoặc lời gọi lamp-name nghe thấy) cũng chỉ được nhìn, không trả lời, giữ thêm 5 s mới và vẫn giữ lời gọi đầu. Với LAMP_SIMPLE_CALL, câu trong lúc giữ chỉ được trả lời khi tên trước đó là lời gọi lamp-name nghe thấy: câu được cho qua như câu của lời gọi đó, dù tên bị giữ chưa từng được cho qua (journal `said by a called name held with the look: the call's line, let out (LAMP_NAME_ALONE_LOOKS)`); sau một tên trơn chỉ bộ chuyển giọng nói thành chữ nghe được, câu vẫn bị giữ vì không có lời gọi. Tên bị giữ được giữ thêm 3 s sau lúc hết chờ (`LATE_START_GRACE`) cho câu có Start đến muộn: câu đó chỉ đi kèm tên khi âm thanh đầu tiên của nó bắt đầu trong lúc chờ (Alex, 10/12, #9941 + #10037 trên 19145: hết chờ mà không câu nào được ghép 22 lần, trong khi 22/24 câu hỏi sau tên bị giữ bắt đầu trong lúc chờ). Mỗi
tên bị giữ ghi một dòng journal `its answer is held back: only the lamp's
name: the lamp looks and says nothing, ...`. Lý do: trên Finn (cặp 5–9), câu trả lời cho tên ở giây 2,5
rơi đúng lúc người hỏi tiếp sau một quãng ngừng là 10 trong 102 khoảnh khắc tệ
đã biết của nhánh B-9820, trong 2,792 giờ cảnh (3,58 mỗi giờ; #9784
c7537861290, ~/lamp-rows/seventh-9784/out-b028-1209-{003733,015308,030639,042053,070145}-live).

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

## Bộ nhớ hằng đêm

| Công tắc | Giá trị và mặc định | Người dùng nhận thấy gì |
|---|---|---|
| LAMP_MEMORY_NIGHTLY_SETTLE | Chỉ `on`, cùng với LAMP_MEMORY_NIGHTLY; tắt nếu không đặt; không unit nào đặt. Đối chiếu hằng đêm (#9682, đề xuất chờ First đồng ý; học từ add/update/delete/no-op của mem0): trong cùng lượt gọi hằng đêm, không thêm lượt gọi hay token nào vào giới hạn của đêm, Days `nightly_prepare` (gửi `settle:true`) đưa thêm `similar`: với mỗi bản ghi của ngày, theo từ ngữ của nó (luật truy vấn FTS của tìm kiếm), tối đa 8 fact, dòng hồ sơ và điều đã giữ còn hiệu lực của cùng người đó, chưa có trong `existing`, tổng cộng 32 và 16 KiB (phần còn lại của 64 KiB dành cho các bản ghi); prompt yêu cầu mỗi fact và dòng hồ sơ mới có `settle`: `add`, `update` (id cũ trong `supersedes`, có thể là một điều đã giữ), `retire` (id cũ trong `supersedes`, không ghi gì mới) hoặc `skip` (trùng lặp, bị bỏ). `nightly_apply` (gửi `settle:true`) thay thế như một chỉnh sửa hằng đêm: hàng cũ thành inactive và, với update, được nối bằng `replacements(newer, older)`; retire chỉ làm nó inactive. Update hay retire chỉ đổi một id mà `existing` hoặc `similar` của đêm đó đã đưa cho chính người đó; id khác thì quay về add. Một điều đã giữ (người đó yêu cầu giữ) không bao giờ bị retire, và chỉ được update khi mọi trích dẫn là bản ghi của chính người đó trong job này (không phải của phòng, không phải lời nghe lỏm như dòng của khách); ngược lại quyết định quay về add. Bị ẩn khỏi recall, tìm kiếm và note như mọi hàng bị thay thế; tìm kiếm `history` vẫn liệt kê. Chỉ hàng của chính người đó; không bao giờ của phòng, của scope luật hay của khách; hàng sức khỏe hay tiền bạc chỉ đổi từ lời người đó yêu cầu giữ. Quên nguồn của item mới sẽ xóa nó và không khôi phục gì. Journal đếm `skip` và `retire` trong các lý do. Tắt thì không dòng nào mang `settle` và đêm chạy như trước, từng byte. Cần lamp-memory cùng bản build (bản cũ từ chối trường này) | Qua đêm, khi bạn nói điều gì đã thay đổi, đèn thôi trả lời theo phiên bản cũ. |

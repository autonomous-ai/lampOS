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

## Xếp theo số từ khớp (#9762, `LAMP_MEMORY_RANK_MATCH_FIRST`)

Tắt trừ khi đặt đúng `on`; unit lamp-memory của sản phẩm có đặt (quyết định của
Lead ngày 9/12, cùng `LAMP_MEMORY_RECALL_FUSED`); lamp-memory tự đọc từ môi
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

## Truy xuất gộp (#9681, `LAMP_MEMORY_RECALL_FUSED`)

Tắt trừ khi đặt đúng `on`; unit lamp-memory và lamp-voice của sản phẩm có đặt
(quyết định của Lead ngày 9/12: chỉ riêng tìm theo nghĩa làm truy xuất kém đi
khi tắt gộp). Khi bật, một lần `search` của chính người đã biết có
`"fused":true` (điều mà truy xuất có từ của giọng nói gửi) xếp ba danh sách
cùng nhau bằng reciprocal-rank fusion (k = 60): kết quả theo từ, kết quả tìm
theo nghĩa (`LAMP_MEMORY_SEMANTIC`, dưới đây) và các dòng có một từ viết hoa của
câu hỏi ("Gull and Lantern"). Mỗi danh sách chỉ giữ những dòng mà tìm theo từ
có thể trả: cùng người, ngày, loại, và không bao giờ là cuộc trò chuyện đang
diễn ra (`not_ids`). Gợi ý của một lượt chỉ gửi `fused` khi có
`LAMP_MEMORY_HITS_MEANING` (dưới đây). Tìm theo nghĩa tắt hay lỗi thì không
thêm gì và lần tìm không bao giờ lỗi.

`LAMP_MEMORY_HITS_MEANING` (#9771; tắt trừ khi đặt đúng `on`; unit lamp-voice
của sản phẩm có đặt cùng `LAMP_MEMORY_TOLD_MEANING` (#9388), chỉ có tác dụng
khi unit đó cũng đặt `LAMP_MEMORY_HITS_TOLD` (hoặc `LAMP_MEMORY_HITS_JOURNAL`) và
`LAMP_MEMORY_HITS_WITHIN_MS=400` (#9933); của voice, chỉ truyền cho worker second): lần tìm của chính
người đã biết trong gợi ý một lượt cũng gửi `"fused":true` và
`"meaning_within_ms":N` (`LAMP_MEMORY_HITS_MEANING_MS`, 20 đến 1.000, ngoài
ra 250). Trí nhớ chờ nhúng câu hỏi tối đa N ms trên một luồng riêng; quá hạn
thì chỉ trả kết quả theo từ và ghi `lamp-memory: hits meaning cut at N ms,
keywords told`. Đặt `LAMP_MEMORY_HITS_WITHIN_MS` lớn hơn N. Lý do:
memory-builder `score-v2/C-MISSES-1209.md`:112-122: 33 trên 87 lần trượt là dòng không chung
từ nào với câu hỏi, và mô hình gọi recall 0 trên 22 câu không tìm thấy như vậy;
khi gộp gợi ý một lượt (art 1208g/h), 62 trên 726 lần tra trong 17 lượt chạy
bị cắt ở `LAMP_MEMORY_HITS_WITHIN_MS=400` của kit, so với p50 ~240 và p90
~390 ms (cùng file, :158). Tắt thì lần
tìm như trước, từng byte. Cái giá là thời gian trước tiếng đầu tiên của mô
hình: ở 1208j (`LAMP_MEMORY_HITS_WITHIN_MS=400`) lần tìm của chính người đó
mất p50 279-288 / p90 332-387 ms khi bật, so với 30-33 / 41-43 ms ở nhánh
không tìm theo nghĩa (+289 đến +346 ms ở p90), và 3 trên 107 câu hỏi corpus
ON (2,8%) bị cắt ở giới hạn nên không kể gì (memory-builder
`score-v2/R6-1208j.md`:25-27). Nhánh ON của kit ban đêm đã chạy nó, nên các số p90 tiếng đầu tiên ON−OFF của mục tiêu đã gồm cái giá này: 1208g (đồng hồ kit) corpus4 +54 ms, corpus5 +357 ms, quá ngưỡng +300 ms (memory-builder `score-v2/NIGHT-REPORT-1209.txt`:49, :53); 1208h (đồng hồ nghe được, `night_report.py`) corpus4 +358 ms, quá ngưỡng, corpus5 +224 ms (`score-v2/HEARD-P90.md`:87-88); corpus5 khớp thời gian trên đồng hồ nghe được +237 ms, hoặc +385 ms với các cặp n≥5 (cùng file, :74-75).

`LAMP_MEMORY_TOLD_MEANING` (#9388; tắt trừ khi đặt đúng `on`; unit lamp-voice
của sản phẩm có đặt; của voice, chỉ truyền cho worker second): khi có
`LAMP_MEMORY_HITS_MEANING`, lần tìm dòng đã kể của chính người đó gửi thêm
`"meant":true`, và lamp-memory đánh dấu `"meant":true` cho mỗi mục mà lần tìm
gộp chỉ tìm thấy theo nghĩa, không theo từ. `remember::journal_told` kể một
dòng không chung từ nào với câu nghe được chỉ khi nó được đánh dấu như vậy:
tối đa 2 dòng (`TOLD_MEANING_MOST`), phía `heard` của dòng, theo thứ tự của
câu trả lời, và chỉ vào chỗ còn trống mà các dòng chung từ để lại dưới giới
hạn 3, kể cả của phòng: dòng chung từ của phòng vẫn giữ những chỗ mà dòng
chung từ của chính người hỏi để lại, như trước, nên dòng được đánh dấu không
bao giờ chiếm chỗ của một dòng chung từ ở phạm vi nào. Cửa sổ ngày, cuộc
trò chuyện đang diễn ra, `private_line` và việc bỏ dòng trùng điều đã giữ vẫn
áp dụng như mọi dòng; lần tìm của phòng không bao giờ gộp, nên dòng của phòng
không bao giờ được đánh dấu. Nó có tác dụng với `LAMP_MEMORY_HITS_TOLD` hoặc
`LAMP_MEMORY_HITS_JOURNAL`, và lưới "không biết" (`remember::dont_know_note`)
cũng nhận các dòng này. Cần lamp-memory cùng bản build: bản cũ hơn từ chối
`meant` (`bad_request`), và giọng nói gửi lại lần tìm một lần nữa không có nó
(`remember::send_with_stem`). Lý do: memory-builder `score-v2/C-MISSES-1208j-partial.md`
R7a: ở nhánh ON 1208j, lần tìm của chính lượt xếp dòng được hỏi ở hạng 1-5 mà
không chung từ trong 17 trên 97 câu hỏi của chủ, và 16 câu không bao giờ được
kể. Phát lại trên các journal đó ở giới hạn 3 kể được dòng được hỏi ở 3 trên 7
lần trượt như vậy, không đẩy ra dòng chung từ nào ở phạm vi nào; trong 4 lần
còn lại, 2 lần đã đầy chỗ và 2 lần có 2 chỗ đánh dấu bị các dòng chỉ tìm theo
nghĩa đứng trước lấy mất. Tắt thì yêu cầu và các dòng
được kể như trước, từng byte.

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory.md](../memory.md).

## Tìm theo nghĩa (#9388, `LAMP_MEMORY_SEMANTIC`)

Tắt trừ khi đặt đúng `on`; unit lamp-memory và lamp-voice của sản phẩm có đặt
(PR bật của #9388). Khi bật, lamp-memory (cần `--memory-days`) tìm các điều
một người đã biết nhờ giữ theo nghĩa, không chỉ theo chữ ("tôi thích món tráng
miệng nào?" tìm ra "I love apple crumble"), bằng mô hình all-MiniLM-L6-v2 chạy
trên đèn. Unit lamp-memory ghi thư mục mô hình mà `models.json` đặt và hai
SHA-256 (#9776); đèn chưa tải mô hình, hoặc tệp không khớp, thì nói ra và tìm
theo chữ như trước. Chỉ của chính người đó, không bao giờ của căn phòng hay của
người khác; quên một điều thì xóa luôn vector của nó. Trong voice, khi `LAMP_MEMORY_RECALL_FUSED`
tắt, `recall` có từ của người đã biết hỏi thêm `semantic`; khi bật (như trong
sản phẩm), kết quả theo nghĩa vào danh sách gộp ở trên và `semantic` không
được hỏi. Gợi ý của một lượt
không hỏi nó (một câu hỏi mất p90 179 ms trên đèn, 30 câu hỏi, lamp-b028, 7/12,
`run-semprobe-b028.log` của kit-semprobe). Tắt thì không có
bảng, không có mô hình, mọi yêu cầu như trước.

`LAMP_MEMORY_SEMANTIC_EXCHANGES` (tắt trừ khi đặt đúng `on`; unit lamp-memory
của sản phẩm có đặt; cần `LAMP_MEMORY_SEMANTIC=on` với backend local): các lượt
trao đổi của người đã biết cũng được lập chỉ mục theo `heard` của chúng (lời của
chính người đó, không bao giờ `said` của đèn), nên "what do I eat for
breakfast" tìm thấy "I have porridge every morning at seven" mà họ chỉ nói ra,
không nhờ giữ. Chỉ vào danh sách theo nghĩa của một recall gộp; `{"op":"semantic"}`
vẫn chỉ trả các điều đã giữ. Vì sản phẩm bật recall gộp (#9771), công tắc này
chạy thật trong sản phẩm. Một lần tìm không bao giờ ghi: vector làm ra được giữ
trong bộ nhớ và ghi cùng lần giữ hay lượt trao đổi kế tiếp. Tắt thì lượt trao
đổi không bao giờ được lập chỉ mục.

`LAMP_MEMORY_FUSED_INTERLEAVE` (tắt trừ khi đặt đúng `on`; unit lamp-memory của
sản phẩm có đặt; cần `LAMP_MEMORY_RECALL_FUSED` và `LAMP_MEMORY_RANK_MATCH_FIRST`,
cả hai đều bật trong sản phẩm, nên công tắc này chạy thật): khi danh sách gộp
của một recall có dòng chỉ tìm theo nghĩa mới thấy, danh sách được xếp theo số
từ khớp và 2 dòng tốt nhất như vậy lên chỗ thứ 2 và thứ 4; chỗ thứ 1 là dòng
chứa nhiều từ được hỏi nhất. Không có dòng như vậy (tìm theo nghĩa tắt, lỗi,
không thấy gì trên 0, hoặc chỉ thấy dòng mà tìm theo từ cũng thấy) thì giữ thứ
tự gộp, kể cả khi chỉ gộp theo một cái tên. Gợi ý có giới hạn của một lượt
không bao giờ bị xếp lại. Quy tắc chỗ 2 và 4 chưa được đo trong tệp nào
được giữ; một hàng corpus bộ nhớ trên code này quyết định có giữ bật hay
không.

Chi tiết: [danh mục tiếng Anh](../switches.md), [memory-days.md](../memory-days.md).

## Bộ nhớ hằng đêm

| Công tắc | Giá trị và mặc định | Người dùng nhận thấy gì |
|---|---|---|
| LAMP_MEMORY_NIGHTLY_SETTLE | Chỉ `on`, cùng với LAMP_MEMORY_NIGHTLY; tắt nếu không đặt; không unit nào đặt. Đối chiếu hằng đêm (#9682, đề xuất chờ First đồng ý; học từ add/update/delete/no-op của mem0): trong cùng lượt gọi hằng đêm, không thêm lượt gọi hay token nào vào giới hạn của đêm, Days `nightly_prepare` (gửi `settle:true`) đưa thêm `similar`: với mỗi bản ghi của ngày, theo từ ngữ của nó (luật truy vấn FTS của tìm kiếm), tối đa 8 fact, dòng hồ sơ và điều đã giữ còn hiệu lực của cùng người đó, chưa có trong `existing`, tổng cộng 32 và 16 KiB (phần còn lại của 64 KiB dành cho các bản ghi); prompt yêu cầu mỗi fact và dòng hồ sơ mới có `settle`: `add`, `update` (id cũ trong `supersedes`, có thể là một điều đã giữ), `retire` (id cũ trong `supersedes`, không ghi gì mới) hoặc `skip` (trùng lặp, bị bỏ). `nightly_apply` (gửi `settle:true`) thay thế như một chỉnh sửa hằng đêm: hàng cũ thành inactive và, với update, được nối bằng `replacements(newer, older)`; retire chỉ làm nó inactive. Update hay retire chỉ đổi một id mà `existing` hoặc `similar` của đêm đó đã đưa cho chính người đó; id khác thì quay về add. Một điều đã giữ (người đó yêu cầu giữ) không bao giờ bị retire, và chỉ được update khi mọi trích dẫn là bản ghi của chính người đó trong job này (không phải của phòng, không phải lời nghe lỏm như dòng của khách); ngược lại quyết định quay về add. Bị ẩn khỏi recall, tìm kiếm và note như mọi hàng bị thay thế; tìm kiếm `history` vẫn liệt kê. Chỉ hàng của chính người đó; không bao giờ của phòng, của scope luật hay của khách; hàng sức khỏe hay tiền bạc chỉ đổi từ lời người đó yêu cầu giữ. Quên nguồn của item mới sẽ xóa nó và không khôi phục gì. Journal đếm `skip` và `retire` trong các lý do. Tắt thì không dòng nào mang `settle` và đêm chạy như trước, từng byte. Cần lamp-memory cùng bản build (bản cũ từ chối trường này) | Qua đêm, khi bạn nói điều gì đã thay đổi, đèn thôi trả lời theo phiên bản cũ. |

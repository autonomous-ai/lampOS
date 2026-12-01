# Phản hồi về một câu trả lời trước đó (#9147)

[English](../feedback-given.md)

`feedback/given` là sự kiện quan sát tùy chọn khi một người sửa lại hoặc yêu cầu
dừng đối với câu trả lời trước đó. Sự kiện chỉ chứa loại phản hồi cố định và
định danh đối tượng được đánh giá, không thêm lời nói vào bus hay hàng đợi phản hồi, không
thêm lưu trữ văn bản hay huấn luyện. Các đường STT, chat, transcript và thread
hiện có giữ nguyên và có thể đã dùng nhà cung cấp đám mây được cấu hình; không
bảo đảm mọi lời sửa lại chỉ nằm trên thiết bị. Việc chấp nhận đầu vào và cách
xử lý sửa lại, dừng hiện có giữ nguyên. Phản hồi thích/không thích từ ứng dụng,
đường nhận từ ứng dụng, bên tiêu thụ Policy và bảng theo dõi đều là công việc
tương lai.

## Bật tính năng

Chỉ giá trị chính xác `LAMP_FEEDBACK_GIVEN=on` mới bật tính năng. Không đặt biến,
chuỗi rỗng, `off`, `ON`, `true` và `1` đều là tắt. Việc phát sự kiện còn cần thư
mục gốc bus do coordinator truyền xuống (`LAMP_BUS=on`), tuyến thứ hai chạy với
vai trò tuyến thoại duy nhất, attention được bật và `LAMP_SIMPLE_CALL=on`.
Coordinator truyền công tắc cho worker của tuyến thứ hai. Khi tắt hoặc thiếu
điều kiện, không tạo publisher, hàng đợi hay luồng worker dành cho phản hồi.
Không thay đổi mặc định sản phẩm hoặc triển khai trong thay đổi này.

Bộ quan sát tuân theo các bước kiểm tra tiếng vọng và chấp nhận đầu vào hiện
có. Trong chế độ simple call, việc chấp nhận **không** xác minh chủ sở hữu hay
người nói: một câu được nhận không chứng minh ai đã nói. `source=voice` chỉ
đường quan sát, không chỉ người đưa ra đánh giá. Bộ quan sát không thêm nhận
diện người nói hoặc chính sách cho căn phòng. Xem [bảng công tắc](../switches.md).

## Hợp đồng truyền trên bus

Định nghĩa nằm trong [msgs/feedback.rs](../../crates/msgs/src/feedback.rs).

| Thuộc tính | Giá trị |
|---|---|
| Kiểu | `lamp_msgs/Feedback` (`Feedback`) |
| Topic | `feedback/given` |
| Phiên bản Declaration | `1` |
| Loại | JSON `Event`, không giữ giá trị cuối, không cam kết chu kỳ hay thời hạn tồn tại |
| Kích thước payload tối đa | 512 byte, kiểm tra trước khi phân tích |
| Trường payload bắt buộc | `kind`, `source`, một `target` có trường phân loại |
| `kind` | `thumbs_up`, `thumbs_down`, `correction`, `stop` |
| `source` | `voice` hoặc `app` |

Producer thoại chỉ phát `correction` và `stop`. Thumbs và nguồn app mới là các
giá trị biểu diễn được, chưa phải endpoint ứng dụng đã triển khai. Mọi enum
dùng `snake_case`; giá trị không biết của kind, source, loại target hay nguồn
action đều bị từ chối. Bộ đọc có kiểu bỏ qua trường bổ sung chưa biết và không
ghi chúng lại khi tuần tự hóa. Vì vậy, giải mã thành công không chứng minh gói
thô từ một peer bất kỳ không chứa thêm lời nói. Lỗi của `from_message()` dùng
thông báo cố định, không lộ dữ liệu đầu vào của bộ phân tích.

`Feedback::check()` cũng kiểm tra target được tạo trực tiếp trong mã.
`Feedback::from_message()` còn yêu cầu đúng topic, kiểu, loại Event và mã hóa
JSON, số thứ tự header dương, boot trong header gồm 16 ký tự hex thường, không
có expiry, thông điệp chưa hết hạn và payload trong giới hạn. Nguồn trong
payload phải khớp chính xác nguồn header sau:

| Nguồn payload | Nguồn header bắt buộc |
|---|---|
| `voice` | `voice` |
| `app` | `app` |

`cloud`, `replay` và nhãn nguồn khác đều bị từ chối. Hai nhãn khớp nhau chỉ xác
nhận hợp đồng dữ liệu, không xác thực tiến trình hay ứng dụng. Phản hồi không
cấp quyền hành động, thay đổi riêng tư, bộ nhớ, xuất dữ liệu hay huấn luyện.

Phiên bản 1 nằm trong `Declaration` của bus. `Header` của từng thông điệp không
chứa phiên bản schema, nên `from_message()` không thể xác minh phiên bản theo
từng thông điệp. Danh mục tùy chọn `feedback_topics()` được đăng ký qua
`declaration_of()`; 17 topic ban đầu của `first_topics()` giữ nguyên. Xem
[danh mục kiểu](../msgs.md) và [hợp đồng bus](../bus.md).

## Định danh đối tượng được đánh giá

Định danh bus của publisher phản hồi tách biệt với đối tượng mà nó đánh giá.
Header hiện có ghi thời điểm quan sát: `at_us` là thời gian đơn điệu khi
phân loại được chấp nhận và đưa vào hàng đợi; `at_unix_ms` được gán khi phát.
Payload không thêm dấu thời gian trùng lặp hay lời sửa lại.

| `target.kind` | Định danh bắt buộc |
|---|---|
| `request` | `coordinator_boot`: đúng 32 ký tự hex thường, không được toàn số 0; `request_id`: số `u64` dương của yêu cầu thoại trước đó đã có câu trả lời |
| `action` | `source`: một trong `actions`, `body_mood`, `body_gaze`, `tasks`, `say`, `control`; `publisher_boot`: đúng 16 ký tự hex thường từ publisher biên nhận gốc; `request_id`: bộ đếm biên nhận/chấp nhận `u64` dương của server đó |

Request dùng `WorkerBoots.coordinator`, không dùng `WorkerBoots.own`, boot của
publisher bus hay UUID boot của kernel. Đây là yêu cầu của câu trả lời đủ điều
kiện trước đó, không phải yêu cầu chứa lời sửa lại hay số đoán `request_id - 1`:

```json
{"kind":"correction","source":"voice","target":{"kind":"request","coordinator_boot":"0123456789abcdef0123456789abcdef","request_id":41}}
```

Ví dụ action sau mô tả producer ứng dụng trong tương lai, chưa phải API nhận
phản hồi có thể sử dụng:

```json
{"kind":"thumbs_down","source":"app","target":{"kind":"action","source":"actions","publisher_boot":"fedcba9876543210","request_id":7}}
```

Bộ đếm biên nhận action và số yêu cầu thoại thuộc hai không gian định danh khác
nhau. Biểu diễn action độc lập với công việc `actions/done` chưa merge ở #9168;
#9147 không cung cấp producer biên nhận, ánh xạ ID lệnh nội bộ hay cầu nối chọn
action trong ứng dụng. Producer tương lai phải nhận đầy đủ target gốc. Boot
của action kế thừa định danh publisher 64 bit không mang tính mật mã của bus;
cả hai loại target đều không phải token xác thực hay ID thiết bị toàn hệ thống.

Các quan sát `Speech`, `VoiceTurn` và `VoiceDecision` hiện có không mang
`coordinator_boot`. Boot của header không thể thay thế nó, nên chưa có cách tự
động nối phản hồi với các sự kiện cũ mà tránh nhầm định danh. Cầu nối tương lai
phải truyền toàn bộ target hoặc bổ sung định danh coordinator rõ ràng. Cùng số
ID nhưng khác loại target, coordinator boot hoặc nguồn/boot publisher action là
đối tượng khác. Bên tiêu thụ có thể loại trùng sự kiện phản hồi bằng header riêng
`(topic, source, boot, seq)`, tách biệt với định danh target.

## Khi nào thoại phát phản hồi

[Bộ quan sát](../../crates/voice/src/feedback.rs) và
[tích hợp tuyến thứ hai](../../crates/voice/src/second_provider.rs) dùng luồng sau:

1. Âm thanh câu trả lời không rỗng thực sự được yêu cầu đang hoạt động đưa vào
   hàng đợi mới tạo ngữ cảnh câu trả lời. Điều này bao gồm câu trả lời của mô
   hình và lời đáp cố định được nói, như xác nhận dừng hoặc lời hỗ trợ khi có
   nguy cơ tự hại (`fixed_words_sent`). Lời sửa lại sau đó nhắm tới yêu cầu của
   lời đáp này, không phải câu trả lời mô hình trước đó. Chỉ có bản chép lời,
   văn bản mô hình hoặc âm thanh chờ thì chưa đủ.
2. Tại `Start` của đầu vào, sau khi xử lý ngắt, chụp lại target câu trả lời trước
   đó trước STT bất đồng bộ. Giữ nguyên target đến khi phân loại cuối; câu trả
   lời đến sau không thể thay thế nó. Mốc thời gian đầu vào phải từ lúc âm thanh
   trả lời đầu tiên được xếp hàng và không muộn hơn 20 giây sau thời điểm kết
   thúc âm thanh đã xếp hàng, tính cả ranh giới. Khi bị ngắt, thời điểm kết thúc
   được cắt ngắn để phần đã xếp hàng nhưng chưa phát không kéo dài cửa sổ.
   `began_us` là `read_completed_at_us` của thông điệp `Audio` đầu tiên: thời
   điểm hoàn tất lần đọc âm thanh đầu vào gốc, không phải lúc âm thanh bắt đầu
   chính xác trong thực tế hay lúc STT hoàn tất muộn.
3. Chỉ phân loại lời STT cuối gốc, trước khi thêm lời được mang từ câu trước
   hoặc lời tổng hợp. Correction nhận tiền tố tiếng Anh trực tiếp, không phân
   biệt hoa thường `No, I meant …` và `That's wrong` (dấu nháy thẳng hoặc cong),
   cho phép `Hey Lamp` ở đầu. Chỉ đọc tối đa 192 byte UTF-8 tại ranh giới ký tự
   và không giữ phần đuôi lời sửa lại. Stop tái sử dụng
   [bộ phân loại dừng hiện có](../../crates/voice/src/spoken_stop.rs), chỉ khi
   bắt đầu trực tiếp bằng `stop`, `enough` hoặc `never mind`, có thể sau
   `Hey Lamp`, với câu đầy đủ tối đa 192 byte và giới hạn sáu từ hiện có; ví dụ
   `Stop`, `Stop telling the story`, `Never mind`. Lời dừng tạm thời được khôi
   phục khi STT cuối rỗng không phải phản hồi. Cụm được trích dẫn ở đầu, phủ định
   hay nhắc đến gián tiếp không phải correction; `I said that's wrong`, `That is
   wrong`, `Don't stop`, `How do I stop the bus?` không khớp các quy tắc tương
   ứng. Đây là bộ nhận cụm từ hẹp, không phải mô hình cảm xúc hay độ đúng.
4. Phát tối đa một quan sát cho mỗi đầu vào hiện tại được chấp nhận, sau kiểm
   tra tiếng vọng và chấp nhận hiện có. Không phát cho câu bị giữ hoặc tiếng
   vọng, đầu vào đã gộp, lượt gõ chữ, chỉ có lời tạm thời, thiếu target, target
   chính nó hoặc yêu cầu đã kết thúc quyền xử lý/bị thay thế. Bản chép lời cuối
   đến muộn không thể gắn sang yêu cầu mới.
   Một câu dừng ngắn bị giữ vẫn có thể kết thúc skill đang chạy khi đèn im
   lặng và nhận lời đáp dừng cố định hiện có; câu đó không phát quan sát phản hồi.
   Nếu kiểm tra tiếng vọng bỏ bớt lời, loại đã phân loại phải vẫn khớp với
   phần lời còn lại; việc bỏ tiếng vọng không thể tạo loại phản hồi mới.

Thay đổi riêng tư camera hoặc microphone được worker quan sát, kể cả thay đổi
thế hệ khi đóng rồi mở lại, và thông báo quên mà bộ quan sát nhận được đều vô
hiệu hóa ngữ cảnh đã lưu, target đang chờ STT và quan sát đang xếp hàng. Dừng
bằng tay không tạo phản hồi bằng lời. Khi authority chuyển sang im lặng, cửa sổ
câu trả lời được cắt ngắn ngay; việc thu hồi yêu cầu từ chối đầu vào cũ. Dấu
`after_stop` của lần dừng bằng tay xóa ngữ cảnh target tại `Start` tiếp theo;
không bảo đảm mọi quan sát đã xếp hàng trước khi dừng bằng tay bị vô hiệu hóa
ngay lập tức. Publisher kiểm tra lại hiệu lực trước khi gửi; việc này không
xóa sự kiện đã phát hay bản ghi thô riêng. Worker khởi động lại không có ngữ
cảnh câu trả lời; coordinator mới có không gian định danh target riêng.

## Giới hạn và việc xác minh còn lại

Mỗi bộ quan sát được bật có một hàng đợi giới hạn 64 mục và một luồng phát bus.
Đường thoại dùng `try_lock` cho cập nhật trạng thái nhỏ và mốc thời gian đầu
vào, cùng `try_send` cho quan sát. Tranh chấp khóa trạng thái bộ quan sát,
hàng đợi đầy/ngắt kết nối hoặc lỗi phát làm bỏ quan sát và tăng bộ đếm nội bộ.
Không đọc được mốc thời gian đầu vào thì bỏ quan sát mà không tăng bộ đếm đó.
Không tạo publisher mỗi lượt, không thử lại có chặn, tìm lịch
sử, gọi mô hình hay mạng mới. Lỗi khởi tạo bus tắt riêng bộ quan sát tùy chọn
trong khi thoại tiếp tục. Bộ quan sát chỉ giữ loại cố định, ngữ cảnh số và định
danh boot, không giữ lời đã nghe.
Nếu bộ quan sát đã bật không thể được gắn vì trạng thái dùng chung của engine
đã được sử dụng, một thông báo chẩn đoán cố định, không chứa nội dung, cho biết
phản hồi bị tắt; thoại tiếp tục. Khi công tắc tắt, không có thông báo gắn này.

Việc giao sự kiện là best effort, không có nhật ký bền vững hay bảo đảm đúng
một lần. Âm thanh được xếp hàng không chứng minh loa đã phát, có người nghe,
câu trả lời đúng hay action thành công. Thiếu sự kiện không có nghĩa là phản
hồi tích cực.

Mục tiêu trên host là **p99 dưới 100 micro giây cho phân loại cộng đưa vào hàng
đợi**. Ngày 2026-12-01, bài đo độ trễ chạy riêng trong bản debug trên Mac 1
(x86_64 macOS, Rust 1.96.0) đo 10.000 lần gọi cho mỗi trạng thái hàng đợi:

| Trạng thái hàng đợi publisher | Lần đầu (µs) | p50 (µs) | p99 (µs) | Lớn nhất (µs) | Bị bỏ |
|---|---:|---:|---:|---:|---:|
| Đọc sau mỗi lần gọi | 98.040 | 1.060 | 1.116 | 98.040 | 0 |
| Bị chậm, bên nhận không đọc | 3.071 | 1.045 | 1.117 | 42.138 | 9.936 |
| Ngắt kết nối | 2.716 | 1.051 | 1.159 | 77.826 | 10.000 |

Ranh giới đo chỉ gồm phân loại và đưa quan sát vào hàng đợi thực của sản phẩm,
với bên nhận trong bộ nhớ do bài đo điều khiển. Không tính chụp target, STT,
chấp nhận đầu vào, giao qua bus, khởi tạo hay phản hồi âm học. Đây là số đo
trên host, không phải trên bo mạch. Chạy
`cargo test -p lamp-voice --lib feedback_classification_and_enqueue_latency -- --ignored --nocapture`
để đo lại; bộ kiểm tra thường bỏ qua bài có khẳng định về thời gian này.

Kiểm tra engine qua bus thật bao phủ phát correction và stop được chấp nhận,
đầu vào gõ chữ hoặc bị giữ (kể cả dừng skill khi đèn im lặng), tiếng vọng toàn
phần và một phần, STT cuối rỗng,
thiếu target, cùng riêng tư/quên trước và trong khi STT chờ. Kiểm tra bộ quan
sát bao phủ ranh giới 20 s kể cả đúng mốc, âm thanh bị cắt, đầu vào muộn/bị
thay thế/đã kết thúc, hàng đợi đầy, ngắt kết nối và khởi tạo khi công tắc tắt.
Đo độ trễ và phân loại nhầm trên thiết bị được cho phép vẫn chưa thực hiện.
Không khẳng định kết quả phần cứng hay độ chính xác âm học. Xem
[quyết định tái sử dụng](../reuse-decisions.md).

## Ghi và xuất dữ liệu

[`lamp-voice-eval export`](../voice-eval.md) đếm các thông điệp `feedback/given`
bị bỏ qua theo đúng tên topic đó trong `left-out.json`, ở
`bus_messages_by_topic["feedback/given"]`. Không xuất payload phản hồi, định
danh header, ID target, trường bổ sung hay tệp phát lại phản hồi.
Danh sách payload bus được phép vẫn chỉ có `humans/faces/tracked` và `voice/state`.

Ghi thô bằng `lamp-bus record` là thao tác cục bộ riêng phải chọn rõ ràng, giữ
header và payload, kể cả trường bổ sung chưa biết do peer gửi. Nó không phải
bộ xuất đã lọc dữ liệu. Replay chung dùng `source=replay` với boot publisher và
số thứ tự mới; target lịch sử trong payload không được đổi sang target mới và
`Feedback::from_message()` từ chối envelope đó trên đường nhận trực tiếp.

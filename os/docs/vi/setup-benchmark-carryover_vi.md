# Chuyển các sửa lỗi kiểm thử thiết lập vào #9013

Nguồn là [mười mục của Mobile](https://github.com/autonomous-ai/physical-ai/pull/9013#issuecomment-7296639011)
tại `ea656385433c429abef175815b2ecca33f861d0e`; nhánh đích bắt đầu ở
`b6c2f2801e37bccf3f6ec100b7d6c237bfe936aa`.
Điểm 60/61 và 56/61 thuộc bản nguồn trên lamp-9adf, không phải kết quả của
bản sửa này. Công việc này không truy cập hay cài đặt lên đèn.

| Mục | Hành vi và giới hạn |
|---|---|
| 1 | `system.info` và mọi `onboarding.step` của luồng v2 có `onboarding_walk_version: 2` cùng sáu ID, chỉ khi luồng bật. Tắt thì giữ nguyên dạng cũ. `asked` chỉ xuất hiện khi âm thanh của câu hỏi hiện tại được bộ phát chấp nhận; xếp hàng hay gắn lượt chưa đủ. |
| 2 | Không hỏi lại bước đã đóng, không thêm số bước vào lời đáp của mô hình. Bộ chạy giữ quyền kết thúc; trạng thái gửi sang worker chứa các bước đã đóng. |
| 3 | Mô hình không được tuyên bố thiết lập xong trước khi kết thúc. Câu báo cập nhật phần mềm chỉ nói việc cập nhật đã xong, không nói “All set!”. |
| 4 | Câu hỏi đầu bị cắt hoặc chưa phát được hỏi lại đầy đủ, kể cả sau khi người dùng nói, trong giới hạn thử lại hiện có. Câu cố định của bộ chạy không bị thay bằng câu khác. |
| 5 | **Cố ý không chuyển lối kết thúc chỉ với tên.** Theo quy tắc của chủ sản phẩm ngày 28 tháng 11, được trưởng nhóm xác nhận lại ngày 1 tháng 12, học khuôn mặt là bắt buộc và không có lối thoát sau hai câu hỏi. Tên vẫn tùy chọn. Cần biên nhận bền vững của Eyes, checkpoint của Voice và toàn bộ câu xác nhận phát xong; không bỏ các chốt người hiện tại, riêng tư, vắng mặt hay bộ mẫu gốc. |
| 6 | #9013 không có bộ nhớ đệm câu xác nhận lưu mặt của mô hình. Câu thành công gắn với biên nhận phải hoàn tất trước khi chuyển bước; câu hỏi tiếp theo không thể bị đổi thành xác nhận cũ. |
| 7 | Câu Call Lamp bị cắt, có khoảng hở hay chưa phát trả lại lượt dự phòng. Thử lại sau một giây, rồi năm giây khi lỗi lặp lại; không kết thúc `not_available`. Giới hạn ba phút được giữ qua khởi động lại, cùng giới hạn đơn điệu trong tiến trình. Hết hạn, đồng hồ không chắc chắn (kể cả giá trị 0 khi bắt đầu) hoặc nguồn thiếu dẫn tới `later`, không phải thành công. Khởi động lại không làm mới một cơ hội có thời điểm không xác định. Ba cửa sổ đã phát đầy đủ nhưng không nhận được lời gọi vẫn kết thúc chưa hoàn tất; một lời gọi sản phẩm hợp lệ là đủ. |
| 8 | Các câu “turn blue” bị nhận sai phần gọi tên trong lần chạy 17 chọn lệnh đổi màu xanh có giới hạn, vẫn phải qua quyền của người/lượt/bước gốc. Phủ định, trích dẫn và câu không phải mệnh lệnh không được ép thành lệnh. |
| 9 | Khi lệnh tạo native ban đầu trả về, yêu cầu còn hiệu lực có thể giữ biên nhận của đúng gói đã cài, sẵn sàng cùng người/luồng/thế hệ gốc. Cắt lời sau mốc đó không xóa biên nhận; kết quả chỉ được quan sát sau khi hủy không đủ chứng cứ. Metadata từ chối của đúng lệnh còn hiệu lực chỉ chọn ví dụ thay thế, không hoàn tất bước hoặc trừ số lần thất bại. Chờ liên kết, phê duyệt hay hàng đợi không phải từ chối. |
| 10 | Câu mở đầu nói Wi-Fi đã xong; câu hướng dẫn chạm giải thích chạm nhẹ và chạm khi đang nói; câu kết cảm ơn, chỉ Store trong app, mời trò chuyện thường xuyên và chúc vui. Năm bản dịch giữ cùng ý nghĩa. |

Biên nhận tạo kỹ năng được giữ sau khi hàm tạo native trả về và đúng gói do
lệnh đó tạo đã được kiểm tra là cài đặt, bật và đủ phụ thuộc, trong khi yêu cầu
gốc vẫn còn hiệu lực. Không suy ra thành công chỉ từ `on: true` hoặc thời điểm
bắt đầu tạo. Nếu hủy trước khi kiểm tra xong, worker không chứng minh được thứ
tự và không chấp nhận biên nhận, kể cả khi việc cài đặt có thể đã thành công
trước đó. Khi công bố, worker kiểm tra lại lệnh/gói gốc đã giữ, trạng thái mong
muốn hiện tại, thế hệ luồng đã lưu bền vững, khuôn mặt đã đăng ký và gói đã cài.
Tạm dừng, riêng tư, mất người, làm lại và thay đổi đăng ký vẫn vô hiệu hóa theo
các chốt hiện có. Các nhánh phê duyệt và tạo kéo dài giữ kiểm tra quyền riêng;
biên nhận này không cấp quyền làm việc mới sau khi hủy và không tồn tại qua
khởi động lại worker.

Lệnh tạo ban đầu bị từ chối vẫn giữ lỗi và lời giải thích. Chỉ dẫn `next` ngay
trong kết quả và ghi chú cho lượt sau chỉ đề nghị “tell me to stand up every
hour”, thay ví dụ nhắc uống nước đã thất bại. Metadata hộp thư có giới hạn là
`{step: make_skill, by: make_skill, example_refused: true, walk_id,
evidence_generation, face_target}`. Chỉ ticket của đúng lệnh tạo ban đầu còn
hiệu lực được gửi qua kiểm tra bằng chứng hiện có. Metadata không có `outcome`
hay `call_key`: bộ chạy lưu `walk_v2_make_refused` và gửi `StateLines.make_refused`
để câu hỏi lại cố định dùng ví dụ thay thế. Lỗi cài đặt native thực sự có thể
độc lập trừ số lần thất bại hiện có; metadata đơn thuần không thể làm vậy.
Chờ phê duyệt, thiếu liên kết, đang xếp hàng hay thành công không chọn ví dụ thay
thế. Mục 5 không đổi: tên hoặc kết quả lưu mặt cũ do mô hình yêu cầu không thể
hoàn tất đăng ký khuôn mặt bắt buộc.

Các sửa lỗi sau review giữ nguyên `Echo::Held` dù câu giống lệnh thử màu
xanh. Chỉ kết quả Stripped còn lời của người mới được dùng ngoại lệ tiếng vọng
riêng của luồng thiết lập, với cùng kiểm tra người và quyền công cụ gốc. Ngoại lệ
cho câu hỏi cố định đọc ghi chú của worker thay vì câu người trực tiếp gõ hoặc
nói. Ghi chú vẫn có thể chứa lời nói gốc trước đó hoặc ngữ cảnh từ app; chuỗi
`Say exactly this` được mang vào đó vẫn có thể cấp ngoại lệ. Việc coi mọi ghi
chú là tin cậy vẫn là một P3 cần xử lý tiếp; sửa đường nhập trực tiếp chưa giải
quyết điểm này.

Thử học mặt lại vẫn cần lời của người. Sau khi toàn bộ câu báo lỗi hiện tại
đã phát (kể cả phát có khoảng hở nhưng đã đủ), “okay”, “sure”, “yes” hoặc
“alright” yêu cầu một lần thử mới. Mốc hoàn tất lần đọc micro đầu tiên trong
chứng cứ thu âm gốc phải sau biên nhận phát; chỉ nhận bản chép lời muộn hơn là
chưa đủ. Coordinator kiểm tra riêng rằng toàn bộ từng khoảng đọc gốc nằm ngoài
lúc phát và phần đuôi tiếng vọng. Câu bị cắt/chưa
phát, biên nhận cũ, từ chối, chốt riêng tư, mất khuôn mặt hoặc khởi động lại
không cấp quyền đó. Sau câu báo lỗi thứ hai đã tạm dừng các lời mời tiếp theo,
biên nhận vẫn phải tuân theo các điều kiện nhận đầu vào hiện tại. Mất khuôn mặt,
chốt riêng tư hoặc mất xác nhận vòng đèn sẵn sàng hủy biên nhận ngay trong lần
poll đó; khôi phục các điều kiện không làm biên nhận sống lại. Yêu cầu thử lại
tường minh mới vẫn dùng được với kiểm tra chứng cứ và đặt lại bộ đếm bền vững
như trước. Im lặng giữ bước chờ và vòng đèn tắt; vẫn có tối đa hai lần
mời báo lỗi đã lưu bền vững, và phải hủy lần cũ trước khi bắt đầu lần mới.
Builder thứ nhất xác nhận các quyết định chỉ thử lại theo lời người lúc
[13:43](https://github.com/autonomous-ai/physical-ai/pull/9013#issuecomment-7270897055)
và [16:20](https://github.com/autonomous-ai/physical-ai/pull/9013#issuecomment-7274007721)
ngày 30 tháng 11 thay thế đề xuất tự thử lại trước đó.

Lệnh xóa mặt từ app đã xác thực nay dùng bộ ghi xóa typed của Eyes mà không
cần mặt hiện diện mới hoặc quyền camera. Chỉ báo thành công sau khi xóa bền
vững trạng thái v2, danh tính trong v1 gốc và các bản ghi lưu riêng có thể đọc;
lỗi giữ nghĩa vụ xóa ở trạng thái chờ và không sẵn sàng. Voice vẫn giữ kiểm tra
chứng cứ của đường xóa typed. Các bản sao thử nghiệm bên ngoài và metadata gốc
không thể tự xác định chủ thể vẫn cần quy trình xóa của người giữ đèn.
Voice nay đối soát target setup đã lưu với kho danh tính Eyes qua kết nối đã
xác thực, kể cả setup ẩn danh và khi camera đóng, rồi xóa bền vững chủ sở hữu,
tên bắt nguồn từ khuôn mặt, target, biên nhận và checkpoint, đồng thời tạm dừng
setup. Chu kỳ bảo trì 10 giây và hạn socket 500 ms độc lập với xác nhận của app.
Marker tạm ràng buộc phục hồi sau sự cố với đúng các phiên bản setup; xung đột
lưu trữ vẫn giữ chốt. Tên, timeout và thông báo mailbox cũ không phải chứng cứ.
Redo đã xác nhận tạo bền vững trạng thái checkpoint mới không chứa danh tính
trước khi nhận tên mới; khởi động lại không được áp dụng việc xóa cũ lên setup
mới đó. Mỗi tiến trình trả lời làm mới bộ đệm chủ sở hữu chỉ đọc của riêng mình.
Setup v2 đã ràng buộc cần kết quả hiện diện đúng target qua kết nối đã xác thực
và checkpoint khớp. Setup cũ chưa ràng buộc, kể cả thiếu checkpoint hoặc còn
checkpoint cũ, chỉ dùng danh sách tên để kiểm tra hiện diện; không ghi setup
hay chứng minh việc xóa. Bên dùng danh tính từ khuôn mặt giữ tên và ID ổn định
trong cùng một bản chụp. ID v2 chưa quan sát được hoặc xung đột, cũng như trạng
thái chủ sở hữu chưa rõ, không được cho phép gửi tệp đính kèm theo nhánh ẩn danh.
Danh tính từ tên nhập độc lập giữ nguyên quy tắc. Nhánh cũ chưa ràng buộc vẫn
không phân biệt được việc xóa rồi dùng lại cùng tên giữa hai lần kiểm tra.
Luồng nền hiện có kiểm tra hiện diện trước: RPC đã xác thực có hạn 500 ms,
RPC danh sách cũ có hạn 3 giây, sau đó tối đa hai truy vấn danh sách phụ hiện
có, mỗi truy vấn 3 giây, rồi nghỉ 10 giây. Chỉ tính socket, chu kỳ có thể tới
16,5 giây với setup đã ràng buộc hoặc 19 giây với setup chưa ràng buộc; thời
gian treo của hệ thống tệp không có giới hạn thời gian thực. Luồng trả lời chỉ
đọc bộ nhớ. Kiểm tra cuối của bên ghi mailbox dùng chung khóa với việc dọn
dữ liệu. Bên tạo liên kết/đổi tên chủ sở hữu chụp đúng setup ban đầu
trước khi xử lý; thông báo tên đến muộn không được gắn vào target hoặc biên
nhận của setup sau.
Việc dọn dữ liệu giữ nguyên các dòng đã ràng buộc rõ với target khác dù tên
trùng nhau; mọi dòng danh tính chưa ràng buộc (kể cả tên cũ hoặc dòng chỉ có
biên nhận), hay dòng sai định dạng, vẫn giữ chốt dọn dữ liệu. Tên hiện tại khác
hoặc setup ẩn danh không chứng minh dòng cũ thuộc người khác.
Phục hồi marker đang chờ lặp lại việc dọn có ràng buộc danh tính
và từ chối bên ghi đến muộn trước khi thay thế progress.
Lỗi truy vấn được thử lại theo chu kỳ bảo trì. Lỗi dọn dữ liệu, kích hoạt setup
mới hoặc xác nhận cuối giữ chốt setup cho đến khi Voice khởi động lại. Khởi
động lại thử phục hồi nhưng không bỏ qua xung đột lưu trữ còn tồn tại.
Việc chờ khóa mailbox có ngân sách 500 ms. Hết hạn thì từ chối thao tác,
không ghi thêm khi chưa giữ khóa. Thời gian treo khi mở hoặc fsync tệp nằm
ngoài ngân sách chờ khóa này và không chạy trên vòng lặp tương tác.
**Vẫn chặn bật sản phẩm cho đến khi bản sửa riêng này có hai lượt đọc đúng
commit về riêng tư.** Chốt kiểm tra biên nhận hiện tại vẫn giữ nguyên. Bộ kit chạy trên đèn,
áp dụng drop-in tạm thời dưới `/run` và gỡ chúng khi khôi phục. Nếu đồng hồ
thực nhảy tới trước, Call Lamp có thể kết thúc sớm là `later`, không phải
thành công.

Phạm vi xóa khuôn mặt không gồm kho ảnh chưa được xác nhận từ trước thử
nghiệm, mẫu giọng nói độc lập của chủ sở hữu hoặc các bản sao thử nghiệm bên
ngoài. Các dữ liệu đó vẫn thuộc quy trình xóa rộng hơn đã được duyệt. Phải
hoàn tất nghĩa vụ xóa v2 đang chờ trước khi quay lui: bộ đọc cũ không kiểm tra
nhật ký xóa này. Nếu setup cũ ghi chủ sở hữu khi marker đã xóa cuối cùng vẫn
được giữ, bật lại v2 sẽ giữ chốt do xung đột setup với marker sau mỗi lần khởi
động lại. Không xóa marker hay khôi phục danh tính đã xóa để bỏ qua chốt; giữ
v2 tắt cho đến khi có quy trình phục hồi xung đột được duyệt rõ ràng.

Xác minh gắn với từng commit đã thử. [Bản ghi EVAL của PR](https://github.com/autonomous-ai/physical-ai/pull/9013)
ghi chính xác lệnh chạy, số đạt/thất bại, manifest mã nguồn và trạng thái CI
hiện tại. Kiểm thử mã nguồn đơn thuần không chứng minh một lần chạy trên đèn.

Các kiểm tra thêm trên đường tương tác chỉ dùng trạng thái bộ nhớ có giới hạn,
không đọc tệp hay chờ mạng theo từng đoạn lời đáp. Mục tiêu host p95 dưới 1 ms
cho bộ lọc lời đáp và ghi nhận phát câu hỏi. Phép đo lời đáp tính chung bộ lọc
bước đã đóng và nhận dạng lệnh thử màu xanh, lần đầu và 1.000 mẫu host debug.
Không đo I/O của công cụ native hay phụ thuộc chậm; kiểm tra biên nhận nằm ở
worker công cụ, ngoài đường lọc từng đoạn lời nói. Cloud giữ chu kỳ đọc một giây.
Kiểm thử host không chứng minh độ trễ âm thanh, hiển thị app, ARM64 hay chất
lượng nhận mặt. Lệnh chạy, kết quả và SHA-256 được ghi trong EVAL sau xác minh.
Giữ draft, mặc định tắt, không merge và không đưa lên train.

[Bản tiếng Anh và ánh xạ kiểm thử](../setup-benchmark-carryover.md)

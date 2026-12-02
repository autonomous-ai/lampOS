# Think slow: giao việc cho agent từ bộ công cụ phát triển

Kiểm chứng cục bộ ngày 2 tháng 12 năm 2026; chưa đo trên đèn hay mô hình thật.

Đăng ký `think/slow/events` **trước** khi gọi `think/slow` với
`{"task":"Kiểm tra thời tiết ngày mai"}`. Lỗi nhận việc dùng thông điệp
`serviceCallFailure` của cầu nối. Phản hồi nhận việc thành công là
`{"task_id":"42","store":"<mã kho 32 ký tự hex>"}`. Đối chiếu **cả hai**
trường trên mỗi sự kiện; số việc có thể lặp lại khi tạo lại kho. Kênh được công
bố từ lúc khởi động, không phát lại sự kiện cho người đăng ký muộn.

Trạng thái: `queued`, `starting`, `working`, `finished`, `failed`, `stopped`,
`needs_input`, `unknown`; luôn có `completion:"unverified"`. Chỉ `finished`
có `answer` và `untrusted:true`: lời agent báo cáo, chưa chứng minh độc lập
công việc thành công. Câu trả lời bỏ khoảng trắng đầu/cuối, tối đa 4096 byte
UTF-8, không cắt giữa ký tự. Sự kiện `working` có thể chứa `step` đã che nội
dung; bản này chưa có lời của đối số/kết quả công cụ. Socket bước đầy đủ chỉ
làm sau think fast và vòng đời sản phẩm (#9419), nếu kịp trước trưa 3 tháng 12.

Cầu nối dùng `status` trên `/run/lampos-tasks/request.sock`, rồi `prepare` và
`confirm` có kiểm tra phiên/kho/phiên bản trên `voice.sock`, luôn đích `lamp`.
Tasks chọn Hermes/OpenClaw đã cài. Cả hai chạy bằng người dùng `lampos`.
`--run` đổi gốc socket cho kiểm thử. Không thêm socket slow, không đọc khóa,
không thêm thao tác Tasks hoặc đổi dữ liệu bus `tasks/step` và `tasks/status`.

Cầu nối gửi `no_news:true` khi prepare việc mới (TEAM-2, #9419). Tasks lưu
lựa chọn trình bày bất biến này và trả lại trong metadata của list/get_task.
Voice bỏ qua lời báo tự phát khi vào phiên, kiểm tra khởi chạy, thất bại,
hoàn tất và tiến độ: chương trình quyết định có nói kết quả hay không và lúc
nào nói. Yêu cầu thông thường không có cờ (mặc định false) vẫn báo tin như cũ.
Câu trả lời đã lưu, sự kiện cầu nối, đọc theo yêu cầu, thực thi và dọn dẹp
không đổi; cờ không hủy việc hay chứng nhận chương trình đã nói thành công.
Cờ còn sau khi Tasks khởi động lại hoặc chương trình ngắt kết nối; không tự
chuyển sang lời báo sản phẩm. Việc cũ thiếu cờ không được phân loại lại.
Bridge mới vẫn có thể chạy với sản phẩm cũ. Chỉ phản hồi parser chính xác
`bad_request` với lời `Send one bounded JSON object with recognized fields.`
cho phép gửi lại một lần, bỏ `no_news` nhưng giữ guard/request ID. Parser từ
chối trước khi chuyển việc cho task owner. Bridge ghi log rằng lời báo sản phẩm
có thể lặp. Không thử lại lần gửi kiểu cũ, kể cả conflict hoặc mất phản hồi;
lỗi khác hay kết quả chưa chắc chắn không cho phép bỏ cờ. Vẫn cần Tasks và
Voice mới để chặn lời báo lặp.

Đọc `get_task`, quan sát mới nhất bằng `get_observation`, rồi `get_task` lần
nữa. Kho, việc, mã quan sát và digest phải khớp; quan sát mới nhất và trạng
thái chuyển giao không được đổi. Agent làm tiếp sẽ chặn câu trả lời idle cũ.
Failed/stopped/needs-input không trở thành câu trả lời finished. Thiếu bằng
chứng thì không đoán từ lời bước trên bus.

Ngoài một lần gửi tương thích parser cũ nói trên, chỉ thử lại lỗi xung đột
phiên bản rõ ràng, tối đa ba lần mỗi giai đoạn. Mất
phản hồi prepare thì báo lỗi, không gửi lại. Mất/phản hồi confirm sai định
dạng thì lỗi ghi đúng kho/việc và vẫn theo dõi vì việc có thể đã bắt đầu.
Không tự gửi lại khi lỗi mạng hoặc `unknown`.

Khi Tasks báo chuyển giao chưa chắc chắn với `code:"start_checking"`, Tasks
vẫn đang kiểm tra lần khởi chạy ban đầu. Cầu nối báo `starting` và tiếp tục
theo dõi trong cùng giới hạn 30 phút để nhận câu trả lời sau khi phục hồi.
Không gửi lại việc. Các mã chuyển giao chưa chắc chắn khác kết thúc theo dõi
với `unknown`.

Giới hạn: yêu cầu không rỗng, tối đa 3000 byte UTF-8, chỉ cho tab/xuống dòng
trong ký tự điều khiển; từ chối trường thừa. Tối đa 16 việc đang theo dõi,
không hàng đợi. Mỗi lần gọi socket có hạn 2 giây. Kiểm tra mỗi giây và khi
Tasks báo trạng thái; ba vòng đọc lỗi liên tiếp hoặc 30 phút thì báo unknown
và ngừng theo dõi, không hủy agent. Luồng bus dùng bộ đệm có giới hạn; khi
còn theo dõi, đọc lại quan sát mới nhất giúp phục hồi sự kiện bị lỡ.

Ngắt kết nối người gọi không hủy việc đã xác nhận hay bộ theo dõi. Dừng cầu
nối dọn bộ theo dõi và đăng ký bus, không hủy việc bền vững. Kết nối lại không
khôi phục bộ theo dõi hay phát lại sự kiện. Chế độ phát triển quản lý listener;
đèn khách hàng bình thường không bật kit.

Với Tasks đã cập nhật, cờ không thêm I/O, chờ, polling hay worker; Voice dùng
metadata đã đọc và bỏ qua các lần đọc kết quả không cần thiết. Đường tương
thích parser cũ thêm một lần trao đổi prepare, với hạn chót 2 s hiện có. Mục tiêu nhận việc khi đã khởi động:
dưới 250 ms từ yêu cầu WebSocket đến
phản hồi xác nhận bền vững; thời gian agent tách riêng. Kiểm thử máy chủ dùng
socket Tasks giả cục bộ, đo lần đầu/lặp lại và đường WebSocket, kiểm tra đổi
kho, xung đột, mất xác nhận, câu trả lời cũ, giới hạn, ngắt kết nối, quá tải,
dừng dịch vụ. Không dùng khóa thật, mạng ngoài, mô hình hay đèn. Vẫn cần lượt
được phép trên đèn: lần đầu/lặp lại, thời gian đến câu trả lời, phụ thuộc chậm
và nhận lời nói bình thường khi có tải.

Tái sử dụng giao thức Voice/Tasks hiện hành, mã bền vững và đọc quan sát chính
xác; không thêm bộ điều phối việc. SDK máy tính cũ và runtime V1 không phải
phụ thuộc. Tokio, serde, lamp-bus đã khóa phiên bản cung cấp truyền tải có
giới hạn; cầu nối không sở hữu agent hay viết lại trạng thái của nó.

# Dịch vụ camera và suy luận

Bảng ghi dịch vụ, tên kiểu dưới `pai_msgs/`, đơn vị và người dùng do
nhân hệ điều hành xác nhận, cùng nội dung JSON của yêu cầu.

| Dịch vụ | Kiểu | Bên gọi | Nội dung |
|---|---|---|---|
| eyes/who | EyesWho | pai-voice.service chạy bằng root | `{"who":true}` |
| eyes/permit | EyesPermit | pai-voice.service chạy bằng root | `{"camera":true}`, `{"camera":false}` hoặc `{"allowed":false,"close_receipt":7}` |
| npu/app | NpuApp | pai-control.service chạy bằng pai | `{"op":"status"}`, `{"op":"pose","client":"app"}` với JPEG đính kèm, hoặc `{"op":"pose","client":"app","image":REF}` |
| npu/look | NpuLook | pai-eyes.service chạy bằng pai | dòng `faces`, `mesh` hoặc `print` của một lần nhìn, dòng `gaze` hoặc `gaze_mesh` của hướng nhìn, hoặc dòng `palm` hoặc `hand` của bàn tay, với các byte đính kèm, hoặc `{"op":"faces","image":REF}` |
| npu/asd | NpuAsd | pai-eyes.service chạy bằng pai | dòng `asd_visual` hoặc `asd_audio` của Light-ASD với các byte đính kèm |
| npu/body | NpuBody | pai-eyes.service chạy bằng pai | `pose`, ảnh 192×192 đính kèm |

Khi bật bus của mắt, dịch vụ riêng who chạy cùng socket nhận diện. Nếu
camera còn quyền và kết quả dưới ba giây, chỉ bên gọi nhận who và likeness.
Nếu không, câu trả lời là `{"who":null}`. Biên nhận công khai không chứa
danh tính. Ghi danh, liệt kê và xóa vẫn qua socket. Quyền mở camera dùng
chung hạn 1,5 giây với `voice/camera_permit`. Dùng call_id mới mỗi lần gia hạn, chỉ dùng
lại khi thử lại cùng yêu cầu. Quyền cũ đến muộn không thể mở lại camera
sau lệnh đóng mới hơn. Chấp nhận yêu cầu biên nhận chỉ đưa vào hàng đợi.
Đợi thông báo camera đã đóng để xác nhận.

`npu/app`, `npu/look`, `npu/asd` và `npu/body` là các lệnh gọi riêng
(bus.md, "Private calls"): yêu cầu chỉ đến pai-npu và câu trả lời chỉ
đến bên gọi, bên gọi chỉ nhận nó từ `pai-npu.service` chạy bằng `pai`.
`pose` của pai-control đính kèm JPEG của ứng dụng, các yêu cầu của mắt
đính kèm ảnh, ảnh cắt, khuôn mặt đã căn, một giây ảnh cắt hoặc MFCC, hoặc
đầu vào thân người, và các tensor trả về cũng đính kèm (bus.md,
"Attachments"). pai-npu không có socket riêng (#10152). Phần thân của mỗi
câu trả lời là câu trả lời của pai-npu: `ok` là true, hoặc false kèm
`code`. Các lệnh gọi có
tên riêng: các bản đã phát hành phục vụ `npu/infer` và `npu/faces` công
khai (#10823), và bus từ chối máy chủ công khai trên một lệnh gọi đã được
đặt riêng, nên một `npu/infer` hay `npu/faces` riêng sẽ khiến pai-npu của
bản đã phát hành không khởi động được sau khi quay lại bản cũ
(lamp-9e5f, 17/12). Bản này
không phục vụ hai tên đó; các yêu cầu theo tham chiếu được hỏi trên
`npu/app` và `npu/look`. pai-npu khai báo từng lệnh gọi riêng: lệnh nào
bị bus từ chối thì được báo, thử lại mỗi 10 giây, và các lệnh khác vẫn
phục vụ.

Khi NPU hoạt động, ví dụ REF là
`{"topic":"camera/image","boot":"0123456789abcdef","seq":42}`. Lấy cả ba
trường từ cùng một tiêu đề còn hạn. Mắt thêm mã sha256 của JPEG dạng hex
chữ thường vào ImageRef. NPU có quyền chỉ đọc thư mục camera và chỉ đọc
tệp cố định camera.jpg. Thiếu mã, đổi tệp, số thứ tự cũ hoặc camera đã
đóng đều cần tham chiếu mới. Yêu cầu đã tham chiếu một khung hình thì
không được gửi kèm đường dẫn tệp, dữ liệu ảnh hay ảnh cắt. Giới hạn riêng
tư và nhiệt độ vẫn áp dụng. Pose trả lời như `npu.md` mô tả, `ok` là true
hoặc false kèm mã của nó. Một `faces` theo tham chiếu chỉ chạy khi bộ
phát hiện mặt đang được phục vụ, và trả `ok` true cùng score và x, y,
width, height của mỗi khung trên ảnh 320 × 256 của bộ phát hiện.

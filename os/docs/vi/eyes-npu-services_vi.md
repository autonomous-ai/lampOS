# Dịch vụ camera và suy luận

Các socket vẫn hoạt động. Ứng dụng không tự đổi kênh. Bảng ghi dịch vụ,
tên kiểu dưới `lamp_msgs/`, đơn vị và người dùng do nhân hệ điều hành
xác nhận, cùng nội dung JSON của yêu cầu.

| Dịch vụ | Kiểu | Bên gọi | Nội dung |
|---|---|---|---|
| eyes/who | EyesWho | lamp-voice.service chạy bằng root | `{"who":true}` |
| eyes/permit | EyesPermit | lamp-voice.service chạy bằng root | `{"camera":true}`, `{"camera":false}` hoặc `{"allowed":false,"close_receipt":7}` |
| npu/infer | NpuInfer | lamp-control.service chạy bằng lampos | `{"op":"status"}` hoặc `{"op":"pose","client":"app","image":REF}` |
| npu/faces | NpuFaces | lamp-eyes.service chạy bằng lampos | `{"op":"faces","image":REF}` |

Khi bật bus của mắt, dịch vụ riêng who chạy cùng socket nhận diện. Nếu
camera còn quyền và kết quả dưới ba giây, chỉ bên gọi nhận who và likeness.
Nếu không, câu trả lời là `{"who":null}`. Biên nhận công khai không chứa
danh tính. Ghi danh, liệt kê và xóa vẫn qua socket. Quyền mở camera dùng
chung hạn 1,5 giây với `voice/camera_permit`. Dùng call_id mới mỗi lần gia hạn, chỉ dùng
lại khi thử lại cùng yêu cầu. Quyền cũ đến muộn không thể mở lại camera
sau lệnh đóng mới hơn. Chấp nhận yêu cầu biên nhận chỉ đưa vào hàng đợi.
Đợi thông báo camera đã đóng để xác nhận.

Khi NPU hoạt động, ví dụ REF là
`{"topic":"camera/image","boot":"0123456789abcdef","seq":42}`. Lấy cả ba
trường từ cùng một tiêu đề còn hạn. Mắt thêm mã sha256 của JPEG dạng hex
chữ thường vào ImageRef. NPU có quyền chỉ đọc thư mục camera và chỉ đọc
tệp cố định camera.jpg. Thiếu mã, đổi tệp, số thứ tự cũ hoặc camera đã
đóng đều cần tham chiếu mới. Yêu cầu không được gửi đường dẫn, dữ liệu
ảnh hay ảnh cắt. Giới hạn riêng tư và nhiệt độ vẫn áp dụng. Pose trả kết
quả như socket. Faces chỉ chạy cùng socket phát hiện mặt, trả score và
x, y, width, height của mỗi khung trên ảnh 320 × 256. Tensor thô, lưới,
đặc trưng nhận diện và âm thanh vẫn qua socket.

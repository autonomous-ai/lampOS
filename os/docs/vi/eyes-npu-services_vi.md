# Dịch vụ camera và suy luận

Socket who của mắt đã bỏ: bên gọi hỏi `eyes/who` và `eyes/known` (#10152).
Bảng ghi dịch vụ, tên kiểu dưới `pai_msgs/`, đơn vị và người dùng do
nhân hệ điều hành xác nhận, cùng nội dung JSON của yêu cầu.

| Dịch vụ | Kiểu | Bên gọi | Nội dung |
|---|---|---|---|
| eyes/who | EyesWho | pai-voice.service chạy bằng root; pai-cloud, pai-skills và pai-bridge chạy bằng pai; root gõ tay | mọi câu hỏi trước đây là một dòng của socket who, mỗi câu chỉ từ phần được hỏi nó |
| eyes/known | EyesKnown | pai-voice.service chạy bằng root; pai-skills chạy bằng pai; root gõ tay | chỉ `{"known_wait":REV}` |
| eyes/photo | EyesPhoto | pai-cloud.service chạy bằng pai | `{"part":{"at":N,"of":TOTAL,"data":BASE64}}`, `{"remember":NAME}` hoặc `{"cancel":true}` (eyes.md, "A face from a photo") |
| eyes/permit | EyesPermit | pai-voice.service chạy bằng root | `{"camera":true}`, `{"camera":false}` hoặc `{"allowed":false,"close_receipt":7}` |
| npu/app | NpuApp | pai-control.service chạy bằng pai | `{"op":"status"}`, `{"op":"pose","client":"app"}` với JPEG đính kèm, hoặc `{"op":"pose","client":"app","image":REF}` |
| npu/faces | NpuFaces | pai-eyes.service chạy bằng pai | `{"op":"faces","image":REF}` |

Khi bật bus của mắt, dịch vụ riêng who chạy cùng socket nhận diện và trả
lời mọi yêu cầu socket trả lời, mỗi yêu cầu chỉ từ phần được hỏi nó
(eyes.md, "Who is asked on the bus"); việc chờ biết ai quen có dịch vụ
riêng, eyes/known, nên yêu cầu của một phần không phải xếp sau lượt chờ
của chính nó, và bên đọc chỉ biết mắt đã dừng khi lượt chờ quá hạn 1,5 giây. Nếu
camera còn quyền và kết quả dưới ba giây, chỉ bên gọi nhận who và likeness.
Nếu không, câu trả lời là `{"who":null}`. Biên nhận công khai không chứa
danh tính. Quyền mở camera dùng
chung hạn 1,5 giây với `voice/camera_permit`. Dùng call_id mới mỗi lần gia hạn, chỉ dùng
lại khi thử lại cùng yêu cầu. Quyền cũ đến muộn không thể mở lại camera
sau lệnh đóng mới hơn. Chấp nhận yêu cầu biên nhận chỉ đưa vào hàng đợi.
Đợi thông báo camera đã đóng để xác nhận.

`npu/app` là lệnh gọi riêng (bus.md, "Private calls"): yêu cầu chỉ đến
pai-npu và câu trả lời chỉ đến bên gọi, bên gọi chỉ nhận nó từ
`pai-npu.service` chạy bằng `pai`. `pose` của pai-control đính kèm JPEG
của ứng dụng (bus.md, "Attachments"); pai-npu không có socket cho nó
(#10152). Lệnh gọi có tên riêng: các bản đã phát hành phục vụ
`npu/infer` công khai (#10823), và bus từ chối máy chủ công khai trên
một lệnh gọi đã được đặt riêng, nên một `npu/infer` riêng sẽ khiến
pai-npu của bản đã phát hành không khởi động được sau khi quay lại bản
cũ. Bản này không phục vụ `npu/infer`; `pose` theo tham chiếu được hỏi
trên `npu/app`.

Khi NPU hoạt động, ví dụ REF là
`{"topic":"camera/image","boot":"0123456789abcdef","seq":42}`. Lấy cả ba
trường từ cùng một tiêu đề còn hạn. Mắt thêm mã sha256 của JPEG dạng hex
chữ thường vào ImageRef. NPU có quyền chỉ đọc thư mục camera và chỉ đọc
tệp cố định camera.jpg. Thiếu mã, đổi tệp, số thứ tự cũ hoặc camera đã
đóng đều cần tham chiếu mới. Yêu cầu đã tham chiếu một khung hình thì
không được gửi kèm đường dẫn tệp, dữ liệu ảnh hay ảnh cắt. Giới hạn riêng
tư và nhiệt độ vẫn áp dụng. Pose trả lời như `npu.md` mô tả, `ok` là true
hoặc false kèm mã của nó. Faces chỉ chạy cùng socket phát hiện mặt, trả score và
x, y, width, height của mỗi khung trên ảnh 320 × 256. Tensor thô, lưới,
đặc trưng nhận diện và âm thanh vẫn qua socket.

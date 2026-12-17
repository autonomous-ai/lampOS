# Chuyển động của Reachy Mini

Hồ sơ Reachy Mini đặt `program` trong bảng `[body]` thành
`/opt/pai/robots/reachy-mini/body/main.py`. Chạy chương trình thay cho
tiến trình điều khiển qua cổng nối tiếp. Dùng Python 3.11 trở lên với
NumPy, SciPy và `reachy-mini==1.16.0`. Đặt `pai-bus`
trong PATH của dịch vụ. Cần có trình nền Pollen trên máy, quyền truy cập
bus của người dùng pai và thư mục `/run/pai-body`. Dùng dịch vụ
kiểu simple, khởi động lại khi lỗi và tắt watchdog. Dịch vụ cài đặt quản lý
việc bàn giao camera và âm thanh. Chương trình chỉ điều khiển chuyển động.

| Đầu vào | Phản ứng |
| --- | --- |
| `voice/state` | Cúi nhẹ khi nghe, nghiêng đầu khi suy nghĩ, nhấn nhịp khi nói. Nghỉ sau 2,5 giây không có trạng thái mới. |
| `name/heard` | Ngẩng đầu và nâng hai ăng-ten trong 450 ms. |
| `humans/faces/tracked` | Bám theo một mã tạm thời, ban đầu chọn khuôn mặt lớn nhất đủ tin cậy. Trở về giữa sau 1,2 giây mất dấu. |
| `mood/state` | Điều chỉnh biên độ theo năng lượng. Khi nhận trạng thái ngủ, ngắt cử chỉ và trở về tư thế nghỉ. |
| `/run/pai-body/mood.sock` | Nhận tên cử chỉ từ kỹ năng và SDK, ví dụ `{"gesture":"nod"}`. Báo began, over hoặc dropped trên `body/gesture`. |

Bốn tiến trình `pai-bus tap` nhận tin ngay cả khi robot đang chuyển động.
Không cần bật cầu nối cho nhà phát triển. Body kiểm tra định dạng tên cử chỉ.
Tải trước [các bản ghi của Pollen](https://huggingface.co/datasets/pollen-robotics/reachy-mini-emotions-library)
vào bộ nhớ đệm Hugging Face của tài khoản dịch vụ. Khi thiếu dữ liệu, các tư
thế thông thường và cử chỉ `nod` của `pai hello` vẫn hoạt động. Khi không có
thư viện, đầu cúi bốn độ rồi trở về, mỗi chiều mất 0,35 giây. Không dùng
cử chỉ thay thế nếu bản ghi bị từ chối. Robot bỏ qua yêu cầu khi bận, khi không tìm
thấy tên hoặc khi tốc độ vượt 800°/giây theo phép đo của v1 với cửa sổ 20 ms.
Với bản ghi, robot chuyển đến tư thế đầu trong 0,8 giây rồi thực hiện cử chỉ không phát
âm thanh. Thời gian nội suy tư thế thông thường tối thiểu 100 ms. Cần kiểm
tra hướng chuyển động, khoảng trống và độ trễ trên thiết bị trước khi triển khai.

Chạy [các lệnh kiểm thử](README.md#test-from-the-repository-root) từ thư mục
gốc với môi trường ảo Python 3.11 trở lên. Kiểm thử dùng bộ điều khiển mô
phỏng và bus tạm. Khi thiếu `pai-bus`, kiểm thử tích hợp sẽ bị bỏ qua.

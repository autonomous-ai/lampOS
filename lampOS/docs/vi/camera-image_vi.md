# camera/image và Connect SDK

Khi bật **Connect SDK** trong ứng dụng, Eyes đọc cùng cờ chế độ nhà phát triển
qua `lamp_msgs::kit` (#9438) và xuất `camera/image` (#9511). Biến môi trường
`LAMP_EYES_CAMERA_IMAGE=on` vẫn là lựa chọn bật rõ ràng cho thử nghiệm ngoài
thiết bị; chỉ cần một trong hai lựa chọn bật. `LAMP_BUS=on` vẫn bắt buộc.
Cờ thiếu, không hợp lệ hoặc không đáng tin cậy được coi là tắt.

Eyes kiểm tra lựa chọn mỗi 250 ms trong vòng lặp hiện có, không cần khởi động
lại hay thêm luồng. Khi tắt cả hai lựa chọn, tệp ảnh bị xóa; nếu xóa thất bại,
Eyes thử lại ở mỗi vòng lặp. Thông báo cuối có thể còn trên bus đến khi hết
hạn 2 giây, nhưng tệp ảnh được xóa. Cờ và quyền camera được kiểm tra lại trước
khi ghi, đổi tên và phát thông báo. Bật Connect SDK không vượt qua chế độ riêng
tư hoặc quyền camera. Lỗi khởi tạo bus được thử lại tối đa 4 lần mỗi giây.

Ảnh JPEG mới nhất được ghi nguyên dạng vào `/run/lampos-eyes/camera.jpg`,
quyền 0640, tối đa 4 lần mỗi giây, bằng cách ghi tệp tạm rồi đổi tên nguyên tử.
Thông báo chứa đường dẫn, kích thước, định dạng và thời điểm chụp. `camera/jpeg`
của bridge vẫn đọc tệp sight độc lập, không cần chủ đề metadata này.

Mục tiêu thiết kế: khi camera đã tạo ảnh, phát ảnh đầu tiên trong 500 ms sau
khi bật; dọn tệp sau khi tắt tại lần kiểm tra 250 ms kế tiếp nếu xóa thành công.
Vòng lặp camera hoặc suy luận bị chặn có thể làm chậm các mốc này. Đây chưa phải
số đo trên thiết bị. Kiểm thử cục bộ không xác nhận độ trễ hoặc hành vi camera
thực tế. Chi tiết và bằng chứng: [Eyes](../eyes.md).

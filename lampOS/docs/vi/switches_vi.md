# Các công tắc

## Công tắc kit phát triển độc lập (#9438)

`/etc/lampOS/kit/on` mặc định tắt khi thiếu hoặc không hợp lệ. Tệp thường
thuộc root, quyền 0644, nội dung chính xác `on\n`, trong thư mục thuộc root
quyền 0755. Chỉ root dùng `lamp-setup kit on/off` để đổi, dưới khóa updater.
`lamp_msgs::kit::on()` kiểm tra chung và trả về false khi lỗi;
`lamp_update::developer::on()` gọi cùng bộ kiểm tra. Bridge chạy với
`User=lampos`, dùng `lamp-setup kit check` chỉ đọc làm ExecCondition; có tệp
chưa đủ để khởi động. Reset xóa cờ và marker phục hồi.

Connect SDK (`control.set`, `LAMP_CONTROL`) là lựa chọn riêng. Bật/tắt nó
không đổi cờ kit, không phục hồi kit và không khởi động lại Bridge/Eyes/Tasks.
Cài đặt và nâng cấp không chuyển lựa chọn Connect SDK thành kit. Mục kit
trong ứng dụng sẽ thêm sau; socket đổi thiết lập không cho phép đổi kit.
Quyền camera và công tắc riêng tư vẫn có hiệu lực. Mã công bố của Eyes/Tasks
là các phần riêng, phải dùng bộ đọc kit chung. Không có liên kết developer.conf
chung hoặc biến môi trường bật kit trong unit sản phẩm.

Xem [vòng đời kit](developer-kit-product_vi.md) và [toàn bộ danh mục tiếng Anh](../switches.md).

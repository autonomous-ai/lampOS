# Cập nhật mô hình qua CDN

Khi cài mới, địa chỉ phát hành thuộc `autonomous-ai/lampOS` hoặc
`autonomous-ai/physical-ai` đều dùng cùng bản sao trên `cdn.autonomous.ai`.
Tên thẻ và tệp phải hợp lệ. Đèn thử `/lampos/models/<tag>/<file>` trước,
với 5 giây để kết nối và bắt đầu nhận dữ liệu, rồi mới thử địa chỉ gốc.
Khi bản kê đã ký trỏ tới `/lampos/stable/<sequence>/models/<tag>/<file>`,
đèn thử địa chỉ đó rồi bản sao không kèm số bản dựng trước khi thử GitHub.
Địa chỉ CDN không kèm số bản dựng được tải trực tiếp.

Giữ các tệp cũ và kiểm tra kích thước cùng SHA-256 ở cả hai đường dẫn.
Với tệp nén, kiểm tra cả gói và tệp đã giải nén. Sao chép chương trình,
dịch vụ và kỹ năng vào `files/` của từng bản dựng. Chỉ đưa bản kê đã ký
lên CDN sau khi xác minh tất cả bản sao. Thử cài mới, cập nhật và khôi phục
khi đèn không truy cập được GitHub. Xem [quy trình](../updates.md).

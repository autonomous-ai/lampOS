# Duyệt pull request

Trên pull request đang mở, viết `READ-OK`, `HOLD`, `PM-LIFT` hoặc
`PM-HOLD-STANDS` ở đầu dòng đầu tiên có nội dung. Tác vụ cũng kiểm tra
bình luận bắt đầu bằng khoảng trắng, `*` hoặc `Pipeline:` để nhận ra
kết luận có định dạng. Khi sửa hoặc xóa kết luận, hệ thống xét lại cả
nội dung cũ. `READ ASK` khởi động riêng các kiểm thử đã hoãn.

## Yêu cầu chạy kiểm thử ARM64

Để chạy bộ kiểm thử ARM64 đang chờ, hãy đặt `READ ASK <sha>` ở đầu
bình luận trên pull request hoặc trong hàng đợi #11258. Quy trình cũng
kiểm tra các yêu cầu trước đó trên #10592.

[Xem hướng dẫn tham gia bằng tiếng Anh](../joining.md)

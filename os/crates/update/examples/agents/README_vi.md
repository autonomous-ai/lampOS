# Kiểm tra S5 khi đổi tên trên máy đã cài đặt

Biên dịch trên máy chủ từ thư mục `os/`. Chỉ chuyển tệp Python được tạo
sang máy ảo dùng một lần. Chương trình dùng dữ liệu giả trong thư mục tạm.

```sh
cargo build --locked -p pai-update --example guest-agents
bench="${CARGO_TARGET_DIR:-target}/debug/examples/guest-agents"
"$bench" assets > s5.py
sha256sum s5.py  # trên macOS dùng shasum -a 256
"$bench" links
```

Phép thử liên kết chạy độc lập với phép thử khởi chạy. Chương trình kiểm
tra trước và sau khi thêm liên kết tương đối của tệp thực thi npm cho từng
gói đã chốt phiên bản. Ở 41c43dc4b3, cả ba cây tệp thường đều đạt nhưng cả
ba liên kết đều gây lỗi `cannot seal private store` (mã thoát 1). S5 vẫn
chưa đạt. Không xóa liên kết trong bản cài đặt để vượt qua kiểm tra.

Chạy tệp đã tạo bằng quyền root trong máy ảo Linux ARM64 dùng một lần,
có Python 3.9+, util-linux và hỗ trợ không gian tên người dùng không đặc
quyền. Đối chiếu mã băm với máy chủ trước khi chạy. Giữ máy ảo ngoại tuyến.

```sh
sha256sum /root/s5.py
unshare --mount --propagation private python3 /root/s5.py
```

Máy chủ dùng bộ cập nhật để sao chép và xác minh sáu kho cũ, rồi nhúng
nội dung tệp thường và trình khởi chạy của bản dựng vào mã Python. Máy ảo
dùng tmpfs riêng, chương trình giả và socket Unix. Cần đạt tám lượt chạy,
hai lượt cho mỗi tác nhân, với nội dung, inode và thời gian sửa đổi tệp
không đổi. Vẫn cần kiểm chứng riêng rằng sau khi chuyển đổi và giữ bản mới,
các gói đã cài giữ nguyên chủ sở hữu, dùng được dịch vụ thật và không bị cài lại.

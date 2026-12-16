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

## Bản sao riêng cho 21233 → 21436

Dùng bản sao S5 ngoại tuyến của máy ảo thử nghiệm `m3-trusted-test` với
dấu hiệu `/run/pai-guest-rollback` như guest-forward. Không dùng thiết bị
thật hoặc máy đã có thư mục tác nhân. Máy chủ dùng tệp khóa và hai bản ghi
phiên bản gói của từng tác nhân Codex và Claude Code để xác nhận trình cài
đặt nhận ra cây đã sao chép sau khi chỉ cập nhật trình khởi chạy và mã
thiết lập không gian tên.

1. Sau khi thiết lập 21233 và trước bước kiểm tra của guest-forward, đặt
   tệp đã xác minh trong /root. Dừng các tiến trình ghi và chạy bằng root.

   ```sh
   unshare --mount --propagation private python3 /root/s5.py seed
   ```

   Lệnh tạo bốn thư mục lampos-* giả thuộc tài khoản cũ. Các thư mục này
   vẫn tồn tại sau lệnh. Chương trình từ chối nếu thư mục đã có sẵn.
2. Theo quy trình S1 đã chốt để chạy preflight và keep. Sau khi chuyển
   đổi, trước khi khởi động lại và khi có tài khoản pai, chạy bằng root.

   ```sh
   unshare --mount --propagation private python3 /root/s5.py kept
   ```

3. Cần 16 tệp khớp với bản gốc riêng biệt về nội dung, quyền, UID, GID
   và 8/8 lượt chạy thành công. Chương trình gắn trực tiếp bốn thư mục mới
   vào không gian riêng. Trình khởi chạy được tạo từ bản dựng, còn kỹ năng,
   mã xác thực và socket là dữ liệu thử nghiệm. Hai thư mục Hermes và
   OpenClaw còn giữ tệp thử sau khi chạy. Hủy bản sao sau kiểm tra, không
   dùng lại để kiểm tra khôi phục.

Tệp thường không chứng minh việc giữ nguyên toàn bộ gói, kết nối dịch vụ
thật hay khắc phục lỗi liên kết npm.

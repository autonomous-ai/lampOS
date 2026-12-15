# Cập nhật cấu hình tmpfiles

Khi đèn chưa có bản ghi cho `/etc/tmpfiles.d/lampos.conf`, trình cập nhật
nhận diện tệp do bộ cài cung cấp bằng SHA-256 và giữ nguyên tệp người dùng
đã sửa. Ngay cả khi chỉ sửa chú thích trong `deploy/product/lampos.conf`,
hãy thêm mã băm mới vào `apply::TMPFILES_SHIPPED` và giữ mọi mã băm cũ.

Xem [quy trình cập nhật](../updates.md#settings-and-tmpfiles-lamp_update_apply).

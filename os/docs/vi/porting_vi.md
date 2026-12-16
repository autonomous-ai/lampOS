# Thêm robot mới vào pai

Trên robot, kiểm tra Linux `aarch64`, micrô và loa. Tài khoản dịch vụ cần
dùng được micrô và loa cùng lúc. Giữ nguyên trạng thái tắt micrô của người
dùng. Camera, động cơ và đèn là tùy chọn.

```sh
uname -sm
arecord -L
aplay -L
```

Sao chép hai tệp trong [mẫu chỉ có giọng nói](https://github.com/autonomous-ai/physical-ai/tree/main/robots/_template)
vào thư mục mới theo [hướng dẫn chuyển nền tảng](../porting.md#2-write-both-files).
Ví dụ sau tạo thư mục mới từ thư mục gốc của kho mã.

```sh
id=desk-bot
mkdir "robots/$id" &&
  cp robots/_template/ROBOT.md "robots/$id/" &&
  sed "s/^id = \"_template\"/id = \"$id\"/" robots/_template/robot.toml > "robots/$id/robot.toml"
```

Trong `robot.toml`, đặt `id` trùng tên thư mục và giữ bảng `[voice]`.
Tên bắt đầu bằng chữ thường ASCII hoặc chữ số. Chỉ mẫu có mã `_template`
được bắt đầu bằng dấu gạch dưới.

Đặt `name` khớp với lời giới thiệu trong `ROBOT.md`. Tệp này dùng UTF-8,
tối đa 4.096 byte và kết thúc bằng `See robot.toml for my parts.`
Ghi thiết lập thiết bị và giới hạn trong `robot.toml`. Khi khởi động,
dịch vụ giọng nói đọc danh sách bộ phận từ các bảng trong tệp này.

## Chương trình điều khiển thân robot

Trên robot đang chạy, theo dõi một lượt nói rồi nhấn Ctrl-C.

```sh
pai-bus tap voice/state
```

Nếu có thân robot, cài riêng chương trình và các thư viện cần thiết,
rồi trỏ `pai-body.service` tới chương trình. Tắt trình điều khiển khác dùng
cùng cổng nối tiếp trước khi khởi động. Thân nhận yêu cầu cử chỉ qua
`/run/pai-body/mood.sock` và báo trạng thái `began`, `over` hoặc `dropped`
trên `body/gesture`. Từ chối cử chỉ không rõ, vượt tốc độ hoặc gửi khi
thân đang bận.

## Cài đặt và kiểm tra

Trình cập nhật giữ nguyên tên `lamp-update`, đường dẫn và các thiết lập riêng.
Với Reachy Mini Wireless, bỏ qua lệnh cài chung và dùng hướng dẫn bên dưới.
Với Desk Bot và Go2-W, chỉ kiểm tra cấu hình như bên dưới cho đến khi
robot có âm thanh và dịch vụ bảo vệ quyền riêng tư hoạt động.

Trên robot đã dừng, có ảnh hệ thống cơ sở, khóa cập nhật tin cậy và kênh
đã ký chứa bản dành cho robot, đặt `CHANNEL_URL` thành URL thư mục HTTPS
kết thúc bằng `/`. Đặt `id` thành tên thư mục robot trong cùng phiên lệnh.

```sh
sudo lamp-update install --channel-url "${CHANNEL_URL:?set CHANNEL_URL}" \
  --robot "robots/$id/robot.toml"
sudo cmp "robots/$id/robot.toml" /etc/pai/robot.toml
sudo cmp "robots/$id/ROBOT.md" /etc/pai/ROBOT.md
ls -1 /etc/pai/parts/
```

Mỗi bộ phận có một tệp đánh dấu rỗng.

## Kiểm tra cấu hình

Từ thư mục gốc của kho mã, chạy kiểm tra cấu hình trước khi khởi động.
Với Desk Bot và Go2-W, chỉ chạy bước kiểm tra này, bỏ qua bước cài đặt.

```sh
(cd os && cargo test --locked -p pai-selftest --test robots --bin pai-selftest)
```

Sau khi khởi động, khi robot đang thức và có quyền truy cập bus, chạy

```sh
pai-selftest --check-parts --bus-root /run/pai-bus
sudo pai-health show
```

Lệnh đầu trả mã 0 khi đạt. Báo cáo lỗi mới vẫn được tính, nên hãy đọc cả
kết quả của lệnh thứ hai. Dùng `pai-bus latest` để kiểm tra `controls/state`
và `voice/mute`. Giữ nguyên trạng thái tắt micrô. Ngay cả chế độ `no-slide`
cũng cần trạng thái mới và sự cho phép của bộ điều khiển. Khi thiếu trạng
thái hoặc đã tắt micrô, không thu âm.

## Reachy Mini Wireless

Trên Debian 13 arm64 của Pollen, làm theo [hướng dẫn cài Reachy](https://github.com/autonomous-ai/physical-ai/blob/main/robots/reachy-mini/INSTALL_vi.md)
để chuẩn bị công cụ, gói Python, kênh đã ký và khóa tin cậy. Dừng `pai.target`
trước khi cài lại.

```sh
sudo robots/reachy-mini/install.sh /mnt/build file:///mnt/channel/ /mnt/trust/key.pub
```

Giữ dịch vụ điều khiển chuyển động của Pollen. Trình cài đặt tạo
`pai-reachy-privacy.service` cho robot không có công tắc micrô. Hoàn tất
thiết lập trước khi khởi động `pai.target`. Kiểm tra bốn tệp đánh dấu
`voice`, `ears`, `eyes` và `body`, rồi chạy các lệnh kiểm tra ở trên.

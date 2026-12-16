# Agent runtime của Lamp

> Các tên và đường dẫn của v1 trên trang này chỉ dùng để tham khảo. Xem [cấu hình đèn hiện tại](../../robot.toml) và [hướng dẫn cài đặt](../../../../os/docs/install.md).

Lamp mặc định dùng **Hermes**, khai báo bằng `gateway.default: hermes` trong
[`ROBOT.md`](https://github.com/autonomous-ai/physical-ai/blob/b9ab0c33880948893484a12a09043ee6b3a6d13d/robots/lamp/ROBOT.md).

Thứ tự ưu tiên chọn runtime:

1. `agent_runtime` đã lưu trong `config.json` của thiết bị.
2. `/root/config/f_r_default_agent`, được bake vào image bằng `DEFAULT_AGENT`.
3. `gateway.default` trong `ROBOT.md` của Lamp.

Đổi khai báo không tự chuyển runtime trên máy đã cấu hình. Mặc định riêng của
image cũng được giữ sau factory reset và ưu tiên hơn khai báo này.

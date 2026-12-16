# Chọn mô hình nhận biết tên gọi cho từng robot

Khi khởi động, `pai-name` đọc `melspectrogram.onnx` và `embedding_model.onnx`
từ thư mục `--models`. Mặc định chương trình dùng `name.onnx` trong cùng thư
mục. Dịch vụ trên đèn vẫn dùng mặc định này. Đổi tên hiển thị của robot
không làm thay đổi câu gọi.

Để dùng câu gọi khác, truyền một lần `--name-model` với đường dẫn tuyệt đối
đến tệp ONNX đã huấn luyện. Chỉ mô hình cuối thay đổi. Mô hình nhận đầu vào
float32 `[1,16,96]` và trả về một điểm trong khoảng `[0,1]`. Khi kiểm tra
ngoại tuyến, đặt tùy chọn trước các tệp âm thanh.

Nếu không truyền `--bus-root`, `pai-name` đọc `PAI_BUS_ROOT`, mặc định là
`/run/pai-bus`. Khi bật cả `PAI_BUS=on` và `PAI_BUS_AUDIO=on` trong dịch vụ
giọng nói, `pai-voice` phát âm thanh trên `mic2/audio`.

    pai-name --models /opt/pai/name/models --name-model /opt/robot/call.onnx
    pai-name check /opt/pai/name/models --name-model /opt/robot/call.onnx sample.wav

Chương trình tải mô hình và kiểm tra bằng âm thanh im lặng một lần khi
khởi động. Nếu tệp đã chọn bị thiếu hoặc không hợp lệ, chương trình thoát
với mã 1 và không dùng lại mô hình mặc định. Đường dẫn tương đối hoặc tùy
chọn lặp lại khiến chương trình thoát với mã 2.

[Xem tài liệu tiếng Anh](../name.md)

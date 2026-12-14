# Số lần dừng câu trả lời trong báo cáo (#9697, `stops`)

Bản tiếng Việt của mục "Stops, counted" trong [cloud.md](../cloud.md); nếu
hai trang khác nhau, bản tiếng Anh đúng.

Quyết định của PM trên #9697 ngày 12/12: mỗi ngày, có bao nhiêu câu trả lời
của đèn bị người dùng dừng trong vòng 3 giây kể từ âm thanh đầu tiên, theo
lý do. Đồng hồ tính từ âm thanh đầu tiên của chính câu trả lời. Đây là dấu hiệu duy nhất của một câu trả lời không ai muốn mà không
mang theo lời nói nào. Một trường thêm vào dưới `lamp-report/1`, `stops`,
trên mọi báo cáo sức khoẻ. Không có công tắc: trường này đi qua ba cổng của
báo cáo, và không đếm gì sau khi người dùng nói không.

```json
"stops": {
  "day": {
    "date": "2026-12-12",
    "stopped": {"touch": 0, "button": 1, "stop_word": 2, "mute": 0}
  }
}
```

- **Điều được đếm:** một câu trả lời mà giọng huỷ vì một lý do của người
  dùng, chậm nhất 3 giây (`reply_stops::WITHIN_US`) sau khi những mẫu âm
  đầu tiên của câu trả lời được đưa tới loa. Đồng hồ bắt đầu từ câu trả lời,
  không từ âm thanh chờ hay câu giữ chỗ trước nó; câu trả lời chưa được đưa
  tới loa thì không được đếm.
- **Chỉ câu trả lời của mô hình cho người dùng.** Câu trả lời ghi nhận việc
  nó đáp lại đầu vào đã được nhận (kể cả đầu vào tiếp tục hoặc ngoại tuyến)
  hay yêu cầu nhìn của người dùng (`lamp_looks`, `lamp_looks_again`). Các
  lượt ghi khác bị loại: tin tức, lời hỏi thăm, lời mời thiết lập hoặc chụp
  ảnh, báo tiến độ, đọc lại và yêu cầu nói lại. Lượt âm thanh do đèn tạo và
  thông báo kết nối cũng bị loại. Nguồn lượt ghi chưa biết không được đếm.
  Lời nhắc (trực tuyến hay
  ngoại tuyến) và một `say` đèn nói thay cho một ứng dụng hay máy tính không
  được đếm: người dùng chạm để tắt lời nhắc sau khi đã nghe không phải dấu
  hiệu của một câu trả lời không ai muốn (P2 của Reviewer 1 trên #10310).
  Lời đèn nói từ kho của chính nó (câu nói chính xác của một ứng dụng,
  thông báo lỗi, âm thanh được yêu cầu) không đi qua đường loa của câu trả
  lời, nên cũng không được đếm.
- **Trên bus, mỗi lần dừng mang thời điểm nó được báo** (như mọi tin trên
  bus), nên một chương trình đọc cục bộ thấy nó ngay khi xảy ra. Báo cáo
  chỉ mang ngày.

  | khoá | lý do huỷ của giọng |
  |---|---|
  | `touch` | `head_stop` |
  | `button` | `hand_stop` |
  | `stop_word` | `spoken_stop` |
  | `mute` | `software_muted`, `privacy_muted`, `head_sleep` |

  Khoảng mất thu âm, cú đẩy, khoảng riêng tư hay dịch vụ dừng không phải do
  người dùng, nên không được đếm.
- **Nói chen lên câu trả lời chưa được đếm.** Một câu được nhận khi đèn đang
  trả lời (`user_interrupted`) có thể là tiếng ho, tiếng gõ hay người khác,
  mà đường nói chen sẽ tiếp tục câu trả lời hoặc quy tắc gọi đơn giản giữ
  lại sau đó. Vì vậy `talk_over` chờ một xác nhận rằng câu chen vào là lời
  của người dùng, được nhận là nói với đèn (P2 của Builder 4 trên #10310).
  Nó sẽ là một khoá mới dưới cùng schema.
- **Đường đi:** giọng luôn phát `voice/reply_stopped`
  (`lamp_msgs::VoiceReplyStopped {reason}`, `reply_stops.rs`). `lamp-cloud`
  lấy nó mỗi giây. Một lần dừng chỉ được đếm khi lời đồng ý của người dùng
  còn hiệu lực và đồng hồ không bị biết là chưa đặt, vào ngày theo giờ của
  đèn (múi giờ của đèn, như các ngày của skills).
- **Ngày:**
  - Mọi ngày theo giờ đèn có báo cáo sức khoẻ được gửi đều được đếm, nên
    một ngày không có lần dừng nào được gửi với toàn số 0, phân biệt với một
    ngày không được đếm.
  - Một ngày chỉ được gửi khi đã hết, cho đến khi báo cáo mang nó được xác
    nhận, rồi tới ngày tiếp theo.
  - Chờ nhiều nhất một tuần.
  - Một lời "không" xoá hết các ngày đã đếm.
- **Không có gì chi tiết hơn:** không có thời gian ngoài ngày, không có
  lượt, không có lời nói, không có số đếm theo từng câu trả lời.

# Số lần dừng câu trả lời trong báo cáo (#9697, `stops`)

Bản tiếng Việt của mục "Stops, counted" trong [cloud.md](../cloud.md); nếu
hai trang khác nhau, bản tiếng Anh đúng.

Quyết định của PM trên #9697 ngày 12/12: mỗi ngày, có bao nhiêu câu trả lời
của đèn bị người dùng dừng trong vòng 3 giây kể từ âm thanh đầu tiên, theo
lý do. Đây là dấu hiệu duy nhất của một câu trả lời không ai muốn mà không
mang theo lời nói nào. Một trường thêm vào dưới `lamp-report/1`, `stops`,
trên mọi báo cáo sức khoẻ. Không có công tắc: trường này đi qua ba cổng của
báo cáo, và không đếm gì sau khi người dùng nói không.

```json
"stops": {
  "day": {
    "date": "2026-12-12",
    "stopped": {"touch": 0, "button": 1, "talk_over": 3, "stop_word": 0, "mute": 0}
  }
}
```

- **Điều được đếm:** một câu trả lời mà giọng huỷ vì một lý do của người
  dùng, chậm nhất 3 giây (`reply_stops::WITHIN_US`) sau khi loa nhận nó lần
  đầu. Câu trả lời chưa phát ra tiếng thì không được đếm.

  | khoá | lý do huỷ của giọng |
  |---|---|
  | `touch` | `head_stop` |
  | `button` | `hand_stop` |
  | `talk_over` | `user_interrupted` (một câu nói chen vào đã được nhận) |
  | `stop_word` | `spoken_stop` |
  | `mute` | `software_muted`, `privacy_muted`, `head_sleep` |

  Khoảng mất thu âm, cú đẩy, khoảng riêng tư hay dịch vụ dừng không phải do
  người dùng, nên không được đếm.
- **Đường đi:** giọng luôn phát `voice/reply_stopped`
  (`lamp_msgs::VoiceReplyStopped {reason}`, `reply_stops.rs`). `lamp-cloud`
  lấy nó mỗi giây. Một lần dừng chỉ được đếm khi lời đồng ý của người dùng
  còn hiệu lực và đồng hồ không bị biết là chưa đặt, vào ngày theo giờ của
  đèn (múi giờ của đèn, như các ngày của skills).
- **Ngày:**
  - Mọi ngày theo giờ đèn có báo cáo sức khoẻ được gửi đều được đếm, nên
    một ngày không có lần dừng nào được gửi với năm số 0, phân biệt với một
    ngày không được đếm.
  - Một ngày chỉ được gửi khi đã hết, cho đến khi báo cáo mang nó được xác
    nhận, rồi tới ngày tiếp theo.
  - Chờ nhiều nhất một tuần.
  - Một lời không xoá hết.
- **Không có gì chi tiết hơn:** không có thời gian ngoài ngày, không có
  lượt, không có lời nói, không có số đếm theo từng câu trả lời.

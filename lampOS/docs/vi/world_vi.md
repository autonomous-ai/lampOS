# Trạng thái thế giới (`lamp-world`, `world/state`)

Bước 2 của vòng lặp lõi (#9152, #9154): các giác quan của đèn được gộp thành
một ảnh chụp duy nhất của khoảnh khắc hiện tại để các phần khác đọc, thay vì
mỗi phần tự ghép lại căn phòng. lamp-world không quyết định gì và không làm
cử động gì. Nó tắt trừ khi `LAMP_WORLD=on`; khi tắt, nó thoát ngay mà không
chạm vào gì.

```
 humans/faces/tracked ─┐
 humans/familiar ──────┤
 room/presence, room/state
 name/heard ───────────┤
 voice/state, voice/line, voice/heard, voice/said, voice/playout, voice/turn
 voice/mute, voice/privacy ─► lamp-world ──► world/state  (khi thay đổi, và mỗi giây một lần)
 tasks/status ─────────┤                         │
 schedule/due ─────────┤                         ├─► Policy (bước 3, công tắc riêng)
 voice/arrival ────────┤                         └─► "điều tôi biết lúc này" của giọng nói (công tắc riêng)
 ears/classes ─────────┘
```

## Nội dung

`world/state` là một `WorldState` (`crates/msgs/src/world.rs`), giữ làm giá
trị mới nhất của topic, được phát ngay khi khoảnh khắc thay đổi và mỗi giây
một lần, mỗi giá trị có hiệu lực 3 giây.

| Trường | Ý nghĩa | Nguồn |
|---|---|---|
| `people_in_view` | Số khuôn mặt đang trong tầm nhìn | `humans/faces/tracked`, mới trong 5 giây |
| `known_in_view` | Trong số đó, người mà mắt nhận ra, chỉ là số đếm: 0 hoặc 1, không bao giờ là ai, và không bao giờ nhiều hơn số khuôn mặt trong tầm nhìn. Một danh sách khuôn mặt không có ai sẽ xoá sự nhận ra đó: khuôn mặt tiếp theo chỉ được tính khi mắt nhận ra họ | `humans/familiar`, mới trong 5 giây |
| `facing_lamp` | Số khuôn mặt quay về phía đèn | trường `facing` của khuôn mặt |
| `someone_talking` | Một câu của người được nghe trong 2 giây gần nhất, hoặc điểm tiếng nói của tai từ 0,6 trở lên | `voice/heard`, `ears/classes` |
| `talking_to` | `lamp` khi câu mới nhất được trả lời; `each_other` khi câu bị giữ lại mà có từ hai người trong tầm nhìn hoặc nghe thấy giọng khác; `unknown` trong các trường hợp còn lại, và 30 giây sau phán quyết mới nhất | `voice/turn`, hoặc, khi giọng nói không phát phán quyết, một câu đã xong được trả lời (`voice/said` cùng số yêu cầu) hay không trong 10 giây |
| `voices_recent` | 0 khi không nghe câu nào trong 60 giây, 1 khi có câu, 2 khi giọng nói thấy một giọng khác | `voice/heard`, `another_voice` của `room/state` |
| `lamp_last_spoke_ms_ago` | Lời mới nhất của đèn kết thúc cách đây bao lâu; 0 khi giọng nói báo đang nói (trạng thái được phát trong 3 giây). Vắng mặt cho đến khi đèn đã nói | `voice/playout`, `voice/state` rời `speaking`, `voice/line` của một câu trả lời |
| `lamp_last_spoke_kind` | `answer` (trả lời một yêu cầu), `reminder` (một câu không có yêu cầu, trong 60 giây sau một lời nhắc đến hạn), `greeting` (trong 10 giây sau lời chào của giọng nói), `other` | `voice/line`, `schedule/due`, `voice/arrival` |
| `conversation_open` | Một lượt đang diễn ra (đang nghe, đang nghĩ hoặc đang nói, theo trạng thái giọng nói phát trong 3 giây), cửa sổ đang mở, hoặc một lời gọi được cho qua trong 15 giây mang theo của nó | `voice/state`, `name/heard` |
| `window_left_ms` | Phần còn lại của cửa sổ 20 giây của giọng nói sau lời mới nhất của đèn, đúng như lamp-voice chạy nó với `LAMP_SIMPLE_CALL`: sau câu trả lời và sau cả lời nhắc của chính đèn (chủ sản phẩm, #9133). 20.000 khi đèn đang nói, 0 khi đã đóng. Giọng nói mất đi hoặc khởi động lại thì cửa sổ của nó mất theo | như `lamp_last_spoke_ms_ago` |
| `tasks_running` | Số tác vụ agent đang làm, đang khởi động hoặc đang cài đặt | `tasks/status` |
| `privacy` | Nút trượt micro: `open`, `closed`, hoặc `unknown` khi không đọc được trong giây vừa qua hoặc đọc bị lỗi. Chỉ tính lần đọc mà chính bộ đọc của giọng nói chấp nhận (`MicrophonePrivacy::from_message` theo đồng hồ của lần khởi động này): một lease (thời hạn hiệu lực) không hợp lệ, của lần khởi động khác, hoặc có tin và lease không khớp nhau đều bị từ chối. Không bao giờ đoán là mở | `voice/privacy` |
| `muted` | Chế độ tắt tiếng của chính giọng nói, tách biệt với nút trượt, theo giá trị được phát trong 3 giây của nó; không được phát thì không tính là tắt tiếng | `voice/mute` |
| `quiet_hours` | 22:00 đến 07:00 theo múi giờ của đèn | `lamp_local_time::quiet_hours`, `--zone system` |
| `room` | `quiet`, `busy` hoặc `unknown`; `unknown` khi nguồn phát của nó đã mất | `room/state` |
| `at_ms`, `seq` | Thời điểm tạo ảnh chụp (đồng hồ đơn điệu của đèn, ms) và số thứ tự kể từ khi lamp-world khởi động | |

## Khi một giác quan ngừng

Mỗi trạng thái chỉ đáng tin trong chừng mực topic của nó cam kết (#9161):

- `voice/state` được phát mỗi lần thay đổi và mỗi giây một lần: trạng thái
  không được phát lại trong 3 giây thì coi như không biết. Giọng nói được báo
  lần cuối là đang nói thì đã nói đến lúc đó, nên cửa sổ đếm ngược từ đó và
  `lamp_last_spoke_ms_ago` tăng dần.
- Khi bus báo nguồn phát `voice/state` đã mất (`SourceGone`), hoặc trạng thái
  đầu tiên của một nguồn phát mới cho thấy giọng nói đã khởi động lại, cửa sổ
  mất theo giọng nói: giọng nói khởi động lại không giữ cửa sổ nào, chỉ lời
  của chính nó mới mở cửa sổ.
- `room/state` chỉ được phát khi thay đổi, bởi một nguồn phát tự báo còn sống
  giữa các lần thay đổi: giá trị đứng nguyên dù không đổi bao lâu, và thành
  `unknown` khi bus báo nguồn phát đã mất.
- `room/presence` và `voice/mute` có hiệu lực 3 giây, khuôn mặt và sự nhận ra
  5 giây: cũ hơn thì coi như không biết.
- `tasks/status` giữ giá trị cuối cùng: nó được phát khi thay đổi.

## Những gì nó không bao giờ nói

Chỉ có số đếm và trạng thái. Lời của một câu được nghe hoặc được nói chỉ được
đọc để lấy thời điểm và số yêu cầu rồi bỏ đi; không trường nào của
`WorldState` là văn bản, nên không thể có lời nói, tên, mã khuôn mặt hay hình
ảnh trong đó. Một bài kiểm tra đưa các từ canary qua mọi đầu vào và xác nhận
không từ nào đến được ảnh chụp (`crates/world/src/tests.rs`).

## Chạy

Unit sản phẩm `deploy/product/lamp-world.service` chạy
`lamp-world --zone system --bus-root /run/lampos-bus` dưới người dùng
`lampos`, trong `lampos-parts.slice` với `Nice=10`, sau dấu hoàn tất thiết lập,
và không có đường dẫn nào được ghi ngoài bus. Unit trong bản đề xuất này đặt
`LAMP_WORLD=on`; chương trình vẫn thoát mà không chạm gì nếu giá trị không đúng
là `on`. [Bằng chứng và điều kiện bật](../verification/world-context-switch-on/README.md)
giữ bản nháp chưa phát hành cho đến khi thử mù về căn phòng và thử đối chứng chỉ
thay đổi hai công tắc đạt yêu cầu. Muốn tắt lại, đặt drop-in này rồi khởi động lại dịch vụ:

```ini
[Service]
Environment=LAMP_WORLD=off
```

Unit giọng nói trong cùng đề xuất đặt `LAMP_VOICE_WORLD_CONTEXT=on`: mỗi lượt
của tuyến thứ hai nhận một dòng tối đa 120 từ, chỉ gồm số lượng và trạng thái
từ `world/state`, không có tên, mã người, ảnh hay lời nói. Dòng này có thể nói
số người, số người quen, số người hướng về đèn, trạng thái nói chuyện, lần đèn
nói gần nhất, số tác vụ, nút riêng tư đóng hoặc chưa biết, giờ yên tĩnh và phòng
bận. Không truyền `conversation_open`, `window_left_ms`, `muted`, `seq` hay
`at_ms`. Không có dữ liệu dùng được hoặc dữ liệu hết hạn thì không thêm dòng.
Đặt `LAMP_VOICE_WORLD_CONTEXT=off` trong drop-in của lamp-voice rồi khởi động
lại để bỏ dòng này; các cơ chế tên sẵn có độc lập và không đổi. Hai công tắc
chính sách và mục tiêu vẫn tắt. Không tự triển khai lên đèn.

Nó phát dưới tên `lamp_world` và đọc mọi topic dưới tên `world`, những tên
mà bus chấp nhận (`[a-z][a-z0-9_]{0,31}`; một bài kiểm tra giữ mọi tên nó dùng
theo quy tắc đó, #9161). Mỗi giây một lần nó báo tình trạng trên
`diagnostics` dưới tên phần `world` (lamp-health coi một phần im lặng 5 giây
là đã cũ): số tin đã nhận, số tin không đọc được, số lần đọc thất bại, số lần
đọc nút trượt bị kiểm tra của chính giọng nói từ chối (`refused`), và số lần
đọc nút trượt sau khi lease đã hết (`late`), tất cả tính từ khi khởi động. Nó
ở mức `warn` khi có tin không đọc được, có lần đọc thất bại hoặc có lần đọc
nút trượt bị từ chối kể từ lần báo trước. Trong các lần đọc nút trượt đang chờ
ở một lượt xem, chỉ lần mới nhất được lấy: mỗi lần đọc là trọn vẹn. Khi nhận
SIGTERM hoặc SIGINT (cách systemd dừng nó), nó báo rằng nó dừng có chủ ý
(`state` = `stopping`), để lamp-health bỏ qua nó thay vì tính là đã hỏng, rồi
thoát thành công.

Kiểm tra trên đèn bằng `lamp-bus tap world/state`.

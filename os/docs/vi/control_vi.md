# Điều khiển: lập trình đèn từ mã của bạn

> Trình cập nhật `lamp-update` giữ nguyên tên chương trình, đường dẫn và các biến riêng.


Trang này tóm tắt [control.md](../control.md), bằng tiếng Anh; nếu hai trang
khác nhau, bản tiếng Anh đúng. Các thông điệp nằm trong
[control.schema.json](../control.schema.json) (JSON Schema 2020-12), và các SDK
được sinh ra từ đó.

Sau khi thiết lập, cả hai cổng mạng đều mở mặc định. `pai-control` dùng TLS
trên cổng 7731 và vẫn yêu cầu ghép đôi cùng các quyền đã cấp. [Cầu nối SDK](developer-kit-product_vi.md)
trên cổng 8765 cho phép mọi máy tính cùng mạng với đèn kết nối và triển khai
chương trình mà không cần ghép đôi hay xác nhận.

Khi chủ đèn tắt **Connect SDK** trong ứng dụng, `pai-control` vẫn
chạy nhưng không có cửa: không lắng nghe TCP, không TLS, không ghép đôi. Nó
chỉ phục vụ phía chủ đèn (`--admin-socket`: lời đồng ý của voice, việc cấp
token của pai-tasks, và `{"notes_forget_skills": true}` → `{"forgot": N}`:
xoá ghi chú của mọi kỹ năng tự tạo khi chủ đèn nói "quên hết", #7245) và
socket cho skill run. Cả hai đều tắt thì nó báo vậy
và thoát với mã 0.

Trong giai đoạn đổi tên, cả hai trình chạy tập lệnh đều truyền cùng một
socket và mã dùng một lần qua `PAI_CONTROL_SOCKET`, `PAI_CONTROL_TOKEN`
và các tên cũ có tiền tố `LAMP_`. Trợ giúp Python ưu tiên đường dẫn chỉ định,
rồi biến mới, rồi biến cũ. Mã mới rỗng không dùng lại mã cũ. Nếu chưa cấu hình,
trợ giúp tìm đường dẫn mới trước đường dẫn cũ và không thử lại khi bị từ chối.
tmpfiles liên kết thư mục cũ `/run/lampos-agent` tới `/run/pai-agent` (#9961:
mọi tên cũ trỏ tới tên mới). Đường dẫn cũ `/run/lampos-agent/agent.sock` qua
liên kết đó dùng cùng socket và vẫn kiểm tra UID. Thư mục luôn tồn tại nên
liên kết không bao giờ trỏ vào chỗ trống; socket chỉ hiện qua nó khi tác nhân
đang bật.
Tác nhân cục bộ đọc `PAI_AGENT_SOCKET` trước `LAMPOS_AGENT_SOCKET`.

Thư viện Python đi kèm đọc `PAI_HOME` để chọn thư mục ghép đôi và
`PAI_LOG` để ghi nhật ký. Thư viện vẫn nhận `LAMPOS_HOME` và `LAMPOS_LOG`.
Với Store, `PAI_ACCOUNT_URL`, `PAI_STORE_URL` và `PAI_STORE_TOKEN`
thay cho các tên tương ứng bắt đầu bằng `LAMP_`. Nếu biến mới có giá trị
rỗng, thư viện dùng giá trị mặc định và bỏ qua biến cũ.

Trình khởi chạy Python đặt cho cả hai loại ứng dụng hai biến `PAI_APP_SOCKET` và `LAMP_APP_SOCKET`
cùng trỏ tới `/run/pai-apps/apps.sock`.
Hai đường dẫn chỉ đọc `/run/pai-apps` và `/run/lampos-apps` trong ứng dụng
trỏ đến cùng một thư mục. Việc kiểm tra cgroup không thay đổi.

## Bốn quyết định

1. **Nhà phát triển trước.** API trực tiếp, SDK Python và JavaScript và một
   máy chủ MCP đến trước; chỉnh sửa không cần mã bằng giọng nói hay ứng dụng
   đến sau.
2. **Chỉ trong mạng nhà.** Việc điều khiển không đi qua đám mây.
3. **Mở, trong giới hạn của thân đèn.** Một máy đã ghép đôi có thể cử động
   thân đèn trong các giới hạn mà `pai-body` giữ cho mọi bên gửi. Máy chưa
   ghép đôi không được gì.
4. **Chia sẻ từ ngày đầu.** Kỹ năng lên Store có chữ ký, và khi cài sẽ thấy
   quyền trước.

## Một bộ từ vựng chung

- **Sự kiện:** `person.arrived`, `person.left`, `person.stood_up`,
  `person.facing`, `phrase.heard` (chỉ cụm từ đã đăng ký khớp, **không bao
  giờ** là lời đã nói; so với chữ của bộ nhận dạng: chữ thường, bỏ dấu nháy,
  từ viết liền hay tách đều khớp ("goodnight" / "good night"), và từ cuối
  nghe được có thể thêm một "s" ("lamps" khớp "lamp"); pai-control chỉ ghi
  số đếm vào nhật ký, không ghi lời), `name.heard`, `sound.heard`, `touch`, `button`,
  `time`, `lamp.changed`.
- **`touch`:** một cú chạm đầu (`tap`, nhả nhanh) từ `controls/touch` và một
  cú vuốt đầu (`pet`, mỗi lần chạm một sự kiện, từ `controls/pet`) đến chương
  trình của bạn; loại `hold` chưa được tạo ra.
- **Hành động:** `express`, `gesture`, `look`, `move`, `play`, `joints`,
  `light`, `say`, `sound`, `stop`. `look`, `move`, `play` và `joints` cần một
  lease.
- **`say`:** lời được đọc đúng như gửi, qua dịch vụ giọng nói của đèn, phải
  dựng xong trọn câu trong 5 s với câu đến 120 ký tự, thêm 1 s cho mỗi 30 ký
  tự bắt đầu sau đó, tối đa 20 s; quá thời hạn thì bị từ chối
  (`tts_cache::render_within`, #7742).
- **Quyền:** `body`, `light`, `speak`, `look`, `hear`, `sound`; và `volume`
  (#8610): chỉ âm lượng loa (thao tác `volume`, trạng thái `volume`,
  `volume.changed`), không bao giờ phát tiếng; `speak` cũng bao gồm nó.
- **Không bao giờ qua cửa này:** khung hình camera (trừ với quyền `camera`,
  xem "Camera" bên dưới), âm thanh, bản ghi lời nói, dấu khuôn
  mặt hay tên.

## Đường truyền

- `wss://<đèn>.local:7731/v1`, tìm bằng mDNS `_lampos._tcp`, chứng chỉ tự
  ký của đèn, mà máy kiểm tra theo mã ghim (SHA-256) ứng dụng đưa kèm mã
  ghép đôi, trước khi gửi bất cứ thứ gì.
- Mỗi khung là một đối tượng JSON: yêu cầu `{"id":7,"op":"..."}`, trả lời
  `{"re":7,"ok":true}` hoặc `{"re":7,"ok":false,"error":{...}}`, sự kiện
  `{"ev":"...","at":"..."}`.
- **Ghép đôi** một lần cho mỗi máy: mã dùng một lần từ ứng dụng, kèm mã
  ghim chứng chỉ của đèn; không có ghép đôi nào thiếu mã ghim đó. `lamp pair`
  kiểm tra chứng chỉ trước, rồi gửi khóa Ed25519 công khai cùng bằng chứng
  (HMAC trên mã ghim, khóa và nonce). Bằng chứng sai thì kết nối bị đóng, và
  mỗi giây chỉ một lần thử trên cả đèn. **Hello** trên mỗi kết nối, ký bằng
  khóa đó, một lần cho mỗi kết nối.

## Token cho skill run

Trong một bản phát hành, công cụ đẩy skill và bộ nạp skill nhận cả
`lamp/pause` và `robot/pause` cho cùng một chủ đề, với cùng quyền đọc.

Trong một phiên bản, script cũ có thể kết nối qua
`/run/lampos-control/control.sock`. Cả môi trường chạy trực tiếp lẫn qua
gateway chỉ liên kết tệp này trong `/run` riêng. Hai đường dẫn dùng cùng
một mã cho lần chạy và không mở socket quản trị. Đèn ảo tạo liên kết
tương tự trong ảnh hệ thống cho lần chạy không có vùng gắn kết riêng.

Khi cấp token (`mint`, #6304, `task_yes::KeptYes`), `pai-control` tự băm
thư mục `/var/lib/pai/skills/<skill>`, hoặc, với tên không có ở đó, thư
mục của skill được đẩy lên `/var/lib/pai/skills-dev/<skill>`
(`task_yes::folder_of`). Chỉ cần có bất cứ thứ gì mang tên đó trong
`skills/` (thư mục, tệp hay liên kết) là skill được đẩy lên không bao giờ
thay chỗ nó; pai-skills và pai-tasks giữ cùng quy tắc đó. Một thư mục là
liên kết thì không bao giờ được băm. Token chỉ nêu các quyền khi
`task-yes.json` giữ lời đồng ý của chủ đèn cho đúng mã SHA-256 đó và các
quyền đó. Không có lời đồng ý, hay thư mục đã đổi từ khi đồng ý, thì bị từ
chối và không token nào được cấp. Lời đồng ý được giữ mà không có quyền nào
(một skill có mã không dùng gì của đèn, như skill mã do #6307 tạo) vẫn là
lời đồng ý: token của nó không nêu quyền nào (`"grants": []`), nên lần chạy
chỉ `hello` được, mọi thao tác cần quyền đều bị từ chối `no_grant`.

### Lần chạy thử của một lần tạo

(#8157, #8180) `{"mint": {"try": [QUYỀN...], "run": RUN_ID}}` cấp token cho bản nháp trước khi được giữ, dưới tên skill `make-try`, đánh dấu là chạy thử. Quyền là của chính bản nháp, mỗi quyền một lần, trong đó có camera và microphone (#8180: lượt thử có các quyền đã khai báo, như lần chạy thật); `net` bị bỏ (không phải quyền của token: pai-tasks cho lượt thử đường ra ngoài riêng), còn `skills` làm việc cấp token bị từ chối (`task_yes::try_grants_of`). Mỗi thao tác của lượt thử được làm thật trong phạm vi quyền của nó, đúng như lần chạy của một skill, trừ `say`: không thao tác nào bị trả lời từ bản giả hay bị từ chối vì là lượt thử, `service.write` được gửi tới pai-services (tắt khi dịch vụ liên kết tắt, như mọi lần chạy), và ghi chú nó giữ vẫn còn sau khi nó kết thúc. `say` của nó (nguyên văn hay diễn đạt lại) là thao tác duy nhất không được gửi đi: giọng giữ lượt của một lần tạo bằng giọng nói cho tới khi lần tạo trả lời, và lần tạo chờ lượt thử, nên một câu gửi tới giọng sẽ tự chờ chính nó cho tới khi lượt thử bị dừng sau 30 s. Lời của câu được kiểm như mọi `say` (có chữ, không ký tự điều khiển, tối đa `SAY_MAX_BYTES`, bằng `MOST_WORDS_BYTES` của giọng), nên câu giọng sẽ từ chối thì bị từ chối và không được đếm; câu được nhận thì được trả lời ngay, `{"to": "make"}`, với `done` là `finished`, và được đếm kèm lời của nó (`Parts::say_tried`), để người dùng nghe lời đó sau lần tạo, trong câu báo đã thử. Vì không bao giờ được nói trực tiếp, nó không bị giữ bởi giờ yên lặng của đèn (#9899); `sound` và `turn.start` của lượt thử thì có. Khi lần chạy kết thúc, `{"end": {"run": RUN_ID}}` trả lời `{"ended": BOOL, "said": N, "said_first": TEXT}`: `said_first` là lời của câu `say` đầu tiên được nói trọn của client lần chạy, trên một dòng, tối đa 120 ký tự (`parts::SAID_FIRST_CHARS`, `Parts::said_take_first`, #8180: điều lượt thử báo cho người dùng là nó đã làm), bỏ đi khi không có câu nào.

### Token cho skill run: lệnh ghi cố định

**Lượt chạy của một lệnh ghi cố định** (quyết định của
chủ đèn, 13/11): khi cấp token cho một skill không có lời đồng ý task nào mà
bước `[[do]]` duy nhất là một lệnh ghi cố định
(`pai_skills::service_write::fixed_write_of`, đọc từ thư mục của nó), token
nêu một quyền duy nhất, `-write` của dịch vụ của lệnh ghi
(`task_yes::KeptYes::fixed_write_grant`), và lượt chạy được đánh dấu, giữ
lệnh ghi đó như tệp của skill ghi trong suốt lượt chạy
(`runs::Run::fixed_write`, một `runs::FixedWrite`, `Debug` của nó không bao
giờ hiện nội dung). Ở đây không đọc lời đồng ý nào: lời đồng ý của chủ cho
lệnh ghi là của pai-services, khớp đúng nội dung lúc gửi. `service.write`
của lượt chạy đó mang `"fixed_write_run": "<run id>"` bên cạnh
(`services::Services::fixed_write`), nên pai-services chỉ gửi như lời đồng
ý đó, một lần mỗi lượt chạy, không bao giờ giữ chờ. Tác tử của lượt chạy
không bao giờ được cho biết lệnh ghi (lời nhắc của nó là argv và transcript
của Harness; P2 của Reviewer-lead trên #6824): một `service.write` không nêu
nội dung riêng nào (không trường nào, hoặc chỉ các trường bằng đúng của lệnh
ghi đã giữ, như `action`; `FixedWrite::covers`) được đưa lệnh ghi đã giữ, và
một lệnh nêu bất kỳ nội dung nào khác được chuyển tiếp đúng như đã hỏi, để
pai-services từ chối. Tắt thì việc cấp token cho skill như vậy là "the
owner hasn't said yes to this skill's task", như trước. Test:
`a_fixed_writes_run_is_minted_its_one_write_grant`,
`a_fixed_writes_run_names_its_run_to_lamp_services`,
`a_fixed_writes_contentless_call_is_given_the_skills_write`.

## Camera (`camera.snapshot`, `camera.stream`, #10152)

Với quyền `camera`, máy tính thấy những gì camera của đèn thấy. Chỉ mắt mở
camera; khi camera mở, mắt nói từng khung hình nó tạo ra trên topic
`camera/image` của bus (nguồn `eyes`, tệp `/run/pai-eyes-image/camera.jpg`,
25 khung hình một giây, 1280x960 trên sản phẩm). pai-control chỉ lấy ảnh từ
topic đó, không theo đường nào khác (quy tắc topic, #10152), và đọc tệp trong
thư mục của mắt, `--camera-image-folder PATH|off` (mặc định
`/run/pai-eyes-image`; `off`: không có camera). Tệp ảnh nhìn (sight file)
của mắt, `/run/pai-eyes/sight.jpg`, mà snapshot và luồng không nhị phân
từng đọc, đã bị bỏ, cùng cờ `--sight-file` của pai-control; pai-control tìm
cờ theo tên, nên dòng lệnh cũ còn truyền `--sight-file` thì cờ đó bị bỏ qua.
Socket riêng của mắt `/run/pai-eyes/frames.sock`, phần "tap" của mắt và
công tắc `PAI_EYES_FAST_STREAM` cũng đã bị bỏ.

- Nơi pai-control không thấy thư mục đó (unit ẩn nó đi) thì không có camera:
  cả hai thao tác bị từ chối ("the camera is not reachable from pai-control
  here"), `features` báo `camera: false`, và nhật ký nói vậy lúc khởi động.
- `camera.snapshot`: khung hình mới nhất mà bus giữ trên `camera/image`
  (`Topic::latest`, không đăng ký), qua cùng các bước kiểm như luồng nhanh
  (bên dưới), và được gửi nguyên như camera tạo ra: 1280x960 trên sản phẩm,
  khoảng 104 đến 136 kB, trong khi tệp sight trước #10152 là 320x240 và 12
  đến 20 kB. pai-control không giải mã hay mã hoá lại ảnh nào: thu nhỏ từng
  khung ở đó tốn nhiều CPU ở tốc độ của camera (bên dưới). Câu trả lời vẫn là `jpeg`, `bytes`,
  `age_ms`. Khung bị thay hoặc chưa trọn khi đang đọc được thử lại trong tối
  đa 100 ms (ở 25 khung một giây, lần đọc có thể rơi vào giữa lúc mắt đổi tên
  tệp và lúc nó báo), rồi mới bị từ chối "the frame was being written; ask
  again". Không có khung, khung đã hết hạn hoặc quá 1 s, hay không phải của
  mắt: "the camera is closed". Trước khi vòng đèn nháy dấu, chỉ tin nhắn được
  bus giữ được xem; tệp khung chỉ được mở sau khi vòng đèn báo đã
  vẽ dấu, nên một snapshot bị từ chối vì dấu không đọc khung nào.
- `camera.stream` chỉ đăng ký `camera/image` khi đang chạy. Với kênh nhị phân
  của server (sản phẩm luôn có), đó là luồng nhanh: mọi khung hình camera tạo
  ra, dưới dạng tin nhắn WebSocket nhị phân (câu trả lời có `fast: true`).
  Không có kênh đó thì mỗi khung mới được gửi thành sự kiện `camera.frame`
  (`jpeg`, `bytes`, `age_ms`, `fps_now`), nguyên như camera tạo ra, như
  snapshot. Khung hình bị bỏ qua theo `fps` thì không bao giờ được đọc.
- Mỗi khung hình được kiểm như ảnh "nhìn" của voice: do mắt nói (`eyes`),
  đúng tệp đó, chụp không quá 1 s trước, mở không theo liên kết, là tệp thường
  tối đa 512 KiB, một JPEG trọn vẹn có kích thước đúng như tin nhắn.
- Camera chạy ở một kích thước cho mọi bên đọc. Cả hai `size`, `640x480`
  (mặc định) và `1280x720`, đều nhận khung hình gốc của camera, 1280x960 trên
  sản phẩm: pai-control không giải mã hay mã hoá lại ảnh nào. Phần đầu mỗi
  khung hình cho biết `width`, `height` thật và `age_ms` (từ lúc chụp đến
  lúc gửi).
- Camera mở khi được hỏi (`--camera-opens-on-demand`, đèn bàn ảo của
  pai-sim): khi chưa có khung nào, pai-control vẫn xin dấu trên vòng đèn để
  camera mở, ở cả hai kiểu luồng; snapshot chờ tối đa 3 s cho khung đầu tiên.
- **Cái giá về riêng tư.** Để đọc tệp này, unit `pai-control.service` của
  sản phẩm không ẩn thư mục `/run/pai-eyes-image` như unit của mọi phần
  khác trừ mắt, pai-seen và voice (PM đã đồng ý: Queue c7688637392, quyết định 1).
  pai-control chạy với user `pai`, nên unit này có thể đọc mọi khung hình
  mắt ghi khi camera mở, không chỉ khi có luồng. pai-control chỉ đăng ký
  `camera/image` khi một máy có quyền `camera` đang mở luồng, và chỉ đọc tệp
  cho một snapshot (một khung, khung mới nhất bus giữ) hoặc khi luồng đó đang
  chạy, luôn cần quyền `camera` và không bao giờ khi đèn ở chế độ riêng tư
  (`camera::tests::camera_image_is_read_only_for_a_snapshot_or_while_a_stream_runs`).
  Điều kiện của quyết định là pai-control chỉ đọc tệp khi một luồng có quyền
  `camera` đang mở; lần đọc một khung của snapshot nằm ngoài câu chữ đó, nên
  việc này còn chờ quyết định của PM, đã hỏi trên pull request. Trước đây nó
  cũng có thể xin mọi khung hình từ socket của mắt bất cứ lúc nào; khi đó mắt
  ghi nhật ký từng bên đọc, còn việc đọc tệp này thì không được ghi nhật ký.
- Khi cập nhật, các phần được đổi lần lượt từng phần: pai-control mới với
  mắt cũ vẫn chạy (mắt cũ cũng nói `camera/image`); pai-control cũ với mắt
  mới (không còn tệp sight) từ chối mọi snapshot và mọi luồng không nhị phân
  là "the camera is closed" cho đến khi nó cũng được cập nhật.
- Việc thu nhỏ mỗi khung hình xuống 640x480 trong pai-control đã được thử
  rồi bỏ: trên lamp-6baf, ở 24 khung hình một giây, nó tốn 41,5% một lõi
  CPU, so với 4,4% của socket cũ của mắt và 7,0% khi gửi nguyên khung hình
  (kiểm tra trên đèn của #10547, 15/12; số đo trên máy Mac được giữ trong
  [kiểm chứng](../verification/control-camera-topic-20261214/README.md)).
  Ảnh nhỏ hơn sẽ đến từ chế độ 640x480 của chính camera, không phải từ
  pai-control.

## Ai thắng

Giới hạn an toàn của thân đèn, rồi người (tay trên đầu, công tắc riêng tư,
"stop", tạm dừng), rồi cuộc trò chuyện, rồi ứng dụng của chủ, rồi máy khách,
rồi đời sống riêng của đèn. Cuộc trò chuyện tạm dừng lease của máy khách; một
bàn tay hay "stop" chấm dứt nó.

## Giới hạn

Mọi cử động đi qua các giới hạn của `pai-body`, không bên gửi nào nâng được;
không có truy cập servo trực tiếp. Tốc độ cho mỗi máy khách: `joints` 20 lần
một giây, `gesture`/`move`/`play`/`look` một lần mỗi 2 giây, `light` 5 lần
một giây, `say`/`sound` 6 lần một phút và 60 lần một giờ, `express` một lần
một phút, tối đa 16 cụm từ, mỗi cụm tối đa 64 ký tự.

**Giờ yên lặng cho skill run (#7625):** `say` (trừ `say` của lượt chạy thử của một lần tạo, xem
dưới), `sound` và `turn.start` của một skill run trên run socket bị từ chối `quiet_hours` ("quiet hours: 22:00 to 07:00 local, a
skill's run", theo khung chủ đèn đặt) trong đúng khung giờ yên lặng mà
pai-skills và đường "told" đọc (`pai_local_time::quiet_window`, giờ yên
lặng chủ đèn đặt trong app, `/etc/pai/setup/quiet-hours`, đọc lại mỗi
lần), không bao giờ là khung riêng của pai-control, và cả khi chưa biết giờ
địa phương của đèn. Khi chủ đèn tắt giờ yên lặng (mặc định) thì run không bao
giờ bị từ chối vì nó, ở bất kỳ giờ nào, kể cả khi chưa biết giờ của đèn. Một run do trigger hay lịch hẹn không thể
nói lúc nửa đêm, và `say` của chính run ngay sau một yêu cầu bằng giọng nói
ban đêm cũng không: cổng của run không có khoảng mở. Riêng `say` của lượt
chạy thử của một lần tạo thì không bị giữ (#9899): nó không bao giờ được nói
trực tiếp, mà sau lần tạo, trong câu báo đã thử (#8180); nếu bị từ chối, mọi
lần tạo ban đêm có skill biết nói đều hỏng lượt thử. `sound` và `turn.start`
của nó vẫn bị giữ như mọi run. Câu trả lời ban đêm cho
một yêu cầu bằng giọng nói chỉ đến qua đường "told" (một run trả câu trả lời
về, với quyền `-read` qua Harness), nơi giữ giờ yên lặng và mở nó 5 phút sau
lúc hỏi ([tasks.md](../tasks.md)). Lời `hello` của run nói khung giờ trong
`limits` (`quiet_hours`: `{"from": "22:00", "to": "07:00"}`, hoặc `"off"` khi chủ đèn tắt giờ yên lặng, mặc định). Máy tính đã ghép đôi không có giờ yên lặng.

## Camera và dấu trên vòng đèn

Xem "The camera" trong [control.md](../control.md). Khi một máy tính xem
camera (`camera.snapshot`, `camera.stream`) hay nghe microphone, vòng đèn hiện
một chấm đỏ nhỏ, đứng yên ở điểm ảnh trên cùng (`light/mark`). Một khung hình
hay một khối âm thanh chỉ đi trong vòng 1 giây sau lời của vòng đèn rằng nó đã
vẽ dấu đó (`light/mark_drawn`, `camera::MARK_SHOWN_WITHIN`). Không có lời ấy
quá 1 giây thì stream dừng với `camera.ended` "the ring is not showing the
camera's mark".

Vòng đèn nói lời ấy sau mỗi khung hình nó vẽ có dấu, khi chấm còn thấy được
dưới mức trần sáng của vòng đèn (`ring_mark::visible`), tối đa mỗi 250 ms cho
mỗi máy tính, và chỉ cho máy tính mà lời xin dấu còn hiệu lực (`until_us` của
nó chưa qua). Nó vẫn nói tiếp, cùng nhịp và cùng các điều kiện đó, chừng nào
khung hình có dấu ấy còn là khung trên dải đèn và chưa có gì được ghi đè lên
(`pai_ring::GuardedRing::writes` không đổi). Điều này xảy ra khi một lượt mà
vòng đèn không hiện đang giữ đèn: câu của một người mà `PAI_SIMPLE_CALL` giữ
lại, hay âm thanh của một skill. Lúc đó không có khung nghỉ hay khung tín hiệu
nào được vẽ, nên khung cuối, cả chấm đỏ, vẫn sáng. Trong một lượt như vậy,
chấm đã ở trên dải đèn vẫn sáng đến hết lượt, kể cả khi mọi lời xin dấu đã hết
hạn; khi đó vòng đèn không nói lời nào về nó.

Khi khung ấy được giữ lại, vòng đèn chỉ nói tiếp cho máy tính có dấu của stream
đã nằm trong khung ấy và được gia hạn liên tục, không đứt quãng. Một máy tính
xin dấu lần đầu trong lượt ấy, hay xin lại sau khi lời xin đã hết hạn, và lần
nháy của một snapshot, đều không được nói gì cho đến khi một khung có dấu của
nó được vẽ. Stream ấy giữ khung hình lại trong giây đầu và dừng nếu lượt kéo
dài hơn, còn snapshot bị từ chối, như trước (snapshot của một máy tính đang
stream thì có lời của stream ấy, cùng một chấm).

Trước bản sửa này, vòng đèn im lặng suốt mỗi lượt như vậy. Trên lamp-6baf
(14/12, bản ổn định 20508, văn phòng ban ngày, 300 giây stream 640x480), vòng
đèn im lặng tới 12,6 giây qua 12 câu bị giữ, và stream bị dừng 33 lần. Với bản
sửa, lời ấy cách nhau nhiều nhất 252 ms qua 10 câu bị giữ, và không stream nào
bị dừng (lamp-vision-evals
`data/next-npu-topic-20261212/measure/ringmark-1214-1652-summary.txt`).

Quy tắc riêng tư không đổi: một khung đen do riêng tư hay do quyền hết hạn,
một lần mờ dần, một lần giảm sáng, hay bất kỳ khung nào không có chấm đều làm
lời ấy dừng, cho đến khi chấm được vẽ lại.

## Số lần đổi ghi chú cho bộ nhớ của chủ nhân (C157)

pai-control đếm mỗi `notes.set` hay `notes.delete` đã giữ của từng máy tính
(ô 15 phút, 25 giờ gần nhất, chỉ trong bộ nhớ, chỉ con số và thời điểm lần đổi
cuối, không bao giờ là khóa nào); thu hồi máy tính thì xóa con số. Socket của
chủ nhân trả lời `{"note_changes": {"since_unix_ms": N}}` cho riêng voice, chỉ
cho các máy tính mà tệp phụ `<state-dir>/paired-by.json` đánh dấu là ghép đôi
từ app của chủ nhân: `{"v": 1, "clients": {"c_…": {"by": "app", "paired_at":
<giây Unix>}}}`, tệp thường (không phải link), tối đa 64 KiB, 0600. Chỉ
`"by": "app"` được tính, và chỉ khi `paired_at` trùng với của máy tính trong
`clients.json`; mã `pai-control code` của người giữ máy là `"keeper"` hoặc
không có trong tệp. Bản dựng này chỉ đọc tệp; phía ghép đôi ghi nó, và bên ghi
chưa được làm, nên trên đèn sản phẩm chưa máy tính nào được đếm cho đến khi nó
có. `PAI_SERVICE_RECORDS_SDK` của voice bật trong bản sản phẩm từ 27/11. Chi
tiết ở [control.md](../control.md), "Notes", và memory-days.md.

## Công cụ của app (`app.call`, #8406)

`hello` trên socket của app trả thêm `"tools": true`. Lệnh gọi của model tới một công cụ của app
đến dưới dạng sự kiện `{"ev":"app.call","call","name","args"}`; app trả lời bằng op `app.answer` (`{"call", "result"}`, một
object JSON tối đa 2.048 byte, hoặc `{"call", "error"}`, một dòng tối đa 200 ký tự), được đáp `{"ok":true,"taken":bool}`.
Sau 4,5 s không có trả lời, pai-control gửi `{"ev":"app.call.stopped","call","why":"timeout"}`. Schema
(`control.schema.json`: `app_event`, `app_request`, `tools` và `taken` của reply) liệt kê chúng, nên hai SDK nhận
`lamp.on("app.call")`, `lamp.answer(...)` và `lamp.tools` ([control.md](../control.md), [apps.md](../apps.md)).

Xem [vòng đời bộ công cụ phát triển](developer-kit-product_vi.md) về lựa chọn dùng chung, updater cấp 14 và phục hồi khi lỗi.

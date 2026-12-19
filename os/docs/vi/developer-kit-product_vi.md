# Vòng đời bộ công cụ phát triển trong sản phẩm

Trên macOS và Linux, `sdk/start.sh` cài CLI và liệt kê tên robot ở gần. Bạn tự chọn robot, yêu cầu cử chỉ hoặc khởi động trình mô phỏng. Chạy `pai use lamp-1a2b` với tên trên nhãn robot, hoặc thử `pai sim --background` rồi chạy `pai mirror`. Nếu cửa sổ dòng lệnh hiện tại không tìm thấy CLI vừa cài hoặc tìm thấy một bản khác trước, trình cài đặt sẽ in lệnh cập nhật PATH trên một dòng riêng. Nếu không tìm thấy robot, các lệnh chạy trình mô phỏng sẽ xuất hiện ngay sau thông báo đó.

Sau khi thiết lập, robot mở cổng 8765 cho SDK công khai trên mạng nội bộ.
Mọi máy tính cùng mạng đều có thể dùng SDK và triển khai chương trình
mà không cần ghép đôi, xác nhận trên robot hay thao tác trong ứng dụng.
Hãy dùng mạng đáng tin cậy. Trên máy tính cùng mạng, chạy `pai robots`
và `pai doctor`. Cổng TLS 7731 cũng mở mặc định nhưng vẫn yêu cầu
ghép đôi và cấp quyền.

Trước khi trả lời HTTP hoặc nâng cấp kết nối WebSocket, Bridge kiểm tra
đường mạng như Control. Bridge chấp nhận kết nối nội bộ trên máy và các
máy cùng mạng Ethernet hoặc Wi-Fi vật lý kết nối trực tiếp. Chỉ có địa chỉ
IP riêng thì chưa đủ. Trình duyệt vẫn phải qua bước kiểm tra nguồn gốc.

Công tắc **Connect SDK** trong ứng dụng (`control.set`) đóng hoặc mở lại
cả hai cổng. Tài khoản root có thể dùng `pai-setup kit off` và `pai-setup kit on`
để đổi cùng lựa chọn. Trình mô phỏng mặc định bật bộ công cụ.

Lựa chọn duy nhất nằm ở `/etc/systemd/system/pai-control.service.d/developer.conf`.
Khi cài mới, nếu đường dẫn đáng tin cậy và chưa có tệp thì mặc định bật.
Khi chuyển từ bản 21233 hoặc 21434, thiếu tệp cũ có nghĩa là tắt vì hai
bản này xóa tệp khi người dùng tắt quyền truy cập. Tác vụ ghi nhận việc
thiếu tệp và ghi rõ trạng thái tắt trước khi Bridge có thể chạy. Nếu đã
bật thì vẫn giữ bật. Khi hoàn tác, tác vụ chỉ gỡ thiết lập trùng khớp
và khôi phục tệp cũ hoặc trạng thái không có tệp. Khi có `developer.pending` nhưng
thiếu tệp lựa chọn, cổng vẫn đóng trong quá trình phục hồi.
Khi tắt, nội dung tệp là `[Service]\nEnvironment=PAI_CONTROL=off\n`.
Nội dung cũ `[Service]\nEnvironment=PAI_CONTROL=on\n` vẫn hợp lệ.
Khi có tệp, `pai_msgs::kit::on()` yêu cầu tệp thường thuộc root, quyền 0644,
trong thư mục thuộc root quyền 0755. Thư mục systemd cha cho phép đi qua
nhưng chỉ root được ghi. Tệp không đọc được, liên kết tượng trưng, sai quyền,
sai chủ sở hữu hoặc nội dung không hợp lệ đều chặn truy cập.
`pai_update::developer::on()` dùng cùng phép kiểm tra. Cờ cũ `/etc/pai/kit/on`
và biến môi trường không thể ghi đè lựa chọn này.

Khi đã cài kit, ứng dụng và lệnh của ban tổ chức dùng chung thao tác dưới
khóa updater, hoàn tất rồi mới báo thành công: dừng Bridge trước, ghi lựa chọn
vào `developer.conf` bằng thao tác nguyên tử, tải lại systemd, khôi phục Eyes/Tasks vốn đang chạy,
khởi động lại Control, cuối cùng khởi động Bridge nếu bật. Tắt cũng xóa lựa
chọn local agent như Connect SDK trước đây. Control tiếp tục phục vụ socket
nội bộ của sản phẩm khi cửa mạng đóng. Bật lại không đổi gì nếu Bridge đang
chạy; Bridge đã dừng được khởi động lại. Tắt luôn dừng Bridge còn sót. Khi
chưa cài kit, ứng dụng giữ đường chạy chỉ đổi Control như cũ. Cả bật và tắt
đều lấy khóa updater trước khi kiểm tra kit đã cài, giữ khóa qua ghi và
khởi động lại Control cũ. Kit được cài trong lúc chờ sẽ dùng thao tác kit;
updater giữ khóa quá 8 giây thì từ chối, không thay đổi. Lệnh tổ chức
vẫn yêu cầu effective uid0 trước khi ghi và không nhận đường dẫn thay thế.

`pai-setup kit check` chỉ đọc, không cần root. Bridge chạy bằng `pai` trong
`pai-parts.slice`. Unit yêu cầu `/var/lib/pai-setup/done` và chạy
`ExecCondition=/opt/pai/setup/current/pai-setup kit check` để kiểm tra
trạng thái trước khi khởi động. Không bắt buộc có tệp cấu hình.

Bridge chạy chương trình mà bất kỳ ai trong mạng của đèn deploy, bằng `pai`,
cùng user với các phần khác, nên unit của nó ẩn đường dẫn tới mọi trạng thái,
cài đặt và thông tin xác thực của phần khác (`InaccessiblePaths=`): trạng thái,
cài đặt, thư mục runtime riêng, credential và đường dẫn ghi được của từng unit sản phẩm,
các thư mục riêng do tmpfiles tạo, mọi thứ bản reset xóa, cùng thư mục home và
khóa của các agent. Nó giữ bus, các socket mà dịch vụ của nó gọi, thư mục
`camera/image` của Eyes, kho riêng của nó, các thư mục skill của đèn (chỉ đọc)
và developer.conf.

Từ #10152, `camera/jpeg` là khung hình `camera/image` mới nhất của Eyes, Bridge
đọc từ `/run/pai-eyes-image/camera.jpg` với các kiểm tra của pai-control
(tin nhắn của Eyes, chưa hết hạn, chụp trong vòng 1 s, file không phải link,
tối đa 512 KiB, JPEG tuần tự trọn vẹn đúng kích thước tin nhắn nói, chưa bị
thay từ đó) và gửi nguyên khung như camera tạo ra, không giải mã hay mã hóa
lại (1280 x 960 trên sản phẩm), tối đa 5 khung một giây, chỉ khi có client đăng
ký. Thu nhỏ mỗi khung còn 320 điểm ảnh ngang trong DCT của libjpeg-turbo (p50
2,2 đến 2,5 ms một khung trên M1 Max của nhóm build, với 5.956 khung đã ghi:
`docs/verification/eyes-sight-gone-20261215/`, hướng không chọn) sẽ tốn khoảng
5 đến 6 điểm phần trăm của một core trên đèn ở 5 khung một giây, một ước tính
từ lần kiểm tra trên đèn của #10547, nơi việc thu nửa mỗi khung trong
pai-control tốn 41,5% một core so với 7,0% khi chuyển nguyên (khoảng 15 ms
một khung, gấp khoảng 5 lần thời gian trên Mac). Đổi lại, nhà phát triển nhận
khung khoảng 104 đến 136 kB (trung bình của hai bản ghi,
`docs/verification/control-camera-topic-20261214/`), trong khi 320 điểm ảnh
ngang là 11 đến 17,5 kB, nên khoảng 0,7 đến 0,9 MB/s base64 tới máy của họ ở 5
khung một giây; `lamp.thumbnail` giải mã nhiều dữ liệu hơn nên tốn hơn ở phía
họ; `"picture": true` của một agent nhận khung đầy đủ. Cái giá về quyền riêng
tư: unit không còn ẩn thư mục đó. Nó chạy bằng `pai` và, khi Connect SDK
bật, chạy chương trình mà bất kỳ ai trong mạng của đèn deploy, nên nó đọc được
mọi khung hình camera mà Eyes ghi khi camera mở, ở kích thước đầy đủ, trong khi
trước đây nó chỉ đọc được ảnh tĩnh 320 điểm ảnh ngang của Eyes. Bridge gửi
đúng những gì mọi chương trình như vậy vốn đã đọc được.

PM đã đồng ý (bình luận Queue/PR c7719145864, phán quyết 2: kit mở hoàn toàn,
và Connect SDK là công tắc duy nhất của nó), với ba điều kiện
mà Bridge giữ ở mỗi lần nhìn camera, theo thứ tự này
(`sdk/bridge/src/feeds.rs`; chú thích của unit nêu tên các test):

- **Kit bật.** Được hỏi trước mọi thứ: công tắc Connect SDK, developer.conf,
  được kiểm như pai-control và bước kiểm của Setup kiểm (`pai_msgs::kit`).
  Khi tắt, Bridge không đọc gì (cả tin nhắn `camera/image` lẫn file của nó),
  không gửi gì và không xin dấu nào. Một trình mô phỏng chỉ công tắc riêng
  bằng `--kit-flag FILE` (file của chính user chạy Bridge, như pai-sim ghi
  cho pai-control của nó); unit sản phẩm không bao giờ truyền cờ này.
- **Không ở chế độ riêng tư**, như pai-control xét: lease `voice/privacy`
  được giữ nói không cho thu hoặc công tắc đang đóng, hoặc đã được nói từ 1 s
  trở lên (Voice bị treo), là riêng tư. Khi đó Bridge không đọc, không gửi và
  ngừng gia hạn dấu trên vòng đèn. Một đèn chưa từng nói lease nào (không có
  privacy worker) thì không riêng tư.
- **Vòng đèn cho thấy camera đang được dùng** khi có bất kỳ client nào đọc,
  như với luồng camera của một máy tính: Bridge xin `light/mark` (loại
  `camera`, nguồn claim `bridge:camera`, ưu tiên skill, giữ 2 s) mỗi giây khi
  có client đăng ký `camera/jpeg`, và chỉ đọc và gửi một khung trong vòng 1 s
  kể từ `light/mark_drawn` của vòng đèn cho `bridge:camera`. Nó đóng khi lỗi:
  giây đầu bị giữ lại trong lúc vòng đèn bắt đầu vẽ, và nếu vòng đèn không bao
  giờ nói đã vẽ dấu thì camera không được đọc trong khi Bridge vẫn tiếp tục
  xin. Khi client cuối cùng rời đi, dấu tắt trong vòng 2 s.

Bridge cùng các app chia sẻ `MemoryMax=1G`, `TasksMax=512`,
`CPUQuota=200%`, chỉ socket Unix và IP, với module, control group và đồng hồ
của kernel được bảo vệ. Test
`the_bridge_reaches_no_other_parts_state_config_or_credentials` của crate
updater thất bại khi đường dẫn trực tiếp của một unit sản phẩm khác vẫn với
tới được. `OOMPolicy=continue` giữ các process còn sống chạy sau khi OOM kill;
nó không chọn process bị dừng hay cấp ngân sách bộ nhớ riêng cho mỗi app.

Chỉ giới hạn đường dẫn mount chưa cô lập process khác cùng user `pai`:
`/proc/<pid>/root` có thể cho thấy mount của process đó. Vì vậy unit sản phẩm
truyền `--app-namespaces` cho Bridge: mỗi chương trình deploy chạy trong user,
mount và PID namespace riêng, có `/proc` riêng, dùng `unshare` của util-linux
như các agent của đèn. ID được map về chính nó; chương trình vẫn truy cập
mạng, Bridge và thư mục riêng, còn `/proc` chỉ liệt kê process của nó.
Bootstrap chuyển tiếp tín hiệu dừng và báo tín hiệu N bằng mã 128 + N;
Bridge đổi mã đó về tín hiệu N. Tùy chọn mặc định tắt ngoài đèn; nếu được yêu
cầu mà không tạo được namespace, chương trình không chạy ngoài namespace.

Không đặt `RestrictSUIDSGID` vì thư mục topic của bus cần bit set-group-ID.
Không đặt `ProtectKernelTunables` vì mount `/proc` của nó có thể ngăn user
namespace không đặc quyền mount `/proc` riêng.

`robot/socket` của Bridge chỉ tới được các stream socket của chính kit, những
socket mà các dịch vụ khác của nó gọi (`voice/say`, `actions/call`,
`skills/call`, `schedule/call`, `eyes/who`, `tasks/call`, `think/fast`); mọi
đường dẫn khác bị từ chối trước khi kết nối. Các socket helper của root (khởi
động lại, Wi-Fi, khóa riêng, đổi cài đặt, quản lý app) cũng bị ẩn khỏi unit, và
test của crate updater yêu cầu đường dẫn lắng nghe của mọi socket unit sản phẩm
đều bị ẩn hoặc được giữ lại kèm lý do. Chỉ một đường dẫn được giữ lại:
`/run/pai-skills-manage` của helper quản lý skill, nơi `skills/push`,
`skills/list` và `skills/remove` của Bridge gọi tới. Helper đó chỉ nhận từ
bridge ba yêu cầu của kit, và chỉ khi Connect SDK bật (docs/skills.md, mục
"Skills pushed from the developer kit").

Mắt cũng kiểm tra người gọi theo cách đó (eyes.md, mục "Who is
there", phần ai được hỏi): chúng nhận `eyes/who` của bridge, một lời gọi trên
`eyes/who` của bus (#10152), và một dòng `robot/socket` gửi tới socket who
của chúng, từ `pai-bridge.service` chạy bằng `pai`,
chỉ khi Connect SDK bật (đọc lại ở mỗi yêu cầu), và chỉ bốn yêu cầu mà kit mô
tả: `remember` (cả dạng `one_face` của nó, vốn chỉ thu hẹp cách giữ khuôn
mặt), `forget`, `list` và `who`. Chương trình do kit triển khai chạy
trong unit của bridge và được nhận như bridge. Khi kit tắt, hoặc với mọi yêu
cầu khác (khuôn mặt từ ảnh và các câu hỏi về nó, danh sách tên đang chờ, lời
đồng ý của khách), mắt trả lời `{"error":"authority"}`.
Mắt chỉ kiểm tra rằng chính bridge hỏi, không kiểm tra ai đã hỏi bridge: khi kit
bật, bất kỳ ai tới được cổng của bridge (8765, không cần ghép đôi), hay bất kỳ
tiến trình nào trên lamp làm được điều đó, đều có thể nhờ bridge ghi nhớ, quên,
liệt kê và hỏi ai đang ở trước lamp.

Marker phục hồi là
`/etc/systemd/system/pai-control.service.d/developer.pending`, được ghi bền
trước khi dừng dịch vụ và chỉ nhớ Eyes/Tasks vốn đang chạy. Marker không hợp
lệ hoặc nêu reader lạ được coi như cả Eyes và Tasks đã bị dừng: lần đổi sau
khôi phục cả hai, ghi lại marker và xóa nó khi thành công, nên marker không bao
giờ chặn app, CLI hay việc phục hồi. Nếu đổi lỗi, đóng cùng lựa chọn và cửa
local agent, thử đóng mọi reader rồi giữ nợ phục hồi. Vòng updater sau thử phục
hồi về tắt trước khi tải cập nhật. Nếu phục hồi lỗi, hoặc trước rollback thường
không đọc được marker hay lỗi đọc trạng thái, vòng chỉ đóng kit: ghi trạng thái tắt,
xóa lựa chọn local agent và dừng Bridge. Control chỉ đọc lựa chọn khi
khởi động. Chỉ thay đổi tệp trên đĩa không thể đóng cổng mạng đang mở.
Nếu Control chưa khởi động lại với thiết lập mới trong vòng này, trình cập nhật
tải lại systemd và khởi động lại Control với cổng mạng đóng, vẫn giữ các socket
nội bộ. Chỉ dừng Control khi không xác nhận được việc đóng cổng, chẳng hạn khi
tải lại thất bại. Một vòng sau sẽ khởi động lại Control. Eyes và Tasks không đọc lựa chọn từ môi trường và không bao giờ bị bước
này dừng, nên phục hồi lỗi nhiều vòng liền vẫn
để Eyes, Tasks và Control chạy sau mỗi vòng. Phần nào bị chính rollback của lần
đổi lỗi dừng sẽ chạy lại ở lần phục hồi thành công kế tiếp. Vòng giữ nợ, ghi log
nếu đóng chưa xong, rồi vẫn tải và áp dụng cập nhật để bản sửa có thể tới. Reader
không chạy chỉ được bật lại khi marker ghi nợ khôi phục của nó, hoặc marker
không hợp lệ yêu cầu khôi phục cả hai. Lỗi đọc trạng thái khi
app/CLI đổi không đổi gì. Chỉ báo thành công và
xóa marker sau khi hoàn tất. Fixture kiểm tra bật, tắt, đổi liên tiếp khi đang
chạy, khóa và phục hồi lỗi. Mục tiêu từ yêu cầu tới hoàn tất dưới 10 giây; chưa
đo systemd/thiết bị thực ở đây.

Cài đặt, nâng cấp và rollback giữ lựa chọn Connect SDK hiện có; không tạo
hoặc nhập công tắc thứ hai. Chỉ xóa liên kết cũ đã biết
`developer-kit.conf -> ../pai-control.service.d/developer.conf`, không tạo
liên kết mới. Giữ nguyên/từ chối cấu hình bên ngoài và vẫn dọn liên kết khác.
Ghi nợ tải lại trước; installer không tự khởi động dịch vụ. Runtime và unit
Bridge mới đọc lựa chọn Connect SDK ở lần khởi động sau.

Lỗi liên kết thiếu đích ban đầu thuộc công cụ đọc hệ thống tệp. Trong systemd
v252, [bộ nạp drop-in](https://github.com/systemd/systemd/blob/v252/src/core/load-dropin.c#L90-L110)
gọi [config_parse](https://github.com/systemd/systemd/blob/v252/src/shared/conf-parser.c#L271-L284),
ghi ENOENT ở mức debug rồi trả về 0. Liên kết .conf thiếu đích không thêm
thiết lập và tự nó không làm lỗi nạp unit. Vòng đời mới bỏ hẳn sự phụ thuộc này.

Kế hoạch reset sản phẩm kết hợp có 68 đường dẫn, trong giới hạn 96; vẫn giữ
việc xóa toàn bộ thư mục người dùng và các dấu lưu của Voice từ #9332. Hash mới
được đăng ký và mọi hash kế hoạch đã phát hành trước đó vẫn được chấp nhận.

Đặt lại đèn khôi phục mặc định cho lần thiết lập tiếp theo. Thao tác này
dừng `pai.target`, gồm Bridge, rồi xóa developer.conf,
developer.pending, lựa chọn local agent, thư mục cũ `/etc/pai/kit` và toàn
bộ kho `/var/lib/pai-bridge`. Unit tạo kho bằng `StateDirectory`, quyền0700,
và dùng `PAI_BRIDGE_APPS=/var/lib/pai-bridge/apps`.

Bản phát hành có Bridge yêu cầu updater cấp 14 vì danh sách sản phẩm của
updater cũ chưa có Bridge. Mã kit nằm dưới `sdk/`: `bridge`, `mirror`, `product`.
Công bố camera, endpoint think/fast của Tasks và helper skills là các phần
triển khai riêng, phải dùng kiểm tra Connect SDK chung. Công tắc riêng tư, tắt tiếng,
quyền camera và giới hạn cơ cấu chấp hành vẫn có hiệu lực. Kit không tự cấp
quyền camera hoặc tạo chủ sở hữu camera thứ hai.

Skill từ kit: khi Connect SDK bật, helper quản lý skill (skills manage helper)
cũng nhận ba yêu cầu kit của Bridge (install_kit, list_kit, remove_kit). Helper
kiểm tra `pai_msgs::kit::on()` ở mỗi yêu cầu và từ chối khi kit tắt. Bridge
kiểm tra và đóng gói skill với đúng môi trường của pai-skills.service sản phẩm,
và đặt mỗi gói vào /var/lib/pai-bridge/skills. Skill từ kit vẫn được cài và
tiếp tục chạy khi tắt kit; ứng dụng gỡ được chúng, như `lm skill rm` khi kit
đang bật. Quy tắc chi tiết ở docs/skills.md, mục "Skills pushed from the
developer kit".

Kiểm tra trên máy phát triển không chứng minh độ trễ, dữ liệu công bố, socket
sẵn sàng hay thu hồi riêng tư trên thiết bị. Bridge bản đầu chưa hỗ trợ
`--version`. `memory/call` vẫn bị từ chối rõ ràng; socket 0600 thuộc
pai-memory. Không đổi quyền memory và không tính dịch vụ này là đã kiểm
chứng tích hợp thành công.

Bản xuất chẩn đoán đếm các dòng nhật ký Bridge bị bỏ qua dưới `pai-bridge`
trong `left-out.json`, khớp danh sách unit sản phẩm. Nội dung các dòng này
vẫn bị loại bỏ.

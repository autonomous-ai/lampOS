# Những tên mới trên đèn

Ngày 18 tháng 12 năm 2026 · [English](../renamed-build.md)

**Nếu bạn dùng đèn, không có gì thay đổi.** Đèn vẫn hoạt động như trước và giữ nguyên tên trên mạng. Bạn không cần đổi tên gì cả.

## Nếu bạn viết phần mềm cho đèn

Xem [lệnh vận hành, đường dẫn mô hình và cách kiểm thử](installed-programs_vi.md) theo từng công việc.

Khi viết phần mềm mới, hãy dùng tên mới. `pai` chỉ phần mềm, `robot` chỉ thiết bị và `lamp` vẫn là tên sản phẩm.

Trong kho mã này, bước kiểm tra `lampOS old names` (`.github/scripts/old-names.py`) báo lỗi một pull request khi một tệp có thêm tên cũ `LAMP_`, `lamp_msgs/`, `/opt/lampOS`, `/etc/lampOS`, `/run/lampos-`, `/var/lib/lampos-` hoặc `/var/lib/lampOS` nhiều hơn số tên cũ mà thay đổi đó gỡ đi. Tên cũ chỉ được giữ ở nơi cần đến chúng: mã chuyển đổi của trình cập nhật, bảng đổi tên cũ sang mới của bus, cơ chế dự phòng của `pai-env`, mã kiểm thử và dữ liệu mẫu, bản ghi lại từ đèn và các dòng lịch sử có ghi ngày trong tài liệu. Trên `main`, bước này báo số tên cũ còn lại ở từng khu vực.

**Trong một phiên bản, bạn vẫn dùng được mọi tên đã công bố trước đây cho các thiết lập, chủ đề, kiểu thông điệp, biến chỉ đường dẫn socket của thư viện hỗ trợ tập lệnh và công cụ của tác nhân AI.** Hãy cập nhật các tích hợp của bạn trong thời gian này. Nếu tập lệnh khởi động dịch vụ hoặc đọc tệp trực tiếp, hãy cập nhật các lệnh và đường dẫn đó khi nâng cấp.

| Ví dụ | Tên cũ | Tên mới |
| --- | --- | --- |
| Chương trình giọng nói | `lamp-voice` | `pai-voice` |
| Dịch vụ giọng nói | `lamp-voice.service` | `pai-voice.service` |
| Dịch vụ cổng OpenClaw | `lamp-openclaw-gateway.service` | `pai-openclaw-gateway.service` |
| Thư mục chương trình | `/opt/lampOS` | `/opt/pai` |
| Thư mục cấu hình | `/etc/lampOS` | `/etc/pai` |
| Thư mục dữ liệu | `/var/lib/lampOS` | `/var/lib/pai` |
| Biến môi trường của bus | `LAMP_BUS_ROOT` | `PAI_BUS_ROOT` |
| Chủ đề về tình trạng thiết bị | `lamp/health` | `robot/health` |
| Kiểu thông điệp về tình trạng thiết bị | `lamp_msgs/Health` | `pai_msgs/Health` |
| Biến chỉ đường dẫn socket điều khiển của tập lệnh | `LAMP_CONTROL_SOCKET` | `PAI_CONTROL_SOCKET` |
| Công cụ để tác nhân AI điều khiển ánh sáng | `lamp_light` | `robot_light` |

Khi chuyển đổi, trình cập nhật đặt quyền cho tệp và thư mục mới ngay cả khi chạy với `umask 077`. Thư mục mới chứa cấu hình bổ sung của systemd và kỹ năng đi kèm dùng quyền `0755`, còn tệp công khai trong đó dùng `0644`. Thư mục tạm riêng dùng `0700` và tệp tạm riêng dùng `0600`. Các thư mục cấu hình bổ sung của systemd có sẵn giữ nguyên quyền.

Trong lúc chuyển đổi, khi cả hai phiên bản đã dừng, trình cập nhật đổi đường dẫn đến tệp thông tin xác thực và tệp chỉ dẫn trong `provider.json` và `second.json` của Voice. Trình cập nhật cũng đổi đường dẫn đến danh mục biểu cảm và sơ đồ chân điều khiển trong `robot.toml`. Kế hoạch đặt lại vẫn dùng cờ cập nhật tự động chung ở vị trí cũ. Chú thích trong tệp môi trường của Store được giữ nguyên. Trình cập nhật không mở các tệp mà đường dẫn trỏ tới. Khi quay lại, trình cập nhật đổi ngược đường dẫn trong cấu hình hiện tại trước khi kiểm kê lại, giữ nguyên các chỉnh sửa sau lần chuyển đổi. Nếu đĩa đầy trước bước này, khi cô lập dữ liệu gặp lỗi, trình cập nhật giải phóng vùng dự phòng và thử đổi lại đường dẫn trong lúc các dịch vụ ghi dữ liệu vẫn dừng. Trình cập nhật vẫn kiểm tra dấu xác thực ban đầu trước khi mở lại các dịch vụ cũ.

Với các biến môi trường đã đổi tên, giá trị của biến `PAI_` được ưu tiên ngay cả khi để trống. Chương trình chỉ đọc biến `LAMP_` khi chưa đặt biến mới.

Trong tập lệnh của kỹ năng, hãy gọi `await Lamp.local()` mà không truyền đường dẫn. Đèn đặt cả hai biến trỏ đến cùng một socket tại `/run/pai-control/control.sock`. Nếu bạn truyền `path`, thư viện dùng đường dẫn đó và bỏ qua cả hai biến. Trong một phiên bản, đường dẫn cũ `/run/lampos-control/control.sock` cũng trỏ đến cùng socket đó trong môi trường chạy riêng của kỹ năng.

Nếu kết nối trực tiếp với cầu nối WebSocket, hãy gửi trường tiêu đề `X-PAI-Names: robot` để thấy tên mới. Nếu không gửi trường này, bạn sẽ thấy tên cũ. Mỗi chủ đề chỉ xuất hiện một lần trên mỗi kết nối.

Trình cập nhật giữ nguyên tên và đường dẫn, kể cả `lamp-update` và `/opt/lampOS/update`. Tập lệnh Python vẫn dùng `import lampos`.

Việc di chuyển ngoại tuyến giữ liên kết tương đối trong từng thư mục Codex,
Claude, OpenClaw, Hermes và Tasks. Trình cập nhật kiểm tra toàn bộ chuỗi
mà không đi theo liên kết trên đĩa. Liên kết tuyệt đối bên trong thư mục
Hermes gốc được đổi thành đường dẫn tương đối trong kho mới. Nhật ký
lưu cả hai cách viết để trả lại liên kết chưa sửa. Vòng lặp, đường dẫn ra ngoài, thay đổi
chủ sở hữu hoặc nhãn SELinux và thuộc tính không hỗ trợ đều chặn chuyển
đổi. Các kho riêng khác vẫn từ chối liên kết tượng trưng.

Chỉ Hermes được có tệp thường với nhiều liên kết cứng. Mọi tên của cùng
inode phải nằm trong một kho. Đổi tên giữ nguyên inode và các tên
liên kết. Trình cập nhật kiểm tra cả nhóm lẫn nội dung. Thiếu tên hoặc có
liên kết ra ngoài kho sẽ chặn thao tác.

### So sánh máy ảo trước khi thử chuyển lại

Dùng bản sao thử nghiệm `lamp-f3a7` đã tắt máy sau khi xác nhận trình cập
nhật trên bản 21233 hoặc 21434. Trên máy Linux, gắn toàn bộ hệ thống tệp gốc
của máy ảo ở chế độ chỉ đọc, không gắn thêm bên trong. Chạy từ thư mục gốc
kho mã với Python 3.10 trở lên và SQLite 3.42 trở lên có FTS5. Lưu biên nhận
và báo cáo riêng cho mỗi lần ngắt ở nơi kín bên ngoài máy ảo. Ghi nhận trước
lần thử đầu. Sau khi khôi phục và tắt máy, so sánh trước lần thử thứ hai
trên chính bản sao đó.

```sh
python3 os/tools/guest_inventory.py capture "$MOUNT" "$RECEIPT"
python3 os/tools/guest_inventory.py compare "$MOUNT" "$RECEIPT" --report "$REPORT"
```

Mã 0 nghĩa là đã ghi nhận hoặc mọi mục đều khớp. Mã 1 báo khác biệt, kể cả
thư mục thừa, biên nhận mới hoặc nhật ký mới. Mã 2 báo bằng chứng thiếu hoặc
không hợp lệ. Dừng khi mã khác 0. Công cụ so sánh nội dung tệp, đích liên kết,
nhóm liên kết cứng, loại mục, số thiết bị, quyền, chủ sở hữu, nhóm và thuộc
tính mở rộng. Không so sánh thời gian, số inode và khối cấp phát. SQLite
dùng bản sao tạm của kho bộ nhớ kèm nhật ký hoặc WAL để kiểm tra tính toàn
vẹn, khóa ngoại và FTS5. Công cụ so sánh lược đồ và từng hàng có phân biệt
kiểu dữ liệu của mọi bảng, kể cả bảng chỉ mục tìm kiếm. Nếu chỉ khác chỉ mục
vẫn cần xem xét. Chỉ chia sẻ JSON tổng hợp. Báo cáo riêng có đường dẫn và
mã băm. Kết quả khớp chưa chứng minh lỗi đã xảy ra hay lần thử lại thành công.

### Ngắt tại từng lần ghi nhật ký trên máy thử

Sau khi cả hai lượt S1 đạt, chỉ dùng máy ảo ARM64 cách ly, có thể bỏ đi,
với bộ thử đã ký. Không gây lỗi trên đèn. Trong `os/tools`, chạy
`python3 guest_cuts.py plan` để liệt kê 284 trường hợp. 38 lượt đầu ngắt điện
tại từng mốc nhật ký của bản 21233 với cả Hermes và OpenClaw. Kiểm tra
tệp chạy và dịch vụ gateway của cả hai trước khi chuyển, ghi
`both_agents=true` trong sự kiện boundary. Không yêu cầu bật gateway.
Mỗi bản gốc có
12 lần ghi khi chuyển và 26 lần ghi khi quay lại, mỗi lần xét bốn loại lỗi.
`python3 guest_cuts.py unsupported` liệt kê riêng 36 trường hợp không còn
thao tác để gây lỗi sau kept hoặc outcome. Chỉ ngắt điện tại hai mốc này.
Phân biệt Reversed còn dữ liệu và đã dọn. Khi quay lại sau ghi, theo dõi
CopyBack, Replacing và Pruning. Nếu đi thẳng tới Restoring thì không tính
ba mốc đó là đã thử.

Mỗi bản gốc còn có `incomplete-old-state-full`. Dừng sau new-state, chạy
quay lại rồi làm đầy đĩa khi vừa ghi trạng thái cũ. Phải còn biên nhận mở.
Mọi sự kiện injected, recover và retry ghi `product` gồm trạng thái
`legacy`, `candidate` và cờ `pending`. Chỉ lampos.target được hoạt động
sau lỗi và khôi phục, chỉ pai.target trước khi hoàn tác kept và sau thử lại.
Không chấp nhận cả hai cùng chạy hoặc cùng tắt. Kiểm tra trước khi khởi
động lại để tránh che lỗi. Chênh lệch byte của riêng tệp SQLite chính
chỉ dùng chẩn đoán nếu toàn bộ bảng, tính toàn vẹn và siêu dữ liệu đều đạt.

Công cụ theo dõi đổi tên tệp, dừng tiến trình con, đồng bộ
thư mục nhật ký rồi kiểm tra bản phát hành và bản ghi tiếp theo. Dấu xác
nhận đồ thị và tài khoản phân biệt ba lần ghi Verified. Nếu mất sự kiện
hoặc nhiều sự kiện gộp lại thì chưa có bằng chứng.

Trên máy chủ chạy `python3 guest_matrix.py run CASE PIN OUT DRIVER`. Dùng
`all` thay CASE để dừng khi gặp trường hợp đầu tiên chưa đạt. DRIVER là
bộ gọi máy ảo cục bộ ngoài Git, nhận `STAGE CASE PIN NONCE SEED`. Để tạo
đĩa mồi thủ công, chạy `python3 guest_matrix.py seed STAGE CASE PIN NONCE SEED`
với NONCE mới gồm 32 chữ số thập lục phân viết thường cho mỗi bản sao.
Gắn SEED chỉ đọc tại `/media/seed`, chạy `check.sh` bằng root mỗi lần khởi động.

1. `cut` dùng bản sao mới đã xác nhận, chạy kiểm tra và chuyển bằng trình
   cập nhật thật. Ngắt điện máy ảo khi nhận sự kiện `boundary` tương ứng
   qua cổng nối tiếp. Với lỗi khác, cấp phát tạm trên đĩa gốc tới ENOSPC
   (tối đa 16 GiB), phủ tệp bộ nhớ hỏng chỉ đọc hoặc gây lỗi trước khi dịch
   vụ bộ nhớ chạy. Không sửa biên nhận. Phải thấy tác vụ thất bại.
2. `recover` khởi động lại chính đĩa đó, đợi tự khôi phục rồi tắt máy. Chỉ
   yêu cầu quay lại thủ công nếu đã hoàn tất chuyển và có biên nhận kept.
3. `audit` dùng máy quan sát Linux riêng. Gắn đĩa gốc và đĩa đã khôi phục
   chỉ đọc tại `/mnt/before` và `/mnt/after`, không phát lại nhật ký.
   Giữ ảnh đĩa đã khôi phục trước khi thử lại.
4. `retry` dùng chính đĩa vừa kiểm tra và cùng bản đã ký. Trình cập nhật phải
   chấp nhận và chuyển thành công. Mọi khác biệt đã ghi vẫn cần xem xét.

Mỗi bản gốc có thêm một lượt `cleanup-kept-power` ngay sau 38 mốc ngắt
điện. Dừng khi đã ghi `migration-kept.json` và vẫn còn thư mục
`.migration-reserve`. Tạo lời nhắc qua Schedule rồi ngắt điện. Chỉ chạy
`cut` và `recover` trên cùng đĩa. Lần khởi động mới phải tự dọn thư mục
trong 180 giây, giữ nguyên biên nhận, bản cài và lời nhắc. Chỉ pai.target
hoạt động. Không chấp nhận biên nhận đang chạy, bị giữ hay đã hoàn tác.
Không gọi hoàn tác thủ công trong lượt này.

Lượt `held-republished-idle` trên mỗi bản gốc lặp lại lỗi cơ sở dữ liệu
không đọc được với Voice đã bật nhưng đang dừng. Kiểm tra trạng thái
ban đầu và danh sách dịch vụ trong biên nhận trước khi gây lỗi.

Tám trong mười hai trường hợp `held` chỉ chạy bước `cut`. Mỗi bản gốc thử cơ sở dữ
liệu đang dùng không đọc được, thay đổi nguồn sau khi ghi CopyBack và thiếu
chỗ sao chép lại (để trống khoảng 6 MiB, dưới mức tối thiểu 8 MiB). Chỉ gây lỗi không đọc được hoặc thiếu chỗ khi mở nhật ký sau khi đã chặn
ghi, cả hai dịch vụ bộ nhớ đều dừng và giao dịch vẫn ở Committed. Không
tính trường hợp bị từ chối trước khi chặn ghi. Chèn một người giả vào bảng people trước khi chuyển rồi xóa ở bản mới. Sau lỗi,
bản cũ vẫn có hàng đó nhưng bị cách ly, bản mới không có. So sánh từng byte
của hai cây bộ nhớ với thời điểm gây lỗi. Yêu cầu chỉ lampos.target chạy,
cả hai dịch vụ bộ nhớ dừng, `migration-held.json` và `migration-health`
(mã 1) cùng báo lamp-memory.service, lý do và `automatic_retry=false`.
Trường `parts` phải xác nhận cả lamp-voice.service, lamp-expression.service và
lamp-body.service hoạt động. Vòng đèn chạy trong Voice. Trong 3 giây,
hai mẫu `light/state` mới từ cùng nguồn ring phải tăng cả số thứ tự và
`at_us`, với PID của ba dịch vụ không đổi, kể cả khi
người dùng tắt đèn. Cả hai mẫu phải dùng một trong mười màu thuộc
`Light::COLOURS` và mức sáng nguyên từ 1 đến 5.
Chỉ chuyển `boundary`, `held` và xác nhận của máy chủ. Không gửi lý do
hay biên nhận riêng. Giữ đĩa, không khởi động lại để thử lại.

Bốn lượt `held-copyback-blocks` và `held-copyback-inodes` trên hai bản
chỉ chạy `cut` rồi `recover`. Sau khi chuyển, tạo lời nhắc thử bằng Schedule
(lúc 12 giờ UTC ngày mai, cần đồng hồ đáng tin cậy). Chờ sao chép xong
mục đầu và bắt đầu mục thứ hai, trước mục cuối. Xác nhận vùng dự phòng
48 MiB và 256 inode. Gây ENOSPC riêng cho khối (tối đa 16 GiB trống)
hoặc inode (tối đa 65.536 inode trống, còn ít nhất 128 MiB). Đọc biên
nhận held đúng phiên **trước** khi giải phóng phần chiếm chỗ. Xác nhận
cả Memory và Schedule bị chặn. Khởi động lại chính đĩa đó, đối chiếu
mã khởi động khác và mã băm tổng hợp không đổi của hai cây bộ nhớ,
lời nhắc và biên nhận. Kiểm tra lại dịch vụ và người đã quên. Không
chạy lại di chuyển. Giữ biên nhận gốc trong máy ảo.

Chỉ chuyển các dòng JSON `PAI-CUT ` đầy đủ ra stdout. Sau khi tắt máy thêm
một dòng có `event=host`, `case`, `nonce`, `envelope_sha256`, `stage`,
`offline=true` và `disk` (SHA-256 của mã riêng cố định của bản sao).
Bước cut thêm hai giá trị logic `fresh`, `power_cut`. Bước audit thêm
`snapshot`, bước retry thêm `before_boot`, cùng là SHA-256 của ảnh đĩa thô
sau khôi phục. Kiểm tra mã thoát máy ảo và phiên nối tiếp. Giữ kín stderr.
Mã 1 báo khác biệt, kể cả khi thử lại thành công. Mã 2 báo thiếu bằng chứng.
Tạo đĩa mồi hay chạy mô phỏng chưa chứng minh máy ảo đạt.

## Lần chuyển đầu tiên trên đèn đã cài đặt

Cài đặt Tự động cập nhật của chủ đèn quyết định khi nào việc di chuyển bắt
đầu. Khi tắt Tự động cập nhật, trình cập nhật chờ chủ đèn bấm Cập nhật ngay.
Trước khi chuyển, phần cloud của sản phẩm cũ vẫn trả lời ứng dụng. Nó đánh dấu
yêu cầu tại `/var/lib/lampos-cloud/update-now` và gửi `update/check` với tên
thông điệp cũ, được bus ánh xạ sang tên mới. Trình cập nhật chỉ nhận yêu cầu
có dấu đó, không quá 5 giây tuổi, và mỗi dấu chỉ một lần. Sau đó nó ghi yêu
cầu cho đúng bản phát hành đã ký đó vào `migration-asked.json`. Tác vụ mà nó
khởi chạy tôn trọng yêu cầu này tối đa 3 giờ; lần thử sau cần một lần bấm mới.
Trong lúc chờ, trình cập nhật báo bản dựng trên `update/status` là
`not-quiet` với lý do "Auto update is off: the new build waits for the owner's
Update now", để ứng dụng hiện nút Cập nhật ngay như với mọi bản dựng khác.

Tác vụ di chuyển của trình cập nhật giữ khóa và kiểm tra quyền chuyển.
Phần xử lý trên đèn nhận cấu hình đã được kiểm tra của bản 21233 và 21434
sau khi thiết lập. Nó ghi lại các đơn vị đang bật, phiên bản chính xác của
các đơn vị cổng và tập lệnh hỗ trợ đã cài. Nếu đơn vị đã bị sửa, tập lệnh
không xác định hoặc đích đã có dữ liệu, tác vụ dừng lại. Tác vụ không chạy
trình cài đặt tác nhân.

Khi các tiến trình ghi đã dừng, tác vụ kiểm tra chương trình đã ký và tệp đi
kèm, giữ lại quy tắc khởi động và tập lệnh cũ, rồi đổi tên biến và đường dẫn
socket trong hai tệp cấu hình bổ sung của Control. Đơn vị, lựa chọn bản phát
hành và tệp khôi phục của trình cập nhật vẫn ở nguyên chỗ. Đèn phải chạy các
đơn vị thật và có báo cáo tình trạng mới. Cầu nối có thể không chạy nếu chủ
đèn đã tắt SDK. Khi bỏ qua bước khởi chạy cầu nối, systemd 252 có thể
báo `ConditionResult=no` cùng với `Result=exec-condition`. Tác vụ chỉ
chấp nhận cặp này khi đã xác nhận SDK tắt, không có thay đổi đang chờ,
cầu nối ở trạng thái `inactive/dead`, không có tiến trình chính và chưa
khởi động lại lần nào. Với mỗi cổng đã bật trước khi chuyển, tác vụ kiểm tra liên kết
kích hoạt mới, nội dung đơn vị, tiến trình đang chạy và điểm kết nối cục bộ.
Hermes phải trả về HTTP 200 khi kiểm tra tình trạng. OpenClaw phải nhận kết nối
nội bộ qua cổng 18789. Các cổng đã tắt không cần chạy.

Khi khôi phục, tác vụ giữ cùng khóa và dùng bản ghi ban đầu để thu hồi chương
trình mới, phục hồi cấu hình và tập lệnh cũ, rồi kiểm tra danh sách đơn vị và
liên kết kích hoạt ban đầu. Nếu tệp đã thay đổi, quá trình tự động dừng để
kiểm tra. Không sửa biên nhận hoặc tự gỡ chặn.

Trước khi sao chép chương trình, tác vụ dành một thư mục riêng cho bản dựng
đã ký và ghi lại mã thiết bị cùng inode của từng tệp rỗng. Khi khôi phục,
tác vụ kiểm tra các mục còn lại trước khi xóa và có thể tiếp tục nếu lại
mất điện. Lần thử sau sao chép lại chương trình và đối chiếu với bản kê.
Với cấu hình và trình khởi chạy, tác vụ chỉ xóa tệp tạm ở đường dẫn đã
dành sẵn nếu chủ sở hữu, quyền và các byte đầu đều khớp. Thư mục cấu hình
chỉ bị xóa khi rỗng và chưa tồn tại trước lúc chuyển. Nếu có mục lạ hoặc
tệp chương trình bị thay thế, cần kiểm tra trước khi tiếp tục.

Trước khi sao chép hoặc chuyển ngược, tác vụ đặt rào chắn, dừng các nguồn
kích hoạt rồi liệt kê dịch vụ đã nạp. Với cả tên cũ và tên mới, tác vụ
dừng các phiên bản dịch vụ đang chạy hoặc đang chuyển trạng thái thuộc
các mẫu đã duyệt, kể cả ứng dụng và yêu cầu quản lý kỹ năng đã tiếp nhận.
Tác vụ kiểm tra tên, trạng thái và cả hai mã tiến trình của từng phiên bản
rồi liệt kê lại dịch vụ. Rào chắn vẫn giữ nguyên nếu có dịch vụ theo mẫu
lạ đang chạy, thiếu bằng chứng hoặc có tiến trình ghi xuất hiện muộn.
Thông báo lỗi không ghi tên từng phiên bản.

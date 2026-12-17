# Những tên mới trên đèn

Ngày 18 tháng 12 năm 2026 · [English](../renamed-build.md)

**Nếu bạn dùng đèn, không có gì thay đổi.** Đèn vẫn hoạt động như trước và giữ nguyên tên trên mạng. Bạn không cần đổi tên gì cả.

## Nếu bạn viết phần mềm cho đèn

Xem [lệnh vận hành, đường dẫn mô hình và cách kiểm thử](installed-programs_vi.md) theo từng công việc.

Khi viết phần mềm mới, hãy dùng tên mới. `pai` chỉ phần mềm, `robot` chỉ thiết bị và `lamp` vẫn là tên sản phẩm.

**Trong một phiên bản, bạn vẫn dùng được mọi tên đã công bố trước đây cho các thiết lập, chủ đề, kiểu thông điệp, biến chỉ đường dẫn socket của thư viện hỗ trợ tập lệnh và công cụ của tác nhân AI.** Hãy cập nhật các tích hợp của bạn trong thời gian này. Nếu tập lệnh khởi động dịch vụ hoặc đọc tệp trực tiếp, hãy cập nhật các lệnh và đường dẫn đó khi nâng cấp.

| Ví dụ | Tên cũ | Tên mới |
| --- | --- | --- |
| Chương trình giọng nói | `lamp-voice` | `pai-voice` |
| Dịch vụ giọng nói | `lamp-voice.service` | `pai-voice.service` |
| Thư mục chương trình | `/opt/lampOS` | `/opt/pai` |
| Thư mục cấu hình | `/etc/lampOS` | `/etc/pai` |
| Thư mục dữ liệu | `/var/lib/lampOS` | `/var/lib/pai` |
| Biến môi trường của bus | `LAMP_BUS_ROOT` | `PAI_BUS_ROOT` |
| Chủ đề về tình trạng thiết bị | `lamp/health` | `robot/health` |
| Kiểu thông điệp về tình trạng thiết bị | `lamp_msgs/Health` | `pai_msgs/Health` |
| Biến chỉ đường dẫn socket điều khiển của tập lệnh | `LAMP_CONTROL_SOCKET` | `PAI_CONTROL_SOCKET` |
| Công cụ để tác nhân AI điều khiển ánh sáng | `lamp_light` | `robot_light` |

Với các biến môi trường đã đổi tên, giá trị của biến `PAI_` được ưu tiên ngay cả khi để trống. Chương trình chỉ đọc biến `LAMP_` khi chưa đặt biến mới.

Trong tập lệnh của kỹ năng, hãy gọi `await Lamp.local()` mà không truyền đường dẫn. Đèn đặt cả hai biến trỏ đến cùng một socket tại `/run/pai-control/control.sock`. Nếu bạn truyền `path`, thư viện dùng đường dẫn đó và bỏ qua cả hai biến. Trong một phiên bản, đường dẫn cũ `/run/lampos-control/control.sock` cũng trỏ đến cùng socket đó trong môi trường chạy riêng của kỹ năng.

Nếu kết nối trực tiếp với cầu nối WebSocket, hãy gửi trường tiêu đề `X-PAI-Names: robot` để thấy tên mới. Nếu không gửi trường này, bạn sẽ thấy tên cũ. Mỗi chủ đề chỉ xuất hiện một lần trên mỗi kết nối.

Trình cập nhật giữ nguyên tên và đường dẫn, kể cả `lamp-update` và `/opt/lampOS/update`. Tập lệnh Python vẫn dùng `import lampos`.

Khi sao chép ngoại tuyến, Codex, Claude và OpenClaw giữ các liên kết tượng trưng tương đối của npm. Trình cập nhật kiểm tra từng chuỗi liên kết trong phạm vi thư mục riêng của từng công cụ, rồi xác minh nội dung, chủ sở hữu và nhãn SELinux (nếu có) của liên kết đã sao chép. Nếu nhãn khác hoặc liên kết có thuộc tính mở rộng khác, quá trình chuyển đổi sẽ dừng. Liên kết tuyệt đối, vòng lặp hoặc đường dẫn đi ra ngoài thư mục đó sẽ chặn việc chuyển đổi. Các kho dữ liệu riêng khác vẫn từ chối liên kết tượng trưng.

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
`python3 guest_cuts.py plan` để liệt kê 350 trường hợp. 38 lượt đầu ngắt điện
tại từng mốc nhật ký của bản 21233 với cả Hermes và OpenClaw. Kiểm tra
tệp chạy, thư mục kho thật của cả hai và tệp dịch vụ gateway OpenClaw.
Bản 21233 có thể thiếu gateway Hermes. Nếu có, tệp dịch vụ này cũng phải
là tệp thường. Giá trị `both_agents=true` trong sự kiện boundary chỉ xác
nhận dữ liệu thử đã có. Kiểm tra riêng trạng thái sẵn sàng của gateway.
Chỉ dùng công cụ này cho bản có ghi Parking và Stopping. Với các bản
trước đó như 21702, dùng công cụ ở `98680b0af6`. Parking đứng trước
thay đổi quy tắc khởi động. Stopping đứng trước khi chặn các tiến trình
ghi và di chuyển kho. Graph đứng sau khi niêm phong đồ thị và trước khi
niêm phong tài khoản. Từ Moving trở đi, chỉ thử lại sau khi nhật ký dữ
liệu của đúng bản này đã kết thúc, kể cả khi công việc vẫn ở Stopping.
Chỉ chấp nhận thiếu nhật ký hoặc nhật ký đã kết thúc của bản cũ nếu mốc
ngắt thuộc kế hoạch của đúng bản gốc. Khi chuyển, Programs, Parking và
Stopping phải khớp với giai đoạn đã ghi. Kết quả hoàn tác sớm đòi hỏi
giai đoạn Stopping.
Mỗi bản gốc có
14 lần ghi khi chuyển và 24 lần ghi khi quay lại, mỗi lần xét năm loại lỗi.
`python3 guest_cuts.py unsupported` liệt kê riêng 48 trường hợp không còn
thao tác để gây lỗi sau kept hoặc outcome. Chỉ ngắt điện tại hai mốc này.
Với danh sách 62 cặp, nhật ký của ảnh cài đặt giữ nguyên vị trí. Ở mỗi
bản gốc, thử cả `full` và `inodes` tại 32 mốc còn thao tác tiếp theo và
mốc hoàn tác dở dang. Trước khi tiếp tục, phải thấy ENOSPC và ghi số
khối cùng inode còn trống để chứng minh chỉ một loại đã hết.
Khi tài nguyên vẫn cạn, lấy trạng thái đích của lượt thông thường và kiểm
tra việc ghi biên nhận cách ly của lượt cách ly. Chỉ báo cho máy chủ sau
khi giải phóng phần cấp phát tạm và đồng bộ thư mục biên nhận. Nếu dọn
dẹp hoặc đồng bộ thất bại, không phát sự kiện hoàn tất gây lỗi. Cả 132 lượt
đều phải khôi phục, đối chiếu ngoại tuyến và thử lại trên chính đĩa đó.
Lần đọc trạng thái đích cuối phải ghi rõ pending=false.
Bốn lượt cách ly khi hết dung lượng được tính riêng. Dùng đĩa bỏ đi còn
tối đa 16 GiB khi thử hết khối hoặc tối đa 65.536 inode trống và ít nhất
128 MiB khi thử hết inode.

Sau khi chạy đủ các lượt thử dung lượng của một bản gốc, dùng
`python3 guest_pressure_review.py BASELINE PIN SEQUENCE BATCH...`.
Mỗi thư mục cha của một đợt chỉ được liệt kê một lần. Công cụ chỉ đọc
biên nhận, yêu cầu 69 đĩa và 69 nonce khác nhau cho mỗi bản gốc. Nó kiểm
tra 66 lượt khôi phục, đối chiếu và thử lại, hai lượt cách ly khi hết
tài nguyên qua lần khởi động mới và một lượt cách ly khi còn ít chỗ.
Thiếu hoặc trùng lượt, đổi ảnh đĩa, sai dữ liệu hoặc thử lại chưa xong
đều không đạt. Dùng mã băm của gói đã ký và số thứ tự ban đầu. Việc
kiểm tra không khởi động máy khách.

Phân biệt Reversed còn dữ liệu và đã dọn. Switch ghi nhận quyền sở hữu tệp tạm.
Sau Committed là Switch bỏ quyền, trạng thái mới và kept. Khi hoàn tác, phân biệt
việc công bố lại và lấy lại quyền trước khi khôi phục kỹ năng và ghi Restoring.
Không tính mốc bị bỏ lỡ. Kiểm thử Rust ngắt riêng tại các lần đổi tên,
đồng bộ thư mục cha và đổi liên kết Hermes.

Bộ quan sát kiểm kê cả hai tên của từng cặp cố định và quét cả hai tiền tố
DynamicUser. Mỗi cặp hiện có phải xuất hiện đúng một lần với định danh
đã ghi. Cả hai đường dẫn của mỗi kho vắng mặt phải trống. Ứng dụng đã xóa không được còn liên kết
công khai ở bên nào, kể cả liên kết mất đích. Chỉ Reversed
đã xóa bằng chứng mới được bỏ danh sách. Nếu Restoring ghi nhận thiếu
thư mục cha, lần ghi kế tiếp phải chốt định danh từng thư mục trước
Withdrawing. Nếu không thiếu thì không chấp nhận lần ghi thêm này.

Với cả `incomplete-old-state-full` và `incomplete-old-state-inodes`, dừng
sau switch-owned rồi bắt đầu hoàn tác. Tại old-state, tạo hai thư mục rỗng
trùng tên hai biên nhận kết thúc trước khi dùng hết khối hoặc inode. Như vậy
việc giải phóng dự trữ không biến ca này thành hoàn tác thông thường.
Nhật ký dữ liệu phải được thu hồi, tác vụ vẫn mở với đúng lỗi ghi biên nhận,
không cách ly hay tự thử lại, và chỉ đích cũ hoạt động khi đĩa còn đầy.
Gỡ hai thư mục tạm và đồng bộ trước khi báo `outcome_blocked` cho máy chủ.
Lần khởi động sau phải đóng tác vụ trên cùng đĩa. Mọi sự kiện injected, recover và retry ghi `product` gồm trạng thái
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
bộ gọi máy ảo cục bộ ngoài Git, nhận `STAGE CASE PIN NONCE SEED`.
Đặt thời hạn của bộ gọi đủ cho trình cập nhật chờ yên tĩnh trọn 3.600 giây
giữa Programs và Parking. Bộ điều phối cho phép 7.800 giây khi ngắt ở lượt
chuyển, dọn dẹp hoặc thử lại, 9.600 giây khi lượt ngắt có cả hoàn tác và
4.200 giây khi khôi phục hoặc đối chiếu. Hết giờ không được tính là đã ngắt.
Để tạo đĩa mồi thủ công, chạy `python3 guest_matrix.py seed STAGE CASE PIN NONCE SEED`
với NONCE mới gồm 32 chữ số thập lục phân viết thường cho mỗi bản sao.
Gắn SEED chỉ đọc tại `/media/seed`, chạy `check.sh` bằng root mỗi lần khởi động.

1. `cut` dùng bản sao mới đã xác nhận, chạy kiểm tra và chuyển bằng trình
   cập nhật thật. Ngắt điện máy ảo khi nhận sự kiện `boundary` tương ứng
   qua cổng nối tiếp. Với lỗi khác, cấp phát tạm trên đĩa gốc tới ENOSPC
   (tối đa 16 GiB), phủ tệp bộ nhớ hỏng chỉ đọc hoặc gây lỗi trước khi dịch
   vụ bộ nhớ chạy. Không sửa biên nhận. Phải thấy tác vụ thất bại.
   Khi hoàn tác thông thường trên đĩa hết khối hoặc inode, `outcome_order`
   ghi thứ tự xóa phần dự trữ và công bố biên nhận hoàn tác hoặc tạm giữ.
   `["release", "held"]` cho biết đã công bố biên nhận tạm giữ sau khi xóa
   phần dự trữ. Tạm giữ không đạt yêu cầu của lượt hoàn tác thông thường. Xóa trước
   khi công bố cho thấy tác vụ dùng phần dự trữ để khôi phục. Thứ tự
   ngược lại là dọn dẹp bình thường. Thứ tự này không đủ để xác nhận đạt.
   Nếu có dấu hiệu tạm giữ hoặc thứ tự sai, lượt hoàn tác thông thường
   không đạt dù lần khởi động sau báo thành công. Giữ cả hai kết quả và
   dừng trước khi đối chiếu hoặc thử lại. Mã thoát 0 vẫn không được tính
   là đã kiểm thử lỗi. Biên nhận tạm giữ cũng chặn việc chủ động hoàn tác
   và thử lại.
2. `recover` khởi động lại chính đĩa đó, đợi tự khôi phục rồi tắt máy. Chỉ
   yêu cầu quay lại thủ công nếu đã hoàn tất chuyển và có biên nhận kept.
   Khi hết thời gian, chỉ báo các nhãn cố định từ 32 mục nhật ký gần nhất
   của dịch vụ khôi phục trong lần khởi động này. Các mục có thể thuộc nhiều
   lần thử. Khi khởi động lỗi, nhãn cho biết nhóm thành phần, lệnh có
   chờ hay chỉ xếp hàng, hết thời gian hay đã thoát. Nhãn chi tiết chỉ
   phản ánh từ ngữ trong lỗi, không xác nhận trạng thái dịch vụ hay xác
   định một lần thử cụ thể.
   Thiếu nhật ký hoặc lỗi chẩn đoán vẫn tính là không đạt. Không
   xuất nội dung thông báo, tên dịch vụ hoặc biên nhận riêng tư.
3. `audit` dùng máy quan sát Linux riêng. Gắn đĩa gốc và đĩa đã khôi phục
   chỉ đọc tại `/mnt/before` và `/mnt/after`, không phát lại nhật ký.
   Giữ ảnh đĩa đã khôi phục trước khi thử lại.
4. `retry` dùng chính đĩa vừa kiểm tra và cùng bản đã ký. Trình cập nhật phải
   chấp nhận và chuyển thành công. Mọi khác biệt đã ghi vẫn cần xem xét.

Khi cả hai tên target đều báo đang chạy, bộ quan sát lưu cả hai kết quả
và hỏi riêng ID chính tắc của từng tên. Chỉ khi kiểm tra bản mới, hệ thống mới cho
phép cả hai tên cùng báo đang chạy. Cả hai ID phải là `pai.target` và liên kết
`lampos.target` phải trỏ trực tiếp tới `pai.target`.

Mỗi bản gốc có thêm một lượt `cleanup-kept-power` ngay sau 38 mốc ngắt
điện. Dừng khi đã ghi `migration-kept.json` và vẫn còn thư mục
`.migration-reserve`. Tạo lời nhắc qua Schedule rồi ngắt điện. Chỉ chạy
`cut` và `recover` trên cùng đĩa. Lần khởi động mới phải tự dọn thư mục
trong 180 giây, giữ nguyên biên nhận, bản cài và lời nhắc. Chỉ pai.target
hoạt động. Không chấp nhận biên nhận đang chạy, bị giữ hay đã hoàn tác.
Không gọi hoàn tác thủ công trong lượt này.

Lượt `held-reacquired-idle` trên mỗi bản gốc lặp lại lỗi cơ sở dữ liệu
không đọc được với Voice đã bật nhưng đang dừng. Kiểm tra trạng thái
ban đầu và danh sách dịch vụ trong biên nhận trước khi gây lỗi. Voice đã bật
phải nằm trong danh sách cần chạy nhưng vắng mặt trong nhóm đang chạy
trước khi chuyển.

Tám trong mười hai trường hợp `held` chỉ chạy bước `cut`. Mỗi bản gốc thử cơ sở dữ
liệu đang dùng không đọc được, thay đổi nguồn sau khi ghi Restoring và thiếu
chỗ ghi nhật ký (để trống khoảng 6 MiB, dưới mức tối thiểu 8 MiB). Chỉ gây lỗi không đọc được hoặc thiếu chỗ khi giành lại quyền ghi tệp tạm sau khi đã chặn
ghi, cả hai dịch vụ bộ nhớ đều dừng và giao dịch vẫn ở Committed. Không
tính trường hợp bị từ chối trước khi chặn ghi. Chèn một người giả vào bảng people trước khi chuyển rồi xóa ở bản mới. Sau lỗi,
đường dẫn cũ phải vắng mặt và bản mới không còn hàng đó. So sánh từng byte
của kho bộ nhớ với thời điểm gây lỗi. Yêu cầu chỉ lampos.target chạy,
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

Bốn lượt `held-reacquired-blocks` và `held-reacquired-inodes` trên hai bản
chỉ chạy `cut` rồi `recover`. Sau khi chuyển, tạo lời nhắc thử bằng Schedule
(lúc 12 giờ UTC ngày mai, cần đồng hồ đáng tin cậy).
Nếu Schedule báo đồng hồ không đáng tin cậy, máy khách ghi nhận lượt
chưa kiểm thử với lý do `schedule-clock-untrusted` trước khi đặt lời nhắc
hoặc gây đầy đĩa. Thiếu bằng chứng về đồng hồ hoặc sai định dạng cũng
không đạt. Dừng khi tác vụ giành lại quyền
ghi tệp tạm, trước khi khôi phục kỹ năng. Xác nhận vùng dự phòng
48 MiB và 256 inode. Gây ENOSPC riêng cho khối (tối đa 16 GiB trống)
hoặc inode (tối đa 65.536 inode trống, còn ít nhất 128 MiB). Đọc biên
nhận held đúng phiên **trước** khi giải phóng phần chiếm chỗ. Xác nhận
cả Memory và Schedule bị chặn. Khởi động lại chính đĩa đó, đối chiếu
mã khởi động khác và mã băm tổng hợp không đổi của kho bộ nhớ,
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

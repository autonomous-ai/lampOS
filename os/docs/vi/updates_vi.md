# Cập nhật mô hình qua CDN

Các đường dẫn cài mô hình và thông báo giọng nói trong `deploy/product/models.json`
nằm dưới `/opt/pai/`. URL tải, kích thước, tên tệp trong gói và mã băm giữ nguyên.

Trên bản đã đổi tên, dịch vụ giọng nói là `pai-voice.service`.
Kênh phát hành đã ký vẫn là `lamp-voice`. Trình cập nhật giữ tên
`lamp-update.service` và các đường dẫn `/opt/lampOS/update/`,
`/etc/lampOS/update/key.pub` và `/usr/local/lib/lampos/lamp-update-back`.
Không tự đổi tên thư mục cha. Trình cập nhật cần dữ liệu gốc để khôi phục.

Khi cài mới, địa chỉ phát hành thuộc `autonomous-ai/lampOS` hoặc
`autonomous-ai/physical-ai` đều dùng cùng bản sao trên `cdn.autonomous.ai`.
Tên thẻ và tệp phải hợp lệ. Đèn thử `/lampos/models/<tag>/<file>` trước,
với 5 giây để kết nối và bắt đầu nhận dữ liệu, rồi mới thử địa chỉ gốc.
Khi bản kê đã ký trỏ tới `/lampos/stable/<sequence>/models/<tag>/<file>`,
đèn thử địa chỉ đó rồi bản sao không kèm số bản dựng trước khi thử GitHub.
Địa chỉ CDN không kèm số bản dựng được tải trực tiếp.

Giữ các tệp cũ và kiểm tra kích thước cùng SHA-256 ở cả hai đường dẫn.
Với tệp nén, kiểm tra cả gói và tệp đã giải nén. Sao chép chương trình,
dịch vụ và kỹ năng vào `files/` của từng bản dựng. Chỉ đưa bản kê đã ký
lên CDN sau khi xác minh tất cả bản sao. Thử cài mới, cập nhật và khôi phục
khi đèn không truy cập được GitHub. Xem [quy trình](../updates.md).

# Thử lại bản cập nhật sau khi một dịch vụ không khởi động được

Nếu một dịch vụ đang chạy trước khi cập nhật gặp lỗi lúc khởi động hoặc
systemd tự khởi động lại dịch vụ trước khi thấy nó chạy, đèn khôi phục bản cũ.
Chỉ khi đã khôi phục đủ tệp và bản cũ qua kiểm tra, đèn mới cho phép thử
thêm một lần trong kỳ cập nhật bình thường. Hai lần khởi động nội bộ của
`pai-body` vẫn chỉ tính là một lần cài đặt.

Đèn giữ nguyên bản ghi từ chối. Kênh, số thứ tự, mã commit và bản cũ phải
khớp. Trước khi tải và trước khi chuyển bản, các dịch vụ đã khôi phục phải
đang chạy và không bị giữ. Báo cáo mới nhất của đèn và bộ phận bị lỗi đều
phải còn hạn và ở mức OK. Các kiểm tra khác vẫn giữ nguyên. Không có bộ
hẹn giờ mới. Lỗi kỹ năng, mất điện, lỗi sau khi dịch vụ đã chạy và nguyên
nhân không rõ không được cấp lượt thử này.

Đèn ghi nhận đã dùng lượt thứ hai trước khi đổi tệp. Mất điện, khởi động
lại hoặc yêu cầu từ ứng dụng không tạo lượt thứ ba. Nếu chủ đèn yêu cầu
thử lại hoặc thời gian tạm giữ đã hết, lỗi khởi động trong lần thử đó
vẫn được tính là lần cài thứ hai. Khi cài thành công,
đèn bỏ bản ghi từ chối. Trường `retry` trong `update/status` và `update.status`
ghi số thứ tự bản cập nhật (`sequence`), nguyên nhân ban đầu
(`cause` là `part_unwell`) và số lần cài đặt (`attempts` là 1 hoặc 2).

## Giữ nguyên tệp đã cài khi đổi cấu trúc kho mã

Trình cập nhật so sánh toàn bộ nội dung tệp, kể cả chú thích. Vì vậy, đổi
tên thư mục mã nguồn có thể khiến tệp unit trên đèn bị coi là đã đổi dù
systemd vẫn chạy cùng các lệnh. Một số chú thích, tham chiếu trong kỹ năng
và mã định danh lược đồ vẫn dùng đường dẫn cũ của bản 21233, commit
`0fc31b4f00`.

Từ `os/`, chạy `cargo test --locked -p pai-update --test stable_writes` và
`cargo test --locked -p pai-update --lib the_github_stable_feed_moves`.
Các mẫu trong `crates/update/tests/fixtures/21233` lấy từ bảng cài đặt,
trình đóng gói, trình tạo tập lệnh với cả sáu tổ hợp kỹ năng, tác vụ và
đường chạy chung, các tệp Python đã chuẩn bị để cài và lần thử chuyển từ
GitHub sang CDN. Gói kỹ năng cùng 83 tệp unit đã được đối chiếu với bản kê
phát hành có chữ ký.

Trên đèn đã cài Codex hoặc Claude từ bản 21365, trình cập nhật nhận diện
chính xác từng byte của tập lệnh khởi chạy cũ và đưa nó về nội dung bản
21233 mà không cài lại gói. Nếu người dùng đã chỉnh sửa tập lệnh, trình
cập nhật không ghi đè.

Khi chuyển sang CDN, tệp cấu hình bổ sung bỏ tên công tắc cũ khỏi chú thích
(#10932). Tiêu đề lược đồ kỹ năng đổi thành PhysicalAI (#10971). Gói kỹ năng
thêm câu hỏi “what can you do?” vào dòng `when:` của kỹ năng `faq` (#10682).
Phép thử dùng hai mã băm SHA-256 riêng để kiểm tra gói gốc và gói được cài
trên đèn.

Hai tệp `pai-eyes.service` và `pai-npu.service` của sản phẩm đều thêm
`,gaze` vào `PAI_EYES_NPU` và một dòng chú thích (#10797). Phép thử chỉ áp
dụng những thay đổi này lên hai tệp gốc trước khi so sánh. Khi Store chưa
có mô hình `gaze/`, pai-npu thử lại sau 30 giây rồi tăng gấp đôi thời gian
chờ đến tối đa 30 phút. Mắt chỉ dùng lưới mặt. Khi quay về 21233, đèn
khôi phục hai tệp của bản đó, không có `,gaze`.

Sau đó, hai tệp này thêm `,expression` vào sau `,gaze`, mỗi tệp có dòng chú
thích riêng đặt sau chú thích của `,gaze` (#10790). Phép thử cũng chỉ áp
dụng đúng những thay đổi này. Khi Store chưa có mô hình `expression/`,
pai-npu trả lời yêu cầu này là `unavailable` và thử tải lại sau 30 giây rồi
tăng gấp đôi thời gian chờ đến tối đa 30 phút; mắt hỏi lại mỗi 5 phút, và
việc đọc nét mặt chỉ dùng Blendshape V2. Khi quay về 21233, đèn khôi phục
hai tệp của bản đó, không có `,expression`.

Khi cần đổi nội dung, hãy rà soát phần khác
biệt cùng tác động đến cập nhật và khôi phục, giữ nguyên các mẫu lịch sử.
Kết quả khớp từng byte chưa chứng minh rằng có thể hạ phiên bản trên đèn.

## Kiểm tra dữ liệu riêng tư khi đổi tên

Danh sách sao chép gồm cặp tệp mô tả robot, dấu bật sysstat và khóa công khai Store của nhà máy. Nếu thiếu một trong hai tệp mô tả, quá trình đổi tên dừng lại. Khi không chỉ định robot, lần cài đầu đọc cặp tệp cũ trước khi dùng Lamp mặc định, tạo lại các dấu bộ phận và giữ dấu bật sysstat trước khi dọn nhật ký. Các lần cài sau không dùng lại bản sao lưu. Với một dòng `LAMP_SKILLS_STORE=off`, quá trình đổi tên sao chép nguyên tệp và ghi vào nhật ký hai tệp cấu hình mặc định tắt Store cho Cloud và trình quản lý kỹ năng. Phải có cả hai tệp mới được xác nhận. Khi máy thử khởi động lại, chỉ chấp nhận tệp ghi đè ở đường dẫn chính của Cloud khi cấu hình cũ tắt Store và kiểm tra từng byte của cả hai tệp. Cài đặt mới ghi rõ trong tệp sau đó được ưu tiên. Khai báo mâu thuẫn hoặc không nhận diện được sẽ chặn quá trình đổi tên. Giá trị `PAI_SKILLS_STORE=off` được giữ nguyên. Khi cài trực tiếp lần đầu, cả hai cách ghi tắt Store hoặc khai báo mâu thuẫn đều chặn việc ghi tệp sản phẩm. Trình cài đặt kiểm tra khóa công khai Store của nhà máy khi đang giữ khóa cài đặt, sao chép mà không thay thế khóa khác và bỏ qua bản sao lưu cũ trong các lần cài sau.

Sau khi khởi động, khôi phục có thể làm mất dữ liệu vừa ghi hoặc đưa
bản ghi đã xóa trở lại. Khi kho thay đổi, quá trình khôi phục ngoại tuyến
dừng và báo những đường dẫn gốc cố định mới tạo, đã đổi, bị thiếu hoặc
không xác minh được. Kho của các ứng dụng dùng chung một nhãn. Nhật ký
không chứa mã ứng dụng, tên bản ghi hay nội dung. Kho mới cũng chặn lần
thử lại sau khi bị ngắt. Giữ cả hai bản sao và tiếp tục chặn ghi. Cần
đối chiếu lại và xác minh dữ liệu đã đồng bộ trước khi khôi phục. Chỉ
khớp số lượng theo từng người chưa đủ để cho phép quay lại.

Phép thử cũ chỉ dành cho công cụ phụ, không tính vào S6.

Trên bản sao máy khách dùng một lần vừa chuyển thành công, trước khi
các tiến trình ghi chạy, gọi `guest-forward restore-cut`. Sau khi đổi tên
cả hai tệp quy tắc khởi động, mã thoát phải là 86, hàng rào vẫn bật và
bản ghi vẫn chỉ đến bản mới. Chạy `guest-forward restore` hai lần bằng
hai tiến trình riêng với cùng chương trình và mã băm. Kiểm tra trạng thái,
quy tắc, dịch vụ và bằng chứng của từng người rồi khởi động lại bản cũ.
Phép thử ngắt tiến trình thất bại nếu mã thoát khác 86. Không bỏ qua
thay đổi trong kho dữ liệu.

Máy khách thử nâng cấp kiểm tra các tệp ghi đè systemd trong /etc và /run trước khi sao chép. Nếu tệp Store đã được sửa hoặc có cấu hình bổ sung cho tên cũ, tên mới, phiên bản của mẫu, tiền tố có dấu gạch ngang hay loại đơn vị, quá trình chuyển dừng lại. Nhật ký giữ tệp store.conf gốc nếu có. Sau khi chuyển, chỉ mẫu mới đọc /etc/pai/skills/store.env. Khi khôi phục, hệ thống rút tệp mới và trả lại đúng inode cũ hoặc để trống nếu trước đó không có tệp.

Khi `/etc/asound.conf` thay đổi, trình cập nhật khởi động lại dịch vụ giọng nói theo target đã cài. Nếu tệp không đổi, trình cập nhật dùng cùng tên dịch vụ để bỏ qua lần khởi động lại. Thông báo thử khởi động lại phần thân dùng tên thực tế trên cả hai phiên bản. Trước khi chuyển, trình cập nhật chạy đúng chương trình kiểm tra kỹ năng trong từng thư mục bản dựng (`lamp-skills` hoặc `pai-skills`). Nếu thiếu chương trình của bản mới, quá trình chuyển sẽ dừng.

Trình cập nhật theo dõi dịch vụ `lamp-` và `pai-` theo cùng tên bộ phận. Trước khi kiểm tra giọng nói hoặc khởi động dịch vụ mới bật, trình cập nhật xác định target đã cài. Để tiếp tục phục vụ điện thoại sau khi thiết lập xong, tệp đánh dấu, tệp dịch vụ và thuộc tính systemd đã nạp phải khớp với phiên bản đã cài. Nếu có cấu hình ghi đè lạ, dịch vụ vẫn phải khởi động lại và qua kiểm tra sức khỏe như thường lệ. Systemd có thể báo cả hai tên dịch vụ thiết lập theo thứ tự bất kỳ chỉ khi tên cũ liên kết trực tiếp tới tên mới. Trình cập nhật cũng kiểm tra cấu hình bổ sung theo cả hai tên và tiền tố.

Các hàm sao chép và kiểm tra ngoại tuyến trong `crates/update/src/migration`
chưa thay đổi quy trình cập nhật đang chạy. Phải dừng các tiến trình ghi và
dùng thư mục tạm riêng. Các tệp mới phải độc lập, khớp từng byte, chủ sở hữu,
quyền và thuộc tính mở rộng. Liên kết lạ, tệp đặc biệt hoặc bản sao chưa hoàn
tất sẽ chặn việc sử dụng bản sao.

Bộ kiểm tra đọc cơ sở dữ liệu hiện có mà không khởi tạo lại, kiểm tra từng
người, chủ sở hữu từng tầng, khóa dùng khi quên và liên kết khuôn mặt.
Biên nhận riêng chỉ lưu số lượng và mã băm có khóa. Giữ nguyên dữ liệu gốc.
Không ghi tên, nội dung, dữ liệu khuôn mặt hoặc khóa vào nhật ký.

Khi phục hồi, `private_stores::valid_pair` chỉ chấp nhận các cặp đường dẫn
tương đối khớp chính xác với danh sách hoặc cùng tên ứng dụng trong vùng
riêng. Hai cây thư mục có thể chưa tồn tại. Phải kiểm tra riêng hệ thống
tệp trước khi đọc hoặc đưa dữ liệu vào sử dụng.

Sau khi dừng các tiến trình ghi, `private_stores::Plan::inspect` tạo mã kiểm
tra cho các vùng dữ liệu riêng và đếm lời nhắc, lịch sử đã đọc và mục quá
hạn theo từng người. Các mục chưa gán được giữ riêng. Bên gọi dự trù dung
lượng bản sao, thư mục cha, vùng phục hồi và phần dự phòng, rồi tạo các thư
mục cha riêng theo đường dẫn đích tương đối. `duplicate` từ chối đích đã tồn
tại. `verify` đối chiếu cả hai bản với kết quả ban đầu, kể cả thư mục vắng
mặt, bộ nhớ, liên kết khuôn mặt và dữ liệu riêng của ứng dụng. Để systemd
tạo lại liên kết công khai của ứng dụng. Giữ khóa trên máy và chỉ dùng trong
giao dịch này. Thư viện không tự kích hoạt việc chuyển đổi.

### SDK Python khi chuyển phiên bản

Trên đèn đã cài đặt, trình ghi khôi phục giữ nguyên quyền và không sửa SDK
cũ trong lúc chờ cho phép chuyển. Sau khi dừng các dịch vụ ghi và trước khi
đổi dịch vụ Tasks, tiến trình chuyển kiểm tra thư mục cha, cài và xác minh
SDK tại `/usr/local/lib/pai/sdk-python`. SDK cũ vẫn dùng được khi hoàn tác.

Sau khi chuyển, trình cập nhật kiểm tra đích, biên nhận và dấu chặn trước
khi yêu cầu `pai-sdk-refresh.service`. Lệnh `lamp-update sdk-refresh` cần
khóa do tiến trình cập nhật giữ và yêu cầu còn hiệu lực cho đúng mã đang
chạy. Dịch vụ chỉ được ghi thư mục trợ giúp và hồ sơ cập nhật. Trình cập
nhật kiểm tra lại các tệp khi dịch vụ kết thúc.

### Chuẩn bị và hoàn tác dữ liệu riêng

Trước khi ghi biên nhận mới, trình cập nhật kiểm tra số byte và inode còn trống cho hai bản sao của từng tệp và thư mục, kể cả thư mục rỗng. Bốn inode bổ sung dành cho vùng tạm và việc thay biên nhận. Bản sao gồm các hành động và thư mục khóa của Keeper, kết quả tự kiểm tra tại nhà máy và hiệu chuẩn loa. Phải dừng các tiến trình ghi vì sao chép tệp khóa không chuyển được khóa của nhân hệ điều hành. Nếu có `/var/lib/lampOS/settings` chưa phân loại, quá trình đổi tên vẫn bị chặn.

Trước khi chuyển các dịch vụ cần tài khoản mới, trình cập nhật khóa
`/etc/.pwd.lock` và kiểm tra nguồn tên cục bộ. Biên nhận chỉ lưu mã kiểm
tra có khóa của bốn tệp passwd, group, shadow và gshadow. UID, GID, quyền
và thành viên nhóm được giữ nguyên. Sau khi mất điện, mỗi tệp phải khớp
bản gốc hoặc bản đã đổi tên. Chỉnh sửa cục bộ sẽ chặn cả hai chiều.
Khi hoàn tác, hệ thống khôi phục tên cũ trước khi cho dịch vụ chạy lại.

Khi đặt lại thiết bị, tiến trình thiết lập riêng chạy `lamp-update retire-rename`
sau khi dừng các dịch vụ ghi và gỡ dấu hoàn tất, trước bước xóa thông thường.
Trình cập nhật giữ khóa, kiểm tra nhật ký đặt lại tương ứng, xóa bản gốc đã
sao lưu sau khi chuyển thành công và các bản sao tạm hoặc đã thu hồi. Sau
khi hoàn tác, bản gốc đang dùng sẽ do bước xóa thông thường xử lý. Biên nhận
chuyển đổi cùng khóa kiểm chứng riêng được xóa cuối cùng. Nếu chưa xong,
phải giữ nhật ký và thử lại trước khi đăng ký chủ mới.

Trước khi chạy lại các dịch vụ cũ sau khi hoàn tác, trình cập nhật xóa
bản sao đã thu hồi, khóa và bằng chứng kiểm tra từng người. Trình thiết lập
cũ có thể đặt lại các kho gốc. Nếu dọn dẹp thất bại, dịch vụ vẫn dừng để
chờ khôi phục.

Trình cập nhật kiểm tra 61 tệp dịch vụ gốc theo mã băm trong
`migration/original-units.txt`. Eyes, Schedule và Peek có hai phiên bản
được chấp nhận. Nếu thiếu hoặc sửa tệp, cấu hình này dừng lại. Bản kê
phải khớp với trình cập nhật đang chạy và toàn bộ tệp dịch vụ đi kèm.
Các tệp target và slice lấy từ cùng chương trình đó. Dịch vụ cập nhật
gốc và hai slice của nó vẫn giữ nguyên.

Bộ chuyển dịch vụ chuẩn bị các tệp đã duyệt, bí danh cũ và liên kết đã
bật trong thư mục riêng trên cùng phân vùng với systemd. Chỉ mục được lưu
trước khi thay đổi dịch vụ hiện hành. Khi khôi phục, bộ cập nhật kiểm tra
định danh và mã băm trước mỗi lần đổi tên. Nếu chỉ mục hỏng hoặc hướng
khôi phục trái với quyết định về dữ liệu riêng, cả hai nhóm dịch vụ vẫn dừng.

Tác vụ chuyển đổi chặn cả tên cũ và tên mới của từng đơn vị sản phẩm trong
danh sách, kể cả sau khi khởi động lại. Tác vụ dừng nguồn kích hoạt trước
dịch vụ và chỉ sao chép khi đã xác nhận tất cả đều dừng. Có thể hủy trước
bản sao đầu tiên. Khi đã bắt đầu sao chép, phải hoàn tất hoặc hoàn tác giao
dịch trước khi gỡ chặn. Trình cập nhật và trình dự phòng vẫn hoạt động.

Sau khi dừng tiến trình ghi và giữ khóa cập nhật, thư viện kiểm kê các kho
riêng trong `/var/lib`, `/etc` và `/opt`. Khi khôi phục, nhật ký kiểm tra
cùng danh sách, gồm chủ sở hữu lời nhắc, thư mục riêng của ứng dụng và
`/etc/lampOS/body/lamp.env`. Trong thư mục trạng thái thiết lập, chỉ sao
chép dấu hoàn tất và dấu cập nhật lần đầu. Thư mục `lampos-update` giữ nguyên vị trí.
Kho lạ, liên kết chưa phân loại hoặc dữ liệu DynamicUser chưa xử lý sẽ chặn
bước chuẩn bị. Ngoài dung lượng bản cài đặt và hai lần ghi nhật ký có giới
hạn, cần đủ chỗ cho bản sao đầy đủ và một bản nữa để khôi phục.

Tệp riêng `rename-data.json` lưu định danh nguồn, khóa giao dịch, mã băm có
khóa và kết quả so sánh từng người. Thư mục tạm tách bản sao chưa hoàn chỉnh
khỏi dịch vụ. Không ghi đè đích. Trước khi xác nhận chỉ được rút đúng những
bản sao đã nhận diện. Lần thử lại đọc lại bản gốc hiện tại. Sau khi xác nhận,
không được rút dữ liệu đang dùng. Việc chặn tiến trình ghi qua systemd và
khôi phục sau khi xác nhận là hai yêu cầu riêng.

## Cập nhật theo từng đợt có chữ ký

Sản phẩm đổi tên yêu cầu trình cập nhật cấp 17, tệp `lamp-update` và
`rollout_bps=1000` trong bản kê có chữ ký. Bản cũ có thể nhận riêng trình
cập nhật. Bước kiểm tra chỉ đọc có thể xác nhận nó trước khi mở đợt cập nhật.
Quyền cài sản phẩm nằm trong `lampos-rollout.json` có chữ ký riêng cho hai
mã băm của cùng bản phát hành trên hai nguồn. Thiếu quyền, hết hạn, tạm dừng,
đổi danh tính hoặc dùng phiên bản quyền cũ đều phải chờ. Trình cập nhật kiểm
tra lại quyền trước khi chuyển bản.

### Cấp quyền Gate cho một bản dựng cố định

Chỉ chạy thủ công `lampos-gate-grant.yml` trên `main` sau khi thử nghiệm
đạt yêu cầu. Nhập ID lần chạy ARM64 thành công khi đẩy lên main, số bản
dựng **lớn hơn 21525**, SHA-256 của toàn bộ `lampos-manifest.json` đã ký,
thời điểm hết hạn tính bằng giây Unix trong vòng sáu giờ kể từ lúc yêu cầu
và 1–32 mã băm chữ thường khác nhau, cách nhau bằng dấu phẩy. Mỗi mã là
SHA-256 của chuỗi ASCII `lampos-rollout/1`, một byte 0 rồi tên máy chính xác
của đèn. Không nhập tên máy. Trước khi chạy, người phụ trách phát hành đối
chiếu các mã với danh sách đèn đã được phép thử, kiểm tra bản dựng và hạn
dùng. Lệnh chạy thủ công cho phép phát hành. Khi kiểm thử ngoại tuyến và
kiểm tra bản xem trước đạt yêu cầu, tác vụ ký mà không cần duyệt lần nữa.

Tác vụ dùng môi trường bảo vệ `lampos-update-publish` như khi đưa bản dựng
lên Stable và dùng khóa sẵn có với `LAMPOS_UPDATE_PUBLISH=on`. Tác vụ kiểm
tra lại bản dựng đã ký
và tải quyền phiên bản 1 lên cạnh bản kê cố định. Cả hai mã băm trỏ đến
cùng dãy byte đã ký. Chỉ các đèn trong danh sách nhận 10.000 điểm cơ bản.
Bản kê giữ 1.000 điểm cơ bản. Không ghi lên Stable hoặc CDN.

Tác vụ từ chối chạy lại hoặc ghi đè quyền đã có. Nếu không xác minh được
tệp sau khi tải lên, kiểm tra tệp trên bản dựng đó trước khi làm tiếp.
Hết hạn thì ngừng nhận. Tác vụ không gia hạn quyền, khởi động chuyển đổi
hay đưa bản dựng lên Stable.

### Chỉ dùng cho máy khách thử nghiệm

Sau khi ký bản kê mới, chạy `.github/scripts/lampos-gate-grant-bench.py`
trên máy ký biệt lập. Truyền `--build /opt/pai-bench/build --lamp lamp-f3a7`,
`--key-file` và `--public-file` của bộ khóa thử nghiệm, `--commit` đã kiểm
tra, `--sequence` lớn hơn 21525 và `--digest` là SHA-256 của bản kê đã ký.
Giữ khóa riêng ngoài thư mục xuất. Chỉ đưa khóa công khai và bản dựng đã
ký sang máy khách. Cả hai lệnh dùng `file:///opt/pai-bench/build/`. Quyền
chỉ có hiệu lực sáu giờ cho tên máy giả lập đó. Công cụ không liên hệ
GitHub và không thực hiện chuyển đổi.

### Hai bố cục sản phẩm

Khi cài đặt, trình cập nhật đọc cả `PAI_ZONE` và `LAMP_ZONE` trong `/etc/pai/zone.env`, ưu tiên `PAI_ZONE`. Nếu múi giờ khớp, tệp được giữ nguyên từng byte. Tệp mới hoặc được cập nhật dùng `PAI_ZONE` và `PAI_UTC_OFFSET_MINUTES`.

Dịch vụ `lamp-update-apply.service` giữ nguyên quyền đã phát hành. Sau
khi chuyển, `pai-settings-stage.service` chạy cùng chương trình và giao
thức nhưng được ghi `/var/lib/pai` thay cho `/var/lib/lampOS`. Cả hai
đều bảo vệ khóa cập nhật. Trình cập nhật kiểm tra dịch vụ đã nạp trước
khi gửi yêu cầu. Trình ghi đối chiếu tên đã ký hoặc biên nhận hoàn tác
với đích đã cài và từ chối khi việc chuyển đổi chưa hoàn tất.

Các mẫu và tập lệnh chạy tác tử dùng `PAI_NS_*`, tài khoản `pai`, thư mục
`/var/lib/pai-*` và socket `/run/pai-*` như Tasks. Trình cài Harness chuẩn
bị `/usr/local/lib/pai` cho tập lệnh. Trình ghi SDK vẫn dùng đường dẫn cũ. Trình cập nhật vẫn đọc
`LAMP_HERMES_GATEWAY` và `LAMP_SKILL_DEFAULT_AGENT` từ cấu hình riêng.
Trong `pai-tasks.service`, thiết lập tương ứng cho tác nhân mặc định là
`PAI_SKILL_DEFAULT_AGENT`.

Với `pai-controls.service`, trình cập nhật kiểm tra
`/etc/pai/controls/controls-pins.json` cùng `pai-voice.service`,
`pai-expression.service` và `pai-body.service`. Các biến tương ứng là
`PAI_HEAD_TOUCH`, `PAI_PRIVACY_CONTROLS` và `PAI_BUS_ROOT` (mặc định
`/run/pai-bus`). Với `lamp-controls.service`, trình cập nhật dùng bộ tên cũ.

Trước khi ghi, trình cài đối chiếu cấu hình chân của Controls với cả bốn
dịch vụ đọc tín hiệu. Khi cập nhật, tên Controls xác định nhóm dịch vụ,
cấu hình chân, tệp ghi đè, bus mặc định và đường dẫn hiệu chuẩn. Tệp ghi
đè có thể đổi cách xử lý chạm sẽ chặn chuyển bản.

Trình cài đặt ghi trang thiết lập và kế hoạch đặt lại vào `/etc/pai/setup`.
Cả hai dùng dấu `/var/lib/pai-setup/done`. Khi đặt lại, hệ thống dừng
`pai.target` trước khi xóa dữ liệu ở các kho mới. Trong lúc chuyển đổi,
trình cập nhật kiểm tra cả hai nhật ký, mỗi nhật ký chỉ dùng dấu hoàn tất
trong chính thư mục chứa nó.

Trình ghi chọn một bộ đường dẫn theo tên chương trình và dịch vụ đã ký.
Bản ghi hoàn tác lưu lựa chọn đó. Bản ghi cũ dùng đường dẫn ban đầu.
Liên kết và bản sao khôi phục mô hình dùng kho cùng thư mục gốc với mô hình.

Sau khi dừng các tiến trình ghi và xóa dấu hoàn tất, cả lần đặt lại ban đầu
và lần tiếp tục đều giữ nhật ký và chờ
`/opt/lampOS/update/current/lamp-update retire-rename`. Trước khi xóa dữ liệu
đang dùng, trình cập nhật phải giữ khóa và xác nhận đã xóa bản sao lưu,
bản thu hồi, bản tạm và khóa phục hồi của chủ cũ hoặc chưa từng chuyển đổi.
Nếu lệnh không chạy được hoặc trả về mã khác 0, hệ thống giữ nhật ký để thử
lại và chặn đăng ký chủ mới. Khi quay về bản thiết lập cũ thiếu bước này,
trình cập nhật phải xử lý các bản sao trước khi giao lại quyền điều khiển.

Khi đặt lại, hệ thống dừng các dịch vụ trợ giúp `pai-setup-*` và `pai-skills-manage`, xóa ứng dụng ở `/opt/pai/apps`, trạng thái ở `/var/lib/pai-apps-state`, gói tạm ở `/var/lib/pai-apps-staging` và dọn thư mục thật `/run/lampos-bus` mà `/run/pai-bus` trỏ tới.
Hệ thống cũng xóa dữ liệu trong `/var/lib/pai-agents`, các bản Hermes
`.old` và `.new` và các bản OpenClaw tạm. Thư mục `/var/lib/pai-openclaw.old`
có thể chứa toàn bộ dữ liệu của chủ trước nên cũng bị xóa.

Khi cài mới, tên tệp đơn vị lấy từ chính tệp nhúng. Bản đổi tên tạo tài khoản `pai` và `pai-memory`, cài
`pai.conf` và giữ hai slice gốc của trình cập nhật. Bộ đọc kiểm tra đường dẫn
cấu hình, kế hoạch đặt lại và mô hình theo tên trong bản phát hành. Bộ ghi
chỉ ghi theo bố cục đã cài. Kênh, khóa, hồ sơ và đường dẫn trình cập nhật giữ nguyên.

Nếu còn biên nhận chưa hoàn tất hoặc dấu chặn chuyển đổi, vòng cập nhật
thông thường dừng trước khi thay trình ghi. Lần đổi tên đầu tiên không
được tính là bản cập nhật rỗng. Các bản sau cần tệp thường `pai.target`
và bí danh cũ chính xác nếu có. Trình cập nhật kiểm tra lại quyền sau khi
chờ yên tĩnh, trước khi ghi cấu hình hoặc chuyển dịch vụ.

Bộ đọc chấp nhận đường dẫn cũ `/opt/lampOS/<part>/…/lamp-*` và đường dẫn
mới `/opt/pai/<part>/…/pai-*`. Trình cập nhật vẫn ở `/opt/lampOS/update`.
Đơn vị kích hoạt và dịch vụ tương ứng phải dùng cùng bố cục. Khi sắp xếp
thứ tự khởi động, hai tên của một dịch vụ chỉ được có một chủ thể. Chu trình
phụ thuộc qua hai tên cũng bị từ chối.

### Quyền ghi khi đổi tên

Tác vụ chuyển đổi chạy riêng và giữ khóa cập nhật. Tệp dịch vụ gốc của
7071 và các dịch vụ khôi phục giữ nguyên nội dung. Sau khi kiểm tra các
thư mục có thật và không đi qua liên kết tượng trưng, tác vụ ghi
`lamp-update.service.d/90-pai-product.conf` cuối cùng trong giao dịch.
Tệp chỉ cấp thêm quyền ghi cho `/opt/pai`, `/var/lib/pai/skills` và
`/var/lib/pai-skills-state`. Dấu `-` cho phép trình cập nhật khởi động để
khôi phục nếu thiếu thư mục. Khi hoàn tác, tác vụ rút tệp này trước tiên.
Ở cả hai chiều, tác vụ nạp lại cấu hình systemd và khởi động lại trình
cập nhật để áp dụng quyền trong không gian gắn kết mới. Nếu khởi động lại
thất bại, các dịch vụ sản phẩm vẫn bị chặn.

## `lampos-update-publish` · `min_updater >= 17`

```text
rename_gate_pass = https://github.com/autonomous-ai/physical-ai/issues/10966#issuecomment-<id>
LAMPOS_RENAME_GATE_PASS = PASS <rename_gate_pass> <promote_sequence> <commit> <sha256(manifest.json)>
```

[Stable promotion](../updates.md#selecting-a-published-build-for-the-stable-feed)

### S1–S7 qua trình cập nhật đã cài

Chỉ chạy trên máy ảo ARM64 systemd mới, cách ly và chỉ chứa dữ liệu giả.
Giữ khóa riêng trên máy ký ngoại tuyến. Trước khi tự nâng cấp, đặt tên máy
và /etc/hostname thành `lamp-f3a7`, cài khóa công khai thử nghiệm tại
`/etc/lampOS/update/key.pub` và hoàn tất thiết lập. Xác nhận trình cập nhật
mới và bộ hẹn giờ khôi phục. Gắn bản thử có `lampos-manifest.json` và
`lampos-rollout.json` đã ký cho đúng một máy vào `/opt/pai-bench/build/`.
Không dùng ảnh máy khách hàng, khóa phát hành hay bản 21525.

Đặt hai tệp Python từ `os/tools` trên đĩa chỉ đọc. Trong check.sh, chạy với
quyền root bên ngoài dịch vụ cập nhật. PIN là SHA-256 của tệp kê khai đã ký,
được kiểm tra độc lập. Mỗi lượt dùng máy mới. Dừng ngay khi gặp lỗi.

```sh
set -eu
printf '%s\n' 'synthetic stores only' > /run/pai-guest-rollback
python3 /media/seed/guest_migration.py "$LEG" --channel-url file:///opt/pai-bench/build/ --release-sha256 "$PIN"
```

Công cụ gọi `migration-check` rồi `migrate` với cùng tham số, kiểm tra biên
nhận của trình cập nhật và chỉ in thông tin bản dựng. Lưu cùng kết quả.
Phải so sánh độc lập trước và sau khi chuyển.

Với mỗi lỗi, máy chủ phải xác minh điểm ngắt, danh tính bản sao và toàn bộ
dữ liệu đã phục hồi trước khi khởi động lại chính máy khách đó để thử lại.
Đặt `guest_retry.py` cạnh `guest_migration.py` trên đĩa mồi. Tạo lại dấu máy
thử và gắn cùng bản dựng đã ký. Chạy
`python3 /media/seed/guest_retry.py "$BASELINE" "$PIN" "$CASE_ID"`.
Dùng 21233 hoặc 21434 và mã gồm chữ thường ASCII, chữ số hoặc dấu gạch nối.
Tách stdout khỏi stderr. Chỉ nhận một biên nhận JSON khớp với `ok` bằng
true khi mã thoát bằng 0. Thiếu biên nhận hoàn tác hoặc trạng thái thay đổi
sẽ chặn lần thử lại. Nếu có nhật ký dữ liệu, phải chờ lần ghi `Reversed`
cuối cùng khi thông tin bản sao riêng tư đã được xóa. Lần ghi `Reversed`
đầu tiên xảy ra trước khi dọn dẹp. Lưu bằng chứng của máy chủ cùng biên nhận.

- S1 so sánh sức khỏe cùng thời điểm sau khi khởi động lại, tác nhân và quyền ghi.
- S2 tạo dữ liệu trước rồi so sánh số lượng, mã băm và liên kết khuôn mặt từng người ở cả hai cây.
- S3 dùng bản sao sau khi chuyển. Trên máy ký ngoại tuyến chạy
  `python3 os/tools/guest_s3.py build S1_DIR "$PIN" GUEST_KEY lamp-f3a7 NEW_DIR LAMP_UPDATE`.
  Gắn NEW_DIR vào `/opt/pai-bench/s3`. Trên bản sao chạy
  `python3 /media/seed/guest_s3.py guest "$PIN" "$SECOND_PIN"` để cập nhật lần hai
  theo cách thông thường. SECOND_PIN là mã băm của tệp kê khai mới đã ký.
- S4 dùng hai bản sao riêng cho đặt lại và quên từng người. Kiểm tra cả hai cây và thử lại.
- S5 tạo liên kết và ứng dụng trước khi chuyển, so sánh kết quả chạy và tệp giữ lại.
- S6 chạy ngoại tuyến `python3 /media/seed/guest_migration.py S6-back --release-sha256 "$PIN"`
  sau khi chuyển. Kiểm tra dữ liệu sau khi khởi động lại. Dùng bản sao riêng
  cho ngắt tiến trình và ghi mới. Nếu bị từ chối thì chưa đạt.
- S7 ghi lại quá trình tự nâng cấp và khởi động lại. Chạy **từng** lượt từ cả
  21233 đã cài hai tác nhân và 21434. Kiểm tra riêng bốn bản cũ hơn.
  Chính trình cập nhật phải từ chối khi thiếu giấy phép, hết hạn, sai bản
  hoặc máy ngoài danh sách. Ghi mã thoát và thông báo. Lỗi công cụ thử
  không đủ làm bằng chứng. Chạy lại sau khi thành công và đối chiếu trạng thái.

Các ví dụ dưới đây chỉ dùng để chẩn đoán bản cũ. Không dùng thay cho
lệnh sản phẩm khi gặp lỗi hoặc làm bằng chứng cho S1–S7.

### Buộc quay lui trong máy ảo ARM64 dùng một lần

Ví dụ Cargo `guest-rollback` chỉ dùng trên máy thử. Trình cập nhật không
cài công cụ này. Khi biên dịch, đặt `GUEST_ENVELOPE_SHA256` bằng mã băm đã
đối chiếu độc lập của gói kê khai cục bộ có chữ ký. Dùng máy ảo systemd
`m3-trusted-test` mới, cách ly, chỉ có dữ liệu giả lập. Bật bộ hẹn giờ
khôi phục, chạy trình cập nhật đã tự nâng cấp, đặt bản phát hành thử và
khóa công khai trong `/opt/pai-bench`. Chỉ trên máy ảo đó, ghi
`synthetic stores only` vào `/run/pai-guest-rollback`. Chạy ví dụ bên ngoài
dịch vụ cập nhật. Công cụ chờ khóa tối đa 110 giây. Thư mục kỹ năng cũ
và thư mục trạng thái phải có sẵn như sau lần chạy kỹ năng đầu tiên.
Chẩn đoán nêu thao tác và đường dẫn dịch vụ hoặc quyền ghi, không ghi
nội dung dữ liệu riêng tư. Công cụ giữ khóa cập nhật, kiểm tra quyền có chữ ký,
chặn khởi động dịch vụ khi đổi tên và sao chép, kiểm tra dữ liệu từng
người cùng quyền ghi trong không gian gắn kết của trình cập nhật, rồi
buộc quay lui trước khi xác nhận. Hủy máy ảo sau mỗi lần thử. Phép thử
này chưa kiểm tra khởi động sản phẩm, xác nhận thành công hay triển khai
cho khách hàng.

### Giữ bản mới và kiểm tra khôi phục trên máy thử

Biên dịch ví dụ riêng `guest-forward` với cùng mã băm và giới hạn máy ảo
như trên. Bắt đầu từ máy ảo 21233 đã thiết lập xong, bật target cũ và có
thư mục trạng thái kỹ năng cũ. Giữ máy ảo cách ly. Sau khi khởi động lại,
gắn lại đĩa bản phát hành có chữ ký và tạo lại dấu hiệu máy thử trong RAM.

* `keep` kiểm tra trình cập nhật đã tự nâng cấp, chuẩn bị chương trình và
  tệp đi kèm theo chữ ký, sao chép dữ liệu riêng khi đã chặn ghi rồi xác
  nhận dịch vụ và quy tắc khởi động mới. Bản ghi riêng giữ danh sách đã
  bật, phiên bản cũ, bằng chứng từng người và mã lần khởi động. Nhân bản
  tại đây để thử độc lập. Lỗi khi chuẩn bị có thể để máy ảo bị chặn ghi.
* Sau khi khởi động lại, `verify` kiểm tra mã lần khởi động, bản đã cài,
  chương trình, quyền ghi, bản gốc và bản sao, danh tính dịch vụ và tình
  trạng trực tiếp. Thiếu phần cứng hoặc mô hình có thể làm phép thử thất
  bại. Chỉ xác nhận bản mới chưa chứng minh dịch vụ hoạt động.
* Trên bản sao máy ảo chưa thay đổi sau khi xác nhận, `restore` chặn cả
  hai nhóm tên, kiểm tra dữ liệu gốc, bản sao và tài khoản rồi khôi phục
  dịch vụ, danh tính, quy tắc khởi động và bản ghi phiên bản cũ. Dữ liệu
  thay đổi sẽ chặn khôi phục. Khởi động lại để thử bản cũ. Trình cập nhật
  vẫn ở mức 17. Không cho phép tự hạ cấp hay đặt lại máy. Chương trình
  và cấu hình không hoạt động có thể còn trên đĩa máy thử.

Khi bắt đầu từ bản cũ hơn, lưu bằng chứng bản có chữ ký, mức trình cập nhật,
lần tự nâng cấp và lần từ chối chuyển sản phẩm trước khi chạy các lệnh trên.
Số phiên bản giả lập không xác định được bản cũ nhất đang dùng.

Hai máy thử dùng ảnh nhà máy 17946 và bản nhóm 20631 kiểm tra commit phát
hành, chương trình khôi phục mức 14 và mã băm của 60 và 61 tệp unit tương
ứng theo thẻ `lampos-lamp-voice-<sequence>`. Cả hai ra đời trước hồ sơ
rô-bốt. Chỉ dùng hồ sơ đèn nhúng nếu cả hai tệp đều vắng mặt ở cả hai vị
trí. Hồ sơ thiếu một tệp sẽ chặn phép thử. Riêng bản 17946 thêm dịch vụ
Phonon và liên kết kích hoạt ở vị trí còn trống, rồi thu hồi khi khôi phục.

Chạy `guest-forward preflight` trên máy thử 17946 hoặc 20631 trước khi
tự nâng cấp. Sau khi xác nhận, cả hai chương trình cập nhật hiện tại và
khôi phục phải khớp bản ứng viên có chữ ký. Khi khởi động lại, báo riêng
thay đổi byte của SQLite đang dùng vì lúc mở bộ nhớ có thể ghi lại chỉ
mục tìm kiếm và cài đặt chung. Vẫn kiểm tra sự hiện diện và tính toàn vẹn
của cơ sở dữ liệu, dữ liệu từng người, các tầng, liên kết khuôn mặt và
tình trạng thực của sản phẩm. Bản sao lưu, bước sao chép, xác nhận và
khôi phục vẫn phải khớp từng byte.

Với 8474 (mức 8, 40 tệp unit tĩnh) và 9980 (mức 10, 41 tệp), cũng chạy
`preflight` trước khi tự nâng cấp. Máy thử xác định unit thiếu từ danh sách
đã chốt, chỉ thêm liên kết kích hoạt cho unit mới mà trình cài đặt bật,
từ chối xung đột và giữ trạng thái bật trước đó. Slice cha vẫn là tệp
thật. Ghi riêng kết quả tự nâng cấp và kết quả chuyển bản sản phẩm.

Với máy thử chưa có hồ sơ, chỉ tạo cặp tệp rô-bốt mặc định và dấu bộ phận
sau khi xác nhận bản sao dữ liệu riêng khớp từng byte, trước khi cho dịch
vụ chạy. Nếu ghi hồ sơ thất bại, dịch vụ vẫn bị chặn. Bỏ bản máy thử đó.
Kết quả khôi phục 21233 không áp dụng cho các bản cũ này.

Khi chạy trên máy thử mới, ghi các tệp `exit-note.conf` của sản phẩm vào
nhật ký cùng với unit. systemd cũng đọc cấu hình từ bí danh. Chỉ thu hồi
tệp cũ có mã băm đã chốt và cài tệp mới dưới tên unit chính. Khi quay lại
thì trả tệp gốc về chỗ cũ. Giữ nguyên tệp của trình cập nhật và khôi phục.

### So sánh hai lần khởi động máy thử

Dùng hai bản sao ARM64 cô lập từ cùng một ảnh, một bản chạy 21233 trước
khi chuyển và một bản khởi động lại sau khi chuyển sang 21436 có chữ ký.
Ở cùng thời điểm sau khởi động (60 và 90 giây), chạy
`guest-forward capture > baseline.json` trên 21233 và
`guest-forward compare < baseline.json` trên máy còn lại. Chỉ chuyển bản
ghi tương ứng. Vẫn cần dấu máy thử, mã băm bản ký và dữ liệu giả như trên.
Bản ghi không chứa thông báo trạng thái, giá trị môi trường hay khóa.

Mỗi dòng ghi tên và trạng thái unit cũ, tên và trạng thái unit mới rồi
kết quả. Các trường lần lượt là trạng thái nạp, hoạt động, trạng thái con,
kết quả, điều kiện và mã thoát. Với mẫu unit chỉ kiểm tra tệp. So sánh 61
unit đổi tên và bốn unit cập nhật giữ nguyên. Có thể chấp nhận cùng lỗi
cài đặt có sẵn nếu tệp khớp từng bản và systemd không yêu cầu nạp lại.
Thiếu unit, lỗi mới, tăng số lần khởi động lại hoặc mất chẩn đoán đều
không đạt. Vẫn kiểm tra bản sao lưu và dữ liệu từng người. Dùng `verify`
để kiểm tra sức khỏe tuyệt đối. Máy thử không thay thế kiểm tra trên đèn.

Máy thử 21233 phải có bốn mô hình khuôn mặt của Eyes. Khi chạy `keep`,
sao chép riêng các mô hình này cùng những mô hình mắt khác có trong danh
mục nếu đã cài. Đối chiếu kích thước và SHA-256 với danh mục tích hợp
và từ chối nếu bản ký ghi thông tin khác. Nguồn phải là tệp thường hoặc
liên kết chính xác tới kho mô hình. Giữ nguyên bản gốc. Dùng bản sao máy
thử mới cho lần diễn tập này.

Đối với dịch vụ Records chạy mỗi giờ, cả khi đã kết thúc thành công và
khi đang chờ lần kích hoạt đầu tiên đều được coi là bình thường. Trường
hợp chờ yêu cầu tệp cấu hình khớp từng byte, bộ hẹn giờ đã nạp và đang
chờ, chưa khởi động lại, cả thời điểm xét điều kiện và thời điểm chạy
đều bằng không. Điều kiện đã được xét mà không đạt vẫn chặn phép so sánh.

## Nhật ký hệ thống (#7254)

Quy trình phát hành không dùng `--image` hay `--journal-image`. Sau khi
chuyển đổi, đèn vẫn cần `lamp-journal-setup.timer` để xoá nhật ký hết hạn
trong `/var/lib/lamp-journal`. Nếu chỉ đổi bộ hẹn giờ, nhật ký cũ sẽ còn lại.

Khi tạo bản kê ngoại tuyến, `--journal-image robots/lamp` chỉ đưa sáu tệp nhật ký
trong `JOURNAL_FILES` (gồm cả bộ hẹn giờ xoá nhật ký đã giữ sau 72 giờ)
vào bản kê cho từng cấu hình phần cứng. Tùy chọn
`--image` dùng riêng cho toàn bộ ảnh hệ thống. Khi cập nhật, máy giữ lại
các chỉnh sửa cục bộ. journald đọc `ForwardToSyslog=no` ở lần khởi động
kế tiếp. Giới hạn 20 MiB không đảm bảo thời gian lưu cố định.

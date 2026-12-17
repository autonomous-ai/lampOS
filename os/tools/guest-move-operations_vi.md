# Điểm ngắt khi di chuyển trên máy ảo dùng một lần

Dùng cùng #11241. Giữ các phép thử nhật ký, khôi phục, kiểm kê, thử lại
và sức khỏe dịch vụ. Bộ này xác nhận lệnh gọi hệ thống và dữ liệu từng
người khi khôi phục. Nó không tự xác nhận toàn bộ quá trình di chuyển.
Chỉ dùng máy ảo ARM64 lamp-f3a7 cách ly với mạng loopback và dữ liệu giả
sau S1 trên bản di chuyển đã ký. Tách riêng 21233 và 21434. Không dùng
đĩa khách hàng. GDB có Python chỉ khởi chạy lệnh cập nhật chuẩn trong bản
sao, không gắn vào tiến trình đang chạy hay sửa chương trình đã ký.

Dùng bộ điều khiển máy ảo của guest_matrix.py với hai bước cut và recover
và biên nhận PAI-CUT. Bộ điều khiển phải nhận tên dòng mới và chọn đúng
ảnh đĩa. Chỉ tính máy ảo chạy trực tiếp. Thử một dòng trước khi chạy cả
bộ. Hết giờ, thiếu lệnh gọi, tiến trình chết, dừng sai chỗ, thiếu hỗ trợ
GDB hay giả lập đều không được tính. Chỉ chia sẻ kế hoạch và biên nhận.

## Chuẩn bị

1. Làm theo os/tools/guest-moves_vi.md ở quiet/guest-moves 63f8fd4d1b.
   Đặt ví dụ đã biên dịch tại /opt/pai-bench/guest-people, lưu proof.key
   và các tệp JSON trong /opt/pai-bench/people (0700) trên đĩa bản sao.
   Dừng các dịch vụ ghi khi chụp. Cần Hermes với liên kết tuyệt đối nội
   bộ và OpenClaw. Giữ nguyên kiểm tra máy ảo và mã băm bản đã ký.
2. Tạo hai người và chụp before.json. Riêng 21233, chạy một lần
   `python3 -B guest_move_gdb.py` trước khi chuyển để kiểm tra hai tác
   nhân và lưu mã băm. Giữ ảnh đĩa sạch đã tắt cho chiều đi. Không lưu
   dấu trong /run vì mỗi check.sh tự tạo dấu mới.
3. Trên bản sao khác, kiểm tra điều kiện, chạy migrate, xác nhận dịch vụ,
   chụp live.json, quên người đầu, chụp forgot.json, thêm ký ức cho người
   còn lại rồi chụp written.json. Chạy `python3 -B guest_move_gdb.py`
   để lấy plan.json. Giữ ảnh đã tắt cho chiều về. Mỗi dòng dùng một bản
   sao mới. Không có liên kết cần đổi thì phần đó vẫn chưa được kiểm tra.

## Chạy và đọc kết quả

Trong os/tools trên máy chủ, đặt PIN là mã băm đầy đủ của phong bì đã ký,
DRIVER là đường dẫn tuyệt đối tới bộ điều khiển máy ảo. Thử trước với
`--only 21233-forward-store-0-rename-before` cho 21233. Mỗi lần dùng thư
mục kết quả mới.

```sh
python3 -B guest_move_matrix.py run plan.json "$PIN" "$DRIVER" results
```

Kế hoạch gắn với số bản, mã băm và thứ tự kho cùng liên kết trong nhật ký.
Kiểm tra trước và sau renameat2 với NOREPLACE, fsync thư mục đích và nguồn
theo từng bộ mô tả tệp, symlinkat, fsync tạm, renameat thay liên kết và
fsync cuối. Liên kết luôn đổi dưới tên cũ. Điểm sau đổi tên nhật ký vẫn
ở trước lúc đồng bộ thư mục. Kiểm tra cả ba lần ghi Verified. Giữ các
dòng nhật ký đã đồng bộ và nhánh hủy Reversing của #11241.

Cắt điện máy ảo trong vòng 90 giây khi tiến trình đang dừng, rồi khởi động
lại đúng đĩa để tự khôi phục. Không thay bằng dừng tiến trình. Cần mã khởi
động mới, bản cũ, chỉ đích cũ hoạt động và không còn việc chờ. Chiều đi
phải khớp before.json. Chiều về phải xác minh đủ năm lần chụp của Quiet,
giữ việc quên người đầu và ghi mới của người còn lại. Đối chiếu requested.json
với cả hai biên nhận mỗi dòng. Thiếu biên nhận, đổi thứ tự kho hay sai bản
thì không tính. Giữ dòng lỗi và kế hoạch gốc. Kiểm kê ngoại tuyến và thử
lại riêng trước khi kết luận.

## Kiểm kê và tạo lại thư mục cha

Dùng #11241 tại c11006f588 cho 62 cặp cố định của bản 46d035c019.
Nhật ký ảnh vẫn ở `/var/lib/lamp-journal`. Nếu có thêm thư mục
`/var/lib/pai-journal` thì kiểm tra thất bại. Với bản 21651, giữ
fce40a3838 và 63 cặp. Hiệu chuẩn lại khi đổi danh sách.

Bộ quan sát kiểm tra riêng các cặp đường dẫn cố định và các thư mục riêng
của ứng dụng. Kho được ghi là vắng phải thiếu ở cả hai tên. Nếu bản mới
đổi danh sách, đối chiếu với crates/update/src/private_stores.rs trước khi
tính kết quả. Không dùng kế hoạch từ bản sao có thứ tự kho khác.

Nếu thiếu thư mục cha cũ, kiểm tra đồng bộ thư mục tạm, lần ghi Restoring
thứ hai với định danh đã ghim, đổi tên và đồng bộ cả hai thư mục cha. Nếu
đã đủ thư mục cha thì chỉ có một lần ghi Restoring. Sau khi khôi phục,
quét lại tên cũ và đối chiếu mã băm có khóa của từng cặp thiết bị và inode
cùng liên kết công khai của ứng dụng và liên kết tuyệt đối của Hermes.
Kiểm tra cả hai tiền tố công khai ngay cả khi thư mục riêng đã bị xóa.
Trong lúc đổi tên, liên kết nguồn có thể tạm mất đích cho đến khi đồng
bộ xong hai thư mục cha và xử lý liên kết. Còn liên kết tạm, đổi inode hay còn
tên kho mới đều thất bại. Vẫn cần kiểm kê nội dung riêng.

Biên nhận khôi phục còn ghi hai lần các slice đang hoạt động của bản mới
sau khi khởi động lại, trước và sau khi kiểm tra từng người và các kho.
Đối chiếu hai danh sách trong `recover.json` với lần đo ngay sau khi hoàn
tác trên #10966 (c7784894423). Danh sách rỗng nghĩa là không có slice nào
đang hoạt động. Giá trị null nghĩa là không đo được. Riêng trạng thái
slice chưa chứng minh dịch vụ đang chạy. Kiểm tra riêng nếu slice vẫn còn.

## Kiểm tra khi S1 tự hoàn tác trong cùng lần khởi động

Chỉ trên máy ảo dùng một lần của #10966 có dấu kiểm thử dữ liệu giả, chạy
`python3 -B guest_move_matrix.py slices` bằng quyền root trước khi chuyển.
Lưu riêng đầu ra trên máy chủ thành before.json. Nếu S1 tự hoàn tác, chạy
lại trên chính máy ảo đó trước khi khởi động lại và lưu thành after.json.
Cần cgroup v2, danh sách công việc systemd trống và hai lần đọc giống nhau
cách nhau hai giây. Nếu chưa ổn định hoặc thiếu dữ liệu, đọc lại và giữ
nguyên các dịch vụ. Trên máy chủ chạy

```sh
python3 -B guest_move_matrix.py compare-slices before.json after.json
```

Chỉ so sánh cùng bản sao. Lệnh từ chối nếu khác mã khởi động hoặc bản cài
và in các slice đã thay đổi. Danh sách gồm cả tiến trình trong nhóm con,
nên một PID có thể xuất hiện ở cả nhóm cha và con. Null là không có nhóm,
[] là nhóm trống. Giữ kín PID, chỉ báo tên slice, trạng thái và số tiến
trình. Phép kiểm tra này bổ sung cho lần đo sau khi khởi động lại.

## Kiểm tra các biên nhận đã lưu

Giữ riêng kế hoạch hiệu chuẩn đầy đủ ban đầu cho từng bản nền. Đối chiếu
số thứ tự và mã băm của phong bì với bản phát hành đã ký độc lập. Trên
máy chủ, truyền kế hoạch đó, mã băm độc lập và các thư mục kết quả không
trùng nhau của cùng một lần hiệu chuẩn.

```sh
python3 -B guest_move_review.py plan.json "$PIN" smoke-results remaining-results
```

Không dùng requested.json của một hàng thay cho kế hoạch đầy đủ. Công cụ
kiểm tra lại từng cặp sự kiện và từ chối hàng, nonce hoặc ổ đĩa bị dùng lại
giữa các đợt. Nếu chưa đủ, công cụ báo hàng đầu tiên còn thiếu và thoát
với mã 1. Kết quả đầy đủ chỉ áp dụng cho kế hoạch đã cung cấp. Kiểm tra
riêng bằng chứng ngắt điện của máy chủ. Lệnh này không xác thực máy chủ
hay chứng minh lần hiệu chuẩn đã bao quát đúng bố cục dự kiến.

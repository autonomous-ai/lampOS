# Phát hội thoại không gọi tên • #10792

Công cụ này yêu cầu các dịch vụ đã đổi tên thành pai-name, pai-voice và pai-ears.

Chỉ dùng đèn đã đặt lịch, được phép SSH và phát âm thanh. Không thử đèn
khác cùng phòng. Không thử trong giờ nghỉ 12:30–13:30. Dành ít nhất
48 phút và thời gian lấy khóa. Không thay đổi trạng thái tắt tiếng hoặc
công tắc riêng tư.

## Chuẩn bị trên máy Mac

Dùng Python 3.12, uv và FFmpeg (bản tham chiếu 9.1). Trong thư mục
`os/tools/quiet`, đặt `Q=$PWD`, rồi chuyển sang một thư mục riêng
mới ngoài kho mã. Chạy các lệnh tải, trộn và tạo bộ phát trong
[hướng dẫn gốc](../room-leg.md#prepare-once-off-the-lamp). Không đưa
âm thanh hoặc bản chép lời vào kho mã.

Mỗi đoạn dài 600 giây, mono PCM16 ở 16 kHz, lấy 9.600.000 mẫu đầu tiên.
Hai đoạn từ [AMI Meeting Corpus](https://groups.inf.ed.ac.uk/ami/corpus/)
của AMI Consortium, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/),
được trộn từ bốn kênh tai nghe theo mốc thời gian và áp dụng hệ số
khuếch đại của bộ thử tại bàn.

| Thứ tự | Nguồn | Giây | LUFS tích hợp |
|---|---|---|---|
| Nhiều giọng | ES2010b | 90–690 | −34,1 |
| Truyền hình | NASA Crew-9, giảm 2,5 dB | 120–720 | −34,0 |
| Họp | ES2002b | 260–860 | −35,2 |

Không thấy từ Lamp hoặc Lamps trong chú thích AMI, phụ đề NASA và
kết quả Whisper large-v3-turbo chạy cục bộ. Cách kiểm tra này có thể
bỏ sót. Xác nhận nguồn trước khi dùng `--reviewed-no-name`. Nếu đổi
nguồn, kiểm tra lại cả ba đoạn và mức âm. So sánh với
[manifest](../room-manifest.json) và dừng nếu khác. Dùng cùng bộ phát
và thiết bị cho hai lần thử. Xác nhận đầu ra và mức âm thực tế tại bàn.
Mac 3 dùng mức thử 70. Chương trình không đổi âm lượng.

## Chạy và đọc kết quả

Đặt LAMP là tên ngắn của đèn đã đặt và BUILD là số bản đã cài. Dùng
[lệnh chạy](../room-leg.md#run-once-per-approved-build) với cấu hình SSH
của lamp-lock.sh. Chỉ chạy lại khi có lịch riêng cho bản sửa đã cài.

Khóa được gia hạn tự động. Chương trình chỉ đọc trên đèn, kiểm tra máy,
bản cài, tệp thực thi và phiên dịch vụ. Cần 15 phút liên tục không có
khuôn mặt. Kiểm tra mỗi 20 ms, dừng khi có mặt người, mất khung quan
sát, dữ liệu cũ, tắt tiếng hoặc đóng công tắc. Mất tín hiệu giám sát
một giây khi phát cũng dừng máy Mac. Dừng bằng tay nếu có người ngoài
tầm nhìn của camera.

Trước khi kết nối SSH với trình giám sát, máy Mac kiểm tra âm lượng và
trạng thái tắt tiếng bằng AppleScript và CoreAudio. Khi giám sát, máy đọc
trực tiếp CoreAudio mỗi hai giây và kiểm tra đầu ra mặc định trước và sau
khi đọc. Mẫu hết hiệu lực sau năm giây kể từ lúc bắt đầu đọc. Nếu thiếu
thuộc tính âm lượng chính hoặc tắt tiếng, máy cũng dừng. Thời điểm quan
sát phải dương và quyền thu âm chỉ có hiệu lực tối đa 50 ms từ lúc đó.
Cả `privacy-stale` (hết hạn trước khi đọc) và `privacy-expired-during-read`
(hết hạn trong khi đọc) đều buộc dừng ngay, không thử lại.

Đọc nhật ký mỗi 15 giây. Chỉ gửi trạng thái và tổng số. Đếm từng lần
nghe tên với điểm ≥0,900 từ tín hiệu sẵn sàng đến lúc xác nhận phát xong, có sai
lệch do SSH và khởi động afplay. Giữ khóa và giám sát đến khi nhận báo cáo đầu tiên bao trùm thời điểm phát xong (tối đa 80 giây). Nếu mất mẫu thì hủy kết quả. Chờ thêm 10 giây cho câu trả lời muộn.
Đếm một lần cho mỗi yêu cầu đã quyết định phát, kể cả câu nối tiếp.
Báo riêng số yêu cầu có âm thanh đầu tiên hoặc chuyển âm thanh tới loa.
Nhật ký không chứng minh âm thanh thực sự nghe được. Chỉ đạt khi không
có lần nghe tên hay trả lời nào. Một lần đã là 2 lần/giờ.

Mất nhịp, mất âm thanh, phát thiếu hoặc đổi bản làm kết quả không hợp lệ.
Mã thoát 0 là đạt. JSON có passed=false là không đạt. Thiếu JSON là chưa
hoàn tất. Chỉ chia sẻ số bản, mã băm và JSON cuối. Giữ kín nhật ký khóa,
địa chỉ, âm thanh và lời nói.

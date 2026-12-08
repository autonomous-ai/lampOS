# Nhận diện bo HAT

Phần 1 của #9865 chặn reset và tắt máy ngoài ý muốn trên HAT v2. Chưa thêm
đường âm thanh, quạt hay ánh xạ đầu vào v2. Phiên bản HAT là phần cứng,
không phải phiên bản runtime cũ/mới.

Controls quyết định một lần trước khi lấy GPIO trong `serve`, `probe` hoặc
`discover-head` thật. Journal ghi `hat_board`, hai tín hiệu, `final_for_run:
true` và `elapsed_us`. Không có biến môi trường ghi đè hoặc thử lại khi USB
xuất hiện. Trước quyết định không có nguồn reset; USB đến muộn không bật
reset trong lần chạy đó.

- USB đúng `2886:0019`, hoặc PL4 giữ LOW với cả pull-down/pull-up, hoặc giữ
  HIGH với cả hai: v2. Bằng chứng v2 thắng kể cả khi có C-Media.
- Quét USB đầy đủ thấy C-Media `0d8c:0014`, đồng thời PL4 đi theo từng bias:
  v1. Giữ nguyên cấu hình và sự kiện.
- Thiếu, lỗi hoặc mâu thuẫn: unknown. Giữ hành vi v1 trừ reset luôn tắt.

Không suy từ tên USB, số card ALSA, chip GPIO tồn tại hoặc một lần đọc chân
nổi. Quét tối đa 512 mục, 16 byte mỗi ID; quét thiếu không chứng minh v1.
PL4 là chip1 dòng 4, chỉ làm **input**, ổn định 10 ms cho mỗi bias. Hai lần
cùng mức cho `wired_low`/`wired_high`; LOW/HIGH là `floating`, HIGH/LOW là
`inconsistent`, lỗi là `unavailable`.

Trên v2, cả đường touch và legacy bỏ toàn bộ GPIO tay cũ trước khi mở:
chip0 100 reset, 99 primary và 37/96/97/98 head. Không probe các chân head
đó. Đổi tên trong tệp pins không khôi phục được nguồn cũ. Giữ pad năm giây
không thành reset/shutdown. Privacy độc lập vẫn chạy. Không chọn slide privacy thì health hiện tại báo
đầu vào tay chưa có; phần 4 chưa cung cấp đầu vào thay thế. Không đổi tệp pins hay
unit sản phẩm. Ánh xạ pad active-low và nút mới thuộc phần 4.

Từ chối khám phá head v1 bằng phần cứng trên v2; `probe` không mở GPIO tay
cũ. Không drive 97; chặn 344 trước mọi GPIO open/probe trên mọi bo, kể cả đường
dẫn thiết bị khác tên. Replay và khám phá từ tệp vẫn offline;
calibrate MPR vẫn chỉ dùng I2C. Không ghi amp hoặc quạt.

Mục tiêu độ trễ nhận diện đầu phiên dưới 50 ms, gồm 20 ms ổn định probe;
không thêm polling/debounce khi nhận đầu vào. Chưa đo GPIO/sysfs thực, chưa
chứng minh nút/reset v1 hoặc chân v2 trên đèn. Người được phép kiểm tra reset
v1 phải dùng bus riêng không có bộ thực thi reset, không xóa dữ liệu chủ đèn.

[English](../hat-board.md).

Hardware kiểm tra hai bo theo #7570: v1 phải có sự kiện primary/reset trên bus
riêng, khi `lamp-setup-reset.service` đã dừng; v2 cần đủ 15 phút không có
sự kiện reset và không claim GPIO cũ. Chỉ dùng artifact ARM64 cùng SHA256
được ghim trong biên bản build trên #9874. Chưa có biên bản thì chưa chạy.
Quy trình, khôi phục và mẫu ROW ở tài liệu kiểm chứng bên dưới.

[Kiểm chứng host](../verification/hat-v2-reset-20261208/README.md).

# Dữ liệu đầu vào cho kết luận hội thoại của mục tiêu 2

`tools/quiet/talk_verdict.py` đọc bảng TSV dạng số riêng cho từng bản dựng và
cấu hình đã được xác minh. Công cụ không đọc bản ghi âm trong phòng. Trước khi
chấm, cần đối chiếu bản dựng, cấu hình, nguồn và khoảng thời gian hợp lệ với
biên bản chạy; không thể suy ra các thông tin này từ mã khối.

```sh
python3 -B tools/quiet/talk_verdict.py ROWS.tsv
```

Các cột bắt buộc là `arm`, `block`, `minutes`, `replies`, `status`,
`repeat_minutes` và `replies_in_repeat`. Mã nhánh gồm `d` (họp), `p`
(cuộc gọi tại bàn) và `m` (nội dung đa phương tiện). Trạng thái là `valid`
hoặc `void:<reason>`. Các cột tùy chọn `held_back`, `held_simple`, `ours` và
`source` giữ nguyên ý nghĩa. Cụ thể, `replies` đã loại các lượt do bài kiểm
tra tạo cho đèn và những câu trả lời trong cửa sổ của chúng; `ours` chỉ báo
cáo riêng, không trừ lần nữa. Số phút lắng nghe vẫn nằm trong mẫu số.

Mọi dòng được kiểm tra trước khi in kết quả. Công cụ từ chối bảng rỗng, tiêu
đề bắt buộc bị thiếu hoặc trùng, số cột không khớp, mã nhánh lạ, thiếu mã
khối, trạng thái không hợp lệ, số âm hoặc không hữu hạn, số câu trả lời
không nguyên, khối hợp lệ có thời lượng bằng 0 và dòng trùng
`(arm, source, block)`. Số phút lặp không được vượt thời lượng khối; số câu
trả lời trong phần lặp không được vượt `replies + held_back`. `source`
thiếu hoặc rỗng được hiểu là `sat`. Nguồn khác nhau có thể dùng lại mã khối,
nhưng người chấm phải xác minh đó là các khối riêng biệt. Giá trị đếm tùy
chọn bị bỏ trống vẫn dùng mặc định cũ; điều đó không chứng minh quan sát
tương ứng đã được thu thập.

Mã khối và nguồn có khoảng trắng ở đầu hoặc cuối bị từ chối, kể cả nguồn
chỉ gồm khoảng trắng; nguồn rỗng vẫn được hiểu là `sat`.

Dữ liệu không hợp lệ in `INVALID INPUT` ra stderr, không in kết luận ra
stdout và thoát với mã 2. Bảng hợp lệ nhưng thiếu nhánh vẫn báo cáo các
nhánh có mặt, song cho `GOAL NOT MET missing_arms=...` (với phần giải thích
thông thường ở giữa). Chỉ đủ cả ba nhánh mới có thể đạt mục tiêu: mỗi nhánh
cần ít nhất 1,5 giờ và không quá 1 câu trả lời không mong muốn mỗi giờ.
Các ngưỡng này không thay đổi. Bảng hợp lệ thoát với mã 0 dù đạt hay không
đạt; phải đọc kết luận, không coi mã thoát thành công là MET.

Kiểm tra hồi quy bằng dữ liệu tổng hợp, từ `tools/quiet/`:

```sh
python3 -B -m unittest test_talk_verdict
```

Các bài kiểm tra bao gồm bảng rỗng hoặc thiếu nhánh, thời lượng bị tăng do
khối trùng, số đếm sai, mã thoát CLI và các quy tắc hiện có về thời lượng,
phần lặp, dòng bị giữ và lượt do bài kiểm tra tạo. Chúng không xác nhận
kết quả nào trên đèn.

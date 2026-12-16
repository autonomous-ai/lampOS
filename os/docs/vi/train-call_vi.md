# Thử nhanh câu gọi mới trên máy Mac

Đây là tác vụ huấn luyện ngoại tuyến cho câu gọi ngắn bằng tiếng Anh.
Chế độ `quick` chỉ dùng giọng tổng hợp, không tốn tín dụng dịch vụ giọng nói,
không đọc bản ghi kiểm thử, không thay mô hình trên đèn và không cài lên robot.

Từ `os/`, làm theo [các lệnh chuẩn bị](../train-call.md) để biên dịch
`lamp-name` ở chế độ release, tạo môi trường Python 3.12 và tải hai mô hình
openWakeWord cùng giọng Piper và tệp cấu hình. Tác vụ kiểm tra SHA-256 trước
khi dùng. Chạy thử như sau.

```sh
sh models/training/name/run.sh test_quick.py
sh models/training/name/run.sh quick "Hey Reachy" --near "Hey Richie" --near "Hey Ricky" \
    --near "Hey peechy" --near "Hey Rita" --near "Hey Richard"
```

Piper đọc “Reachy” với âm /k/. Dùng “Reechy” để có âm /riːtʃi/ và lưu cả hai cách viết. Kiểm tra cách phát âm trước khi dùng tên mới.

Mỗi lần chạy tạo thư mục riêng trong `.cache/name/quick/`. Giữ `name.onnx`,
`scores.json` và `replay.tsv` cùng nhau. Chỉ khi hoàn tất mới có bảng điểm.
Muốn dùng lại âm thanh tổng hợp cho cùng câu gọi, thay các tùy chọn `--near`
bằng `--reuse` kèm đường dẫn tuyệt đối đến thư mục cũ. Giữ thư mục cũ vì lần
chạy mới liên kết đến các tệp đó. Nếu dùng kết quả để tinh chỉnh mô hình,
cần bộ kiểm tra độc lập mới.

Giọng Piper en_US-libritts-high dùng LibriTTS (Zen và cộng sự, 2019, CC BY 4.0).
Tách riêng 113 giọng có mã chia 8 dư 7 trước khi tạo âm thanh. Dùng 791 giọng
còn lại để huấn luyện mạng tích chập theo thời gian với đầu vào 16 × 96 trong
1.800 bước. Thay đổi tốc độ, âm lượng, nhiễu và thời điểm bắt đầu.

`lamp-name check` chạy mô hình đã xuất với ngưỡng 0,9 và bước 10 ms.
Trình kiểm tra chỉ ghi sự kiện khi điểm hạ xuống. Mỗi tệp có thêm 2,11 giây
im lặng để kết thúc lần nhận cuối. Không tính thời gian này vào mẫu số.
Nếu thiếu kết quả hoặc điểm vượt ngưỡng mà không có sự kiện, tác vụ báo lỗi.
`call` đếm số câu gọi nghe được trong 113 câu. `near` đếm số lần nhận nhầm
trong 226 câu dễ nhầm. `talk` đếm sự kiện trên 226 câu hội thoại tổng hợp,
nghỉ 200 ms giữa các câu và thêm một giây im lặng cuối cùng. Tần suất mỗi giờ
bằng số sự kiện nhân 3.600 chia cho số giây âm thanh. Mẫu ngắn không đủ
để kết luận về tần suất trong phòng thật.

## Hey Reachy trên Mac 3 ngày 15 tháng 12 năm 2026

Trên M2 Ultra, tác vụ không dùng tín dụng giọng nói. Mã SHA-256 của mô hình
là `c6010f0e082ee44e66b3831971e5955cb956e12925289a225702718ebf03d23c`.
Tạo giọng đã sửa, huấn luyện và kiểm tra lần đầu mất 904 giây. Phát lại
cùng mô hình với phần im lặng bổ sung mất 232 giây. Chỉ dùng kết quả sau
khi sửa. Loại bỏ đợt phát âm sai với âm /k/.

Nghe được 111/113 câu gọi (98,2%) và nhận nhầm 17/226 câu khác, gồm bảy
“Hello Reachy”, sáu “They said Reachy”, hai “Hi Reachy”, một “Hey Rita”
và một “Hey Ricky”. Không nhận nhầm câu nào trong 16 câu “Hey Lamp”.
Không có sự kiện trong 369,19 giây hội thoại tổng hợp (quan sát được 0 lần/giờ).
Chưa thử trên robot hoặc với giọng người thật.

Mức `qualified` cần kiểm tra độc lập trên robot đích. Nghe được ít nhất
475 trong 500 câu gọi phát lại, kiểm tra 200 câu không gọi, đo riêng giọng
người thật tại bàn và xác nhận robot trả lời. Hội thoại trong phòng có tối
đa một lần đánh thức nhầm mỗi giờ. Giữ câu gọi hiện tại cho đến khi đạt yêu cầu.

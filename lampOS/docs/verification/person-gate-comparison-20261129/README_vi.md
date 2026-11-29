# Bộ lọc người: bản hiện tại so với bản đề xuất đã công bố

**29 tháng 11 năm 2026 — CHƯA ĐẠT.** Đây là phép so sánh hiện tại/mới theo
[#8971](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7253669024).
Bản đề xuất loại ảnh đồ vật không đổi, nhưng cũng loại ảnh người không đổi.
Dịch chuyển tọa độ nhân tạo lại làm ảnh người trên giấy/màn hình được nhận.
Các kết quả này chưa chứng minh sự hiện diện thật hay đủ điều kiện bật mặc định.

## Phiên bản, dữ liệu và mẫu số

- Hiện tại: `b3a58f3ab2db4d927e35d6054940d45bd18d1ccd`.
- Đề xuất: [#8975](https://github.com/autonomous-ai/lampOS/pull/8975),
  `22931e0f8c43d6be90d2a2e38975d6cc88e46dbd`,
  `LAMP_EYES_CONFIRMED_PERSON=on`.
- Cả hai dùng ngưỡng phát hiện 0.60. Unit sản phẩm ở cả hai phiên bản không
  bật `--leave-still-faces`; giá trị mặc định của bộ phân tích là false.
  Bản đề xuất gọi `person::Person::why_not` sau bộ lọc cũ tùy chọn. Chế độ
  count vẫn giữ mọi phát hiện, không phải cột đề xuất trong báo cáo này.
- Bộ [5b đã đóng băng](https://github.com/autonomous-ai/lampOS/pull/8980)
  có 3,636 ảnh: 1,808 hiệu chỉnh và 1,828 kiểm tra. Nhánh kiểm tra có 960
  điều kiện đồ vật, 67 ảnh người công khai chính, 36 người dựng chính và
  16 điều kiện không rõ nhãn. Các biến thể ảnh người khác vẫn có trong báo
  cáo số liệu. Không cộng các tập con chính chồng lấp vào tổng số.
- Giữ nguyên cách chia cũ, nhưng kết quả đã được xem ngày 28 tháng 11.
  Đây là kiểm tra hồi quy với mã cố định, không chọn lại ngưỡng và không
  phải phép xác nhận trên tập kiểm tra mới chưa từng được xem.
- Phần trăm là số ca có **ít nhất một khung được nhận / mọi ca đã dự kiến**
  trong nhóm. Không phát hiện được vẫn tính là không giữ được người.
  Nhãn chưa rõ được giữ riêng, không tính là đồ vật hoặc người. Biến thể
  từ cùng nguồn có tương quan, không phải các lần ngồi hay thử giả mạo độc lập.

Đầu vào là các phát hiện CPU YuNet đã lưu, giữ nguyên thứ tự. Đã kiểm tra
mã băm của cả 3,636 ảnh. Mã detector và picture không đổi từ 5b; điều này
không chứng minh suy luận CPU giống runtime sản phẩm. Chạy đúng các module
Rust person và facing, cùng kiểu `Face` và ba hằng số chuyển động được trích
nguyên văn từ phiên bản đã chốt. Không huấn luyện hay chỉnh model/ngưỡng.

## Ảnh không đổi

Mỗi ảnh bắt đầu với trạng thái rỗng. `fresh` xử lý một khung; `static` lặp
lại cùng phát hiện 21 lần, cách nhau 500 ms, từ 0 đến 10 giây. **Đây là
đối chứng ảnh không đổi, không phải hành vi ngồi yên được quan sát ở người.**
Cả hai cách cho cùng kết quả trên nhánh kiểm tra:

| Nhóm kiểm tra | Hiện tại nhận | Đề xuất nhận |
| --- | ---: | ---: |
| Đồ vật bị nhận nhầm là người | 29.48% (283/960) | 0.00% (0/960) |
| Ảnh người công khai chính được giữ | 67.16% (45/67) | 0.00% (0/67) |
| Người dựng chính được giữ | 100.00% (36/36) | 0.00% (0/36) |
| Mọi điều kiện người, chẩn đoán | 34.98% (298/852) | 0.00% (0/852) |

Số ca nhận ở khung cuối bằng số ca nhận ở ít nhất một khung. Trong nhánh
hiệu chỉnh, hiện tại nhận 339/956 điều kiện đồ vật và 49/67 ảnh người chính;
đề xuất nhận không ca nào ở cả hai cách lặp ảnh. Những số không này không
chứng minh khả năng phân biệt người và vật: cả hai đều chưa chuyển động.

Chỉ xét điều kiện chất lượng cần thiết, `person::poor` cho qua 30/67 ảnh
người chính, 181/960 đồ vật và 36/36 người dựng chính tại tọa độ gốc. Qua
chất lượng không có nghĩa là hiện diện đã xác nhận. Phép đo dùng đúng kiểm
tra điểm 0.80, chiều cao, biên, mốc và góc yaw/pitch ước tính của mã đề xuất,
không dùng phép gần đúng điểm/chiều cao/không cắt biên trong 5b trước đây.

## Đối chứng dịch chuyển nhân tạo

Với mọi ca dương và âm như nhau, dịch tất cả hộp và mốc ngang 0, 0.03 rồi
0.06 chiều rộng ảnh tại 0, 0.5 và 1 giây; giữ 0.06 đến 10 giây. Đây là sửa
hình học đầu ra detector, không phải chuỗi chuyển động dựng hình, chạy lại
model, quay đầu, ước tính camera chuyển động hay phản ứng thật với lời nhắc.
Mỗi ca lại bắt đầu với trạng thái rỗng.

| Nhóm kiểm tra | Hiện tại nhận | Đề xuất nhận |
| --- | ---: | ---: |
| Đồ vật bị nhận nhầm là người | 29.48% (283/960) | 18.85% (181/960) |
| Ảnh người công khai chính được giữ | 67.16% (45/67) | 44.78% (30/67) |
| Người dựng chính được giữ | 100.00% (36/36) | 100.00% (36/36) |
| Mọi điều kiện người, chẩn đoán | 34.98% (298/852) | 18.66% (159/852) |

181 ca đồ vật được nhận gồm 89/268 ảnh mô phỏng màn hình, 90/268 ảnh mô
phỏng bản in và 2/308 điều kiện đồ vật công khai. Hiện tại tương ứng nhận
139, 138 và 6. Các nhóm âm khác đều không được nhận ở cả hai cột. Trong
nhánh hiệu chỉnh, cùng can thiệp này làm đề xuất nhận 220/956 đồ vật và
37/67 ảnh người chính.

Đối chứng cho biết quy tắc làm gì khi hình học đủ điều kiện di chuyển.
Nó không ước tính tần suất người thật, bản in cầm tay hay màn hình tạo ra
chuyển động đó. Khả năng giữ người và nhận nhầm trong chuỗi vật lý/thời gian
vẫn chưa được đo. Không thay thử nghiệm lời nhắc bằng đối chứng này.

## Hồi quy bàn làm việc riêng

Trưởng nhóm cung cấp hai báo cáo số đã có từ cùng bàn không có người và
một khung đã lưu. Khung trước không có. Báo cáo không chứa mốc khuôn mặt.
Không đọc thêm từ đèn hoặc thu khung mới.

- Hai điểm quan sát 0.6167443 và 0.7450857 đều qua ngưỡng hiện tại 0.60
  (2/2) và đều trượt ngưỡng đề xuất 0.80 (0/2). Hàm Rust thật trả `Faint`
  trước khi dùng các mốc chưa có. Không tạo mốc giả thay dữ liệu thiếu.
- Chạy lại CPU YuNet trên khung đã lưu phát hiện một khuôn mặt với điểm
  **0.82739699**, so với **0.7450857** trong báo cáo. Điểm và mốc khôi phục
  là quan sát offline riêng; chưa tái lập điểm bus gốc. Chưa kết luận nguyên
  nhân chênh lệch.
- Phát hiện khôi phục qua `person::poor`. Hiện tại nhận (1/1); đề xuất loại
  ở khung đầu và khi lặp không đổi (0/1) vì chưa xác nhận. Dịch chuyển nhân
  tạo làm đề xuất nhận (1/1).
- Ngay cả khi bật bộ lọc cũ tùy chọn, hộp báo cáo cao hơn ngưỡng người 0.14.
  Hồi quy hộp làm tròn xác nhận rằng lặp nửa giờ vẫn không dạy bộ lọc đó
  loại hộp này.

Hai báo cáo không phải hai cảnh độc lập. Giữ hồi quy bàn riêng khỏi mẫu số
5b. Thư mục bằng chứng này không chứa khung ảnh, bản tin bus thô, ID theo
dõi, ID thiết bị hay đường dẫn cục bộ.

## Thử lời nhắc và xác minh

[Quyết định 09:02](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7249172153)
gọi hành vi setup là `trial_cue`, nghĩa là đã quan sát phản ứng với thử thách,
và rút lại tuyên bố chứng minh người sống. Module #8975 đã công bố không
có giao diện nhận lời nhắc. Không trình bày quy tắc dịch chuyển và thử thách
setup như cùng một triển khai đã đo. Mã setup chính xác còn đang chờ ở lần
so sánh đầu. Phụ lục dưới đây chốt mã hình học đã công bố sau đó; kết quả
toàn bộ chuỗi lời nhắc vẫn chưa được đo.

Replay hoàn tất 10,908 hàng, không lỗi xử lý. Cả 29 kiểm tra Rust đều qua:
các kiểm tra upstream giữ nguyên và bảy đối chứng thêm. Đối chứng cũng tái
lập ba điểm yếu của bản công bố: khuôn mặt gần nhau có thể truyền xác nhận
ngay trong một khung; chuyển động có thể được nhận sau cửa sổ gốc danh nghĩa
mười giây; quan sát kém chất lượng có thể tạo xác nhận cho lần sau. Đây là
hồi quy nhân tạo, không thêm vào số ca độ chính xác thực nghiệm. Báo cáo
không sửa mã đề xuất.

Đếm lại riêng bằng SQLite, so với kết quả ngưỡng 0.60 của 5b cũ, kiểm tra mã
băm nguồn và từng hàng đều qua **72,778 khẳng định**, bao gồm 3,636 mã băm
ảnh. Đây là triển khai đếm lại riêng của cùng builder, không phải kết luận
của người đánh giá độc lập.

[numeric.json](numeric.json) giữ cả hai nhánh, số nhóm nguồn, số nhận bất kỳ/
cuối, lát cắt loại âm, trường đang chờ và mã băm bằng chứng. Giao thức, runner,
đầu ra từng ca, số khôi phục bàn và audit được giữ trong bằng chứng riêng.
Chưa đo thiết bị, thời gian ARM, tải voice, chuỗi lời nhắc thật hay hành vi
bật mặc định. Thay đổi này chỉ công bố số liệu tổng hợp, không đổi runtime,
cấu hình, model, ngưỡng hoặc unit.

## Phụ lục hình học setup đã công bố

**29 tháng 11 năm 2026 — vẫn CHƯA ĐẠT.** Phụ lục chỉ dùng các fixture công
khai và tổng hợp của 5b. Mã setup đã được công bố trong
[#9013](https://github.com/autonomous-ai/lampOS/pull/9013), chốt tại
`108137509045bd6c7fa06288d56d695aa8087b60`. Hàm
[`trial::measure`](https://github.com/autonomous-ai/lampOS/blob/108137509045bd6c7fa06288d56d695aa8087b60/lampOS/crates/eyes/src/required_face/trial.rs)
yêu cầu đúng một mặt, điểm YuNet ít nhất 0.85, khoảng cách hai mắt ít nhất
48 pixel gốc, hình học hợp lệ không cắt biên và yaw ước tính trong 40 độ.
Hướng trước gồm ±15 độ; hai hướng bên là (15, 40]. Góc từ năm mốc chưa được
hiệu chỉnh, không phải góc đầu vật lý đã đo.

Đây là **kiểm tra điều kiện một khung hình cho setup**, tách khỏi bộ lọc
hiện diện `LAMP_EYES_CONFIRMED_PERSON`. Hàm nhận toàn bộ danh sách mặt trước
khi bộ lọc hiện diện loại bớt. Qua hình học chưa xác nhận chuỗi lời nhắc đã
phát hết, track ổn định, thời điểm thu còn mới, quay đi/quay lại, xác minh
danh tính, người sống hay chống giả mạo. Không chấm kết quả toàn bộ chuỗi.

Giữ nguyên văn các module Rust trial, facing và picture. Kiểu `Face` và
`Yaw` là trích đoạn nguyên văn; kiểu sau chỉ thêm import serde. Replay đọc
từng JPEG fixture gốc tại chỗ bằng decoder Rust đã chốt, kiểm tra SHA-256
và kích thước gốc/filled, rồi dùng các phát hiện CPU cũ mà không lọc trước.
Mọi fixture là tệp 320×240 đã tạo; "gốc" ở đây là tệp fixture, không phải
ảnh nguồn lớn hơn hay khung camera setup thật. Không phóng lớn, cắt lại hay chạy lại suy
luận cho phụ lục; giới hạn so sánh CPU với runtime sản phẩm vẫn giữ nguyên.

| Nhóm test cố định | Detector hiện tại | #8975 không đổi | #8975 dịch nhân tạo | Hình học setup |
| --- | ---: | ---: | ---: | ---: |
| Đồ vật | 29.48% (283/960) | 0.00% (0/960) | 18.85% (181/960) | 0.00% (0/960) |
| Ảnh người công khai chính | 67.16% (45/67) | 0.00% (0/67) | 44.78% (30/67) | 0.00% (0/67) |
| Người dựng chính | 100.00% (36/36) | 0.00% (0/36) | 100.00% (36/36) | 0.00% (0/36) |
| Mọi điều kiện người, chẩn đoán | 34.98% (298/852) | 0.00% (0/852) | 18.66% (159/852) | 0.00% (0/852) |

Ba cột cũ giữ nguyên ý nghĩa và đầu ra. Hình học setup là điều kiện cần của
một trải nghiệm khác, không phải xác nhận hiện diện. Phân số giữ mọi ca đã
dự kiến và các biến thể nguồn có tương quan. 16 ca test chưa rõ nhãn vẫn
nằm ngoài mẫu số độ chính xác.

**Không nhận ca test nào không chứng minh khả năng phân biệt.** Đặc trưng
detector đã lưu không có mặt test nào đạt 48 pixel gốc giữa hai mắt. Giá trị
lớn nhất của mọi điều kiện người test là 39.06 pixel; trong ảnh người công
khai chính là 36.78. Với 67 ảnh chính, lý do loại đầu tiên là `NoFace` ở
22 ca, `MultipleFaces` ở 2, `LowScore` ở 15 và `Small` ở 28. Với 960 ca đồ
vật, tương ứng là 677 `NoFace`, 10 `MultipleFaces`, 135 `LowScore` và
138 `Small`. Cả hai mẫu số được bảo toàn.

Giữ nhánh hiệu chỉnh riêng: hình học cho qua **5/956 biến thể đồ vật (0.52%)**
và **1/67 ảnh người công khai chính (1.49%)**. Năm ca âm gồm hai biến thể
màn hình dựng và ba biến thể bản in dựng, đều thuộc bin yaw trái. Đây là
qua hình học, chưa phải hoàn tất thử thách, cũng không phải năm lần thử giả
mạo độc lập. Không chọn lại ngưỡng từ kết quả. Nhánh test thiếu ca dương ở
gần đủ điều kiện, nên chưa thể xác nhận thử thách setup hay khả năng giữ người.

Cả 3,636 ca cố định hoàn tất không lỗi xử lý. 19 kiểm tra Rust nguồn/liên kết
đầu vào và Clippy nghiêm ngặt của chương trình riêng đều qua. Đếm lại riêng
bằng SQL kiểm tra đầu ra current/candidate cũ, phiên bản nguồn, đủ hàng và
mã băm từng ảnh. Đây là đối chiếu của cùng builder, không phải xác nhận của
người đánh giá độc lập. Chưa đo độ trễ thiết bị hay suy luận.

[trial-geometry.json](trial-geometry.json) ghi hai nhánh, số lý do loại đầu,
bin yaw được nhận, lát cắt theo nhóm, chẩn đoán kích thước và mã băm code của
phụ lục. [numeric.json](numeric.json) giữ nguyên lần so sánh đầu, kể cả trường
mã triển khai lúc đó còn chờ. Bằng chứng hiện thiếu là chuỗi lời nhắc có thời
gian thật và một bộ test mặt gần riêng được công bố trước. Điều kiện một khung
không thay được các kết quả ấy.

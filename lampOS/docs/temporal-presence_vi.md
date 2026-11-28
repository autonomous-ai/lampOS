# Hiện diện theo thời gian: tính khả thi và thiết kế đánh giá (#8971)

29 tháng 11 năm 2026. [English](temporal-presence.md).

**Giữ hiện diện ở mức quan sát.** Đo các tín hiệu theo thời gian trước khi dùng
để xác nhận có người. Đây là thiết kế và phân tích ngoại tuyến, không đổi
runtime, truy cập đèn, thêm mô hình, chuyển động hay bật tính năng. Kết quả tĩnh
và mô hình chống giả trong [#8980](https://github.com/autonomous-ai/lampOS/pull/8980)
và [#8982](https://github.com/autonomous-ai/lampOS/pull/8982) chứng minh các ứng
viên và lưới ngưỡng đó không đạt; không chứng minh mọi cách dùng một ảnh đều
không thể đạt.

## Chứng cứ hiện có

Tests cung cấp bản xuất chỉ có số từ các chẩn đoán đã có, từ 27 tháng 11
14:57 đến 28 tháng 11 17:19, GMT+7: **7,315 tâm từ body, 15,616 cặp kiểm tra
eyes, 110 mốc vòng đời, 8,123 bản tổng kết eyes và hai khoảng trống ghi chép**.
SHA256 bản xuất:
`ebbeeec63891e5ec26e8924019dd67f5af27845e29a71b1c2926796d9bfe28fc`.
[Kiểm tra đứng yên trước đó](https://github.com/autonomous-ai/lampOS/issues/8964#issuecomment-7240923338)
không tìm thấy chuỗi mười phút nào đạt đúng quy tắc tọa độ/khoảng trống đã đặt.
Kết quả này không gán nhãn các quan sát là người hay vật.

Bản xuất **không có nhãn người/ảnh in/màn hình đã xác minh, chuỗi chớp mắt,
đồng hồ chụp, id khung, epoch camera, lịch sử camera chuyển động hay phép nối
body với đúng khung eyes**. Gaze của body có thể từ nguồn khác; hình học eyes
không có vị trí dọc. Các loại mốc vòng đời đã được gộp nên không dựng lại được
khoảng camera mở. Tổng kết không có mặt và điểm nhận diện không phải nhãn có
người. [Số liệu văn phòng trống sau đó](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7242214024)
không trùng thời gian với tập này, không bổ sung được các nhãn còn thiếu.

| Luồng | Số bản ghi | Trung vị khoảng giữa log | p95 khoảng |
|---|---:|---:|---:|
| Tâm từ body | 7,315 | 5.200 s | 21.988 s |
| Hình học eyes ghép cặp | 15,616 | 2.118 s | 8.741 s |

Đây là **khoảng phát chẩn đoán vào journal**, gồm lúc thưa/thiếu; không phải
tốc độ camera hay độ trễ tương tác thực. Body phát không thường hơn mỗi 250
bước, làm tròn tọa độ hai chữ số thập phân
([mã nguồn](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/body/src/bin/lamp-body.rs#L2645)).
Đổi x/y từ [-1,+1] sang phần khung bằng `(value+1)/2`; chiều cao đã là phần
khung. Với ví dụ 320×240, một bước làm tròn tương ứng 1.6 px ngang, 1.2 px dọc
và 2.4 px chiều cao. Chẩn đoán ngang/kích thước của eyes có ba chữ số thập
phân, nhưng vẫn thiếu hộp đầy đủ và landmarks
([mã nguồn](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/eyes/src/who.rs#L2018)).

### Khoảng biến thiên đã ghi, không phải vi chuyển động người đã đo

Đã chốt quy trình trước phân tích. Chia tập thành các ô thời gian tường rời
nhau 5/10/20 giây, neo ở đầu tập. Tính cả ô trống hoặc chỉ có một bản ghi trong
mẫu số độ phủ. Chỉ tính khoảng biến thiên ở ô có ít nhất hai bản ghi hợp lệ,
không gặp mốc vòng đời/đổi tiến trình/đồng hồ lùi/bước lùi hoặc khoảng trống
ghi chép. Kể cả các ô này, camera liên tục vẫn chưa rõ. Toàn bộ số đếm, phân
vị, giả định và SHA ở [chứng cứ số](verification/temporal-presence-20261129/numeric.json).

| Luồng / độ rộng ô | Ô có ≥2 bản ghi không gặp ngắt / tất cả ô | Trung vị từ bản đầu đến cuối thực có | p95 khoảng biến thiên, phần khung |
|---|---:|---:|---|
| Body / 5 s | **0 / 18,984** | chưa có | chưa có |
| Body / 10 s | 2,968 / 9,492 | 5.159 s | x .045; y .035; cao .050 |
| Body / 20 s | 1,977 / 4,746 | 15.300 s | x .066; y .076; cao .070 |
| Eyes / 5 s | 5,921 / 18,984 | 2.161 s | x .047; rộng .028; cao .048 |
| Eyes / 10 s | 3,743 / 9,492 | 7.277 s | x .069; rộng .039; cao .071 |
| Eyes / 20 s | 2,138 / 4,746 | 16.885 s | x .102; rộng .051; cao .092 |

Các khoảng này trộn chuyển động camera có thể có, detector thay đổi, mục tiêu
khác nhau và vật chuyển động thật. Chưa xác lập được nhiễu của ảnh in đứng yên
hay phân bố của người ngồi. Ví dụ trung vị khoảng x/y của body trong ô mười
giây là .005/.005, đúng một bước làm tròn; không có cơ sở gọi đó là chuyển
động người đã đo. Không chọn ngưỡng nào.

## 1. Đứng yên và vi chuyển động

Dùng lại hộp và năm landmarks gốc của detector, mesh khi có, id track ghép
một-một và nền lịch sử chưa hoạt động ở
[#8986](https://github.com/autonomous-ai/lampOS/pull/8986). Không coi ngưỡng di
chuyển cũ .05 phần khung là ngưỡng xác nhận người đã được kiểm chứng.

Đo riêng độ dịch tâm, đổi tỷ lệ, phần dư landmarks sau khi bỏ phép dịch/tỷ lệ
đã khớp, và độ phủ mẫu thực có. Quan sát phải gắn đúng lần chụp, không dùng log
làm tròn. Muốn dùng chuyển động chưa bù, phải biết camera đứng yên cả khoảng.
Phép biến đổi ảnh được khớp cũng có sai số; thiếu texture, bị che, đổi nhầm
track hay camera không rõ phải đặt lại hoặc chưa trả kết quả. Bộ nhớ khớp hiện
có giữ một giây và chọn mẫu gần nhất; không chứng minh camera đứng yên suốt
20 giây ([mã nguồn](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/eyes/src/speaking.rs#L159)).

Ảnh in đứng yên vẫn có landmarks **ước lượng** thay đổi do nhiễu cảm biến,
nén, ánh sáng và sai số mô hình. Ảnh in được cầm hoặc màn hình có thể chuyển
động thật. Người ngồi có thể rất yên. Phải so các trường hợp cùng kích thước
mặt và ánh sáng trước khi chọn ngưỡng; chỉ có chuyển động chưa đủ xác nhận người.

**Thời gian ra kết quả:** báo khoảng chẩn đoán tại 5, 10, 20 giây khi đủ độ
phủ chụp yêu cầu. Log body hiện có không đo được khoảng năm giây. Thí nghiệm
tương lai có thể ghi thời điểm vượt ngưỡng sớm hơn, nhưng chưa phải xác nhận
đã đạt chuẩn. **Khi thiếu chứng cứ:** giữ `unknown`, không đổi thành `person`
hay `nobody`.

## 2. Chớp mắt

Blendshape V2 có ô chớp mắt 9/10 và API trả điểm số
([mã nguồn](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/eyes/src/blendshapes.rs#L52)).
Lượt đọc biểu cảm/gaze hiện có không thường hơn **2 giây**, còn phụ thuộc quyền
và mặt đủ gần; eyes thường yêu cầu nhìn mỗi 250 ms. Chưa nhịp nào được kiểm
chứng để đo chớp mắt
([nhịp biểu cảm](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/eyes/src/seems.rs#L37),
[runtime](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/eyes/src/main.rs#L3460)).
Mô hình trả hệ số biểu cảm, không trả kết luận có người thật
([tài liệu mô hình](https://developers.google.com/edge/mediapipe/solutions/vision/face_landmarker)).

| Thống kê người ngồi thật được yêu cầu | Kết quả hiện tại |
|---|---|
| Có ít nhất một chớp mắt đã xác minh trong 5 s | **Chưa đo; không có mẫu số** |
| Trong 10 s | **Chưa đo; không có mẫu số** |
| Trong 20 s | **Chưa đo; không có mẫu số** |

Không điền 0, tỷ lệ của các đoạn chưa có nhãn hay tần suất chớp mắt trung bình
của dân số. Chuỗi mở→nhắm→mở hoàn tất cần số đo hợp lệ của cùng track, ngưỡng
nhắm/mở riêng và khoảng mất mẫu có giới hạn. Mắt đã nhắm ở mẫu đầu, thiếu mắt,
lóa kính, quay đầu hay chuỗi bị ngắt đều chưa rõ.

Đối chứng lấy mẫu giả định cho thấy vai trò của nhịp: một khoảng nhắm lý tưởng
200 ms, pha ngẫu nhiên đều, lấy mẫu điểm không nhiễu sẽ thấy ít nhất một mẫu
nhắm với xác suất **10% tại 0.5 Hz, 80% tại 4 Hz, 100% tại 10 Hz**. Công thức
`min(1, closed_duration / sampling_period)` khớp 12,000 pha đối chứng mỗi cấu
hình. Đây là giới hạn lạc quan của lấy mẫu, không phải tần suất chớp mắt người,
tỷ lệ nhận đúng chuỗi hoàn chỉnh hay cam kết đèn chạy mô hình được 10 Hz.
Phải đo khoảng mất mẫu và chi phí suy luận.

Video phát lại có thể chứa đúng chuỗi chớp mắt. Thí nghiệm đã công bố cũng vượt
qua kiểm tra dựa vào chớp mắt bằng ảnh in được thao tác
([nghiên cứu gốc](https://doi.org/10.1049/bme2.12015)). Chớp mắt có thể loại
một số hình hoàn toàn bất động; riêng nó không phân biệt người thật với video.

**Thời gian ra kết quả:** từ lần chụp ứng viên đầu đến mẫu mở mắt lại đã chụp;
báo riêng trễ xử lý. Báo thành công tích lũy, bỏ sót, thiếu độ phủ và các đoạn
bị cắt tại 5/10/20 giây. **Khi thiếu chứng cứ:** chưa có chuỗi hoàn tất hợp lệ
thì chưa rõ; không chớp trong 20 giây không chứng minh không có người. Không
chặn việc tiếp nhận giọng nói hoặc yêu cầu người dùng chớp mắt.

## 3. Thị sai trong một cái liếc vốn đã tự nhiên

Thị sai cần camera **tịnh tiến**. Chỉ quay quanh tâm quang học không tách được
độ sâu. Một mặt phẳng có thể được ánh xạ bằng homography; chuyển động tương đối
với nền cho biết khác độ sâu, không chứng minh mặt thật
([hình học OpenCV](https://docs.opencv.org/4.13.0/d9/dab/tutorial_homography.html)).
Ảnh in hay màn hình trước tường có thể có cùng thị sai trước/nền như người tại
đó. Phải xét cấu trúc dư **bên trong bề mặt mặt**; tọa độ z do mesh suy ra không
phải độ sâu stereo đã đo. Ảnh in cong, màn hình di chuyển và chuyển động trong
video vẫn là trường hợp âm tính.

Với tịnh tiến ngang đã chỉnh phối cảnh `b`, tiêu cự `f` tính bằng pixel,
khoảng mặt `Z`, độ nổi mặt `d`, khoảng nền `Zb`:

```
phần dư trước/nền            = f b |1/Z - 1/Zb|
phần dư độ nổi mặt           = f b |1/(Z-d) - 1/Z|
tịnh tiến cần cho q pixel    = q / (f |1/(Z-d) - 1/Z|)
```

Bảng dưới là **phân tích độ nhạy giả định**, không phải quang học đèn đã đo:
`f=160 px`, `b=5 mm`, `d=30 mm`, `Zb=2 m`. Khoảng cách là lưới thử tại bàn
được đề xuất. Chứng cứ số giữ các đầu vào này, thêm f=80/240 px và b=2/10/20 mm.
Phép chiếu pinhole trực tiếp độc lập khớp các phép tính.

| Khoảng mặt | Dịch trước/nền | Dịch do độ nổi mặt | Tịnh tiến cho 1 px độ nổi |
|---|---:|---:|---:|
| 0.50 m | 1.200 px | 0.102 px | 49.0 mm |
| 0.75 m | 0.667 px | 0.044 px | 112.5 mm |
| 1.00 m | 0.400 px | 0.025 px | 202.1 mm |
| 1.50 m | 0.133 px | 0.011 px | 459.4 mm |

Giả sử bán kính trục quay–camera 50 mm, liếc 5° chỉ tạo dây cung **4.362 mm**.
Dù toàn bộ là tịnh tiến ngang hữu ích, phần dư mặt chỉ **0.089 px ở 0.5 m /
0.022 px ở 1 m** theo mô hình này. Góc liếc thực cần thiết **chưa biết**.
[URDF](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/robots/lamp/urdf/lamp.urdf) trong repo dừng ở đầu, không có hệ tọa
độ quang học; gain gaze và hình học thân xấp xỉ không cung cấp nội chuẩn lens,
méo ảnh và ngoại chuẩn tâm quang học đã hiệu chỉnh. Mức nhiễu 1 px ở đây chỉ
là đầu vào độ nhạy, chưa phải ngưỡng đo thực.

**Thời gian ra kết quả:** sau khi một cái liếc tự nhiên được phép cho đủ đường
cơ sở đã đo, điểm tương ứng hợp lệ và khung trước/sau còn mới. Không có cái
liếc như vậy trong 5/10/20 giây thì báo chưa có dữ liệu. **Khi thiếu chứng cứ:**
chưa hiệu chỉnh, chỉ quay, tịnh tiến thiếu, nhòe, bề mặt không nối được hay
lịch sử chuyển động cũ đều không xác nhận người. Không tăng góc liếc hoặc quét
phòng để lấy kết quả. Báo cáo này không yêu cầu đèn chuyển động.

## Thử trên đèn có sự đồng ý, qua builder thứ nhất

Buổi thử tại bàn thứ Hai là chứng cứ vật lý bắt buộc, không được thay bằng
báo cáo ngoại tuyến này. Trước chấm, chốt chia nguồn tuning/test, toàn bộ
ngưỡng, hạn thời gian, độ phủ tối thiểu và quy tắc kết hợp. Không để cùng
người, phiên ghi hay clip nguồn của ảnh/video xuất hiện ở cả hai phần. Giữ
mọi đoạn thất bại/chưa có dữ liệu trong mẫu số đầu-cuối; báo riêng mẫu số có
điều kiện detector đã tìm thấy.

Trước triển khai, ngân sách cập nhật lịch sử theo thời gian là p95 ≤100 μs mỗi
khung tám ứng viên, đo riêng với suy luận. Tiếp nhận voice không được thêm lượt
chờ đồng bộ vision nào. Hạn quan sát đề xuất là 5/10/20 giây, không phải độ trễ
trả lời voice có thể chấp nhận. Đọc mesh nhanh hơn vẫn cần đo ngân sách ARM64
trước khi tích hợp.

- Người thật: đến bàn, nói bình thường, đọc yên, cố ngồi yên, quay đi, đeo kính,
  che một phần và nhiều người; không yêu cầu chớp/di chuyển khi tương tác thường.
- Âm tính: bàn trống, ảnh gắn cố định, ảnh cầm/di chuyển, ảnh cong, màn hình tĩnh
  và màn hình phát lại chớp mắt/quay đầu. Có ảnh/màn hình đặt trước nền ở cùng
  khoảng cách với người, không chỉ ảnh trên tường.
- Thay khoảng cách đã đo, kích thước mặt, ánh sáng và texture nền. Đo nội
  chuẩn/méo ảnh và hình học camera–khớp của chính cấu hình trước khi diễn giải
  thị sai. Ghi encoder thực, không chỉ vị trí đã yêu cầu.
- Người thử đồng ý gán nhãn hiện diện và thời điểm chớp độc lập với detector.
  Dữ liệu cần thời gian/sequence/epoch gắn đúng lần chụp, chất lượng và lý do
  mất mẫu, id tạm, hình học chuẩn hóa và kết quả chớp dạng số. Log làm tròn
  hiện có không khôi phục được. Chuỗi chưa làm tròn chỉ giữ cục bộ trong buổi
  thử được đồng ý; chỉ số tổng hợp rời đèn.
- Báo từng tín hiệu và cách kết hợp đã chốt: giữ được người thật, xác nhận nhầm
  vật, chưa rõ/hết hạn, p50/p95 từ ứng viên đầu đến kết quả, độ phủ tại 5/10/20
  giây. Đo thêm từ lúc người thật đến để không bỏ mất lần detector chưa thấy.
  Một pilot hữu hạn không có FP chưa chứng minh độ tin cậy toàn fleet.
- Đo xử lý lần đầu/lặp lại trên ARM64, CPU/bộ nhớ/nhiệt, khi có tải voice. Input
  và voice độc lập với suy luận tùy chọn; một worker có giới hạn, bỏ việc đã
  cũ. Thử đóng riêng tư, khởi động lại, hai mặt, đồng hồ nhảy, thiếu dữ liệu
  khớp. Giữ hành vi yên lặng/thụ động hiện có.

Không OR các tín hiệu thành kết luận có người: replay di chuyển có thể đạt
chuyển động và chớp; màn hình trước nền có thể đạt thị sai với nền. Mọi kết
hợp cần đánh giá held-out riêng. Các draft chất lượng/lịch sử vẫn chưa hoạt
động; không hạ tiêu chuẩn đạt trước đây.

## Hợp đồng OKR và báo cáo

Mục tiêu: **nhận ra người thật nhanh, không tưởng tượng có người và không làm
phiền họ**. KR riêng cho giữ người thật theo hạn, xác nhận nhầm mỗi đoạn âm có
nhãn/giờ phòng trống, độ phủ chưa rõ, trễ quyết định và trễ xử lý/voice tăng
thêm. Không gộp thành điểm chính xác khi thiếu nhãn hoặc mẫu số.

Cùng định nghĩa số đo cho từng đèn và toàn fleet: build, phiên bản mô hình/bộ
đánh giá, độ rộng cửa sổ, tử số, mẫu số và lý do chưa có dữ liệu. Cộng tử/mẫu
hợp lệ để tính fleet; tách bộ đánh giá, nhãn và quy trình khác nhau. Giữ độ phủ
lấy mẫu và quần thể cạnh mỗi tỷ lệ. Cấu hình rollup theo giờ lúc thử hoặc theo
ngày trong sản phẩm chỉ gồm đếm/histogram/enum: không khung, landmarks, dấu
mặt, tên, danh tính giọng, lời hoặc thời gian riêng từng sự kiện. Kiểm tra đêm
thụ động tổng hợp kết quả đã ghi; không tạo ra nhãn thực tế còn thiếu.

## Xác minh

Không bỏ hay gán lại nhãn quan sát nguồn. SHA quy trình:
`b0630db32da25ebfd98ac1ae4b46e2886664547b0446303c7c6b8155a0a32560`.
Cách tính độc lập (cùng builder, không phải reviewer độc lập) dùng nhóm/truy
vấn khoảng bằng SQLite, phân vị riêng và chiếu pinhole: **117,021 assertion
đạt** cho mọi số ô, khoảng biến thiên, độ dài, SHA và đối chứng lý thuyết.
Giữ riêng đầu vào, đầu ra từng ô và hai script. Chứng cứ công khai chỉ có số
tổng hợp và SHA. Chưa đo độ phủ chớp của người thật, độ chính xác hiện diện,
thị sai thực hay trễ thiết bị.

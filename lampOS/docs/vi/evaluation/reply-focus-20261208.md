# Trả lời đúng trọng tâm: so sánh phát triển ngày 8 tháng 12 năm 2026

Thay đổi tiếp nối #9711 nhắm đến các lỗi về cách trả lời trong bộ 30 yêu cầu phát
triển của #9695. Hướng dẫn mặc định cho Voice, camera và Fast yêu cầu bắt đầu câu
trả lời kiến thức bằng đáp án, dùng mức độ chi tiết đúng với câu hỏi, sửa tiền đề
sai ngắn gọn và dựa trên thông tin nêu rõ trong đoạn văn được cung cấp. Vẫn đáp
ứng yêu cầu giải thích dài hoặc kể chuyện. Chỉ thay đổi lời hướng dẫn; không cắt
văn bản sinh ra, đổi luồng truyền, giới hạn token hay quyền dùng công cụ.

| Nguyên nhân đã quan sát | Số trường hợp | Cách xử lý |
|---|---:|---|
| Lượt nói gần nhất mất phần sau 300 byte | 5 | #9755: sửa lịch sử riêng, cần ROW trên thiết bị. |
| Thêm chi tiết không được yêu cầu | 4 | Thử lời hướng dẫn này; chưa khẳng định cải thiện. |
| Bỏ sót dữ kiện có sẵn trong đoạn văn | 1 | Thử lời hướng dẫn này; chưa chứng minh nguyên nhân hay hiệu quả. |
| Cụm mở đầu bị đứt | 1 | Giữ bằng chứng luồng; không khẳng định đã sửa cơ chế truyền. |
| Chỉ có tranh chấp đáp án tham chiếu | 2 | Chưa giải quyết; giữ nguyên tham chiếu và điểm. |

Một số lỗi lịch sử và diễn giải còn có tranh chấp tham chiếu. Không sửa đáp án
mong đợi để làm điểm tăng. Bộ 200 yêu cầu kiểm định giữ nguyên, không chạy lại.

So sánh lời hướng dẫn đã được đọc của #9711 với ứng viên mới bằng cùng worker
18217 trên máy chủ, bộ chuyển typed-STT và 30 yêu cầu phát triển riêng. Hai nhánh
cùng worker, cấu hình, model, trạng thái tạm độc lập và giới hạn hai luồng. Các
lượt chạy nối tiếp, luân phiên nhánh chạy trước. Mỗi câu hỏi có đúng một lần thử
đầu ở mỗi nhánh, không thay thế. Không bao gồm sửa lịch sử #9755 và không đại diện
cho build thực tế trên đèn. Giữ dữ liệu thô riêng tư.

Đo riêng từ lúc gửi đầu vào đến văn bản trả lời đầu tiên và đến khi kết thúc
lượt. Mục tiêu: trung vị đến văn bản đầu không chậm hơn quá 10%; báo cáo cả phần
đuôi phân bố. Không thêm I/O chặn hay tác vụ bất đồng bộ. Lỗi speech HTTP 401
khiến chưa đo được âm thanh và độ trễ trên thiết bị.

Lần baseline đầu bị từ chối vì file hướng dẫn có quyền 0644, trước khi có lượt
model. Đã sửa thành 0600, không đổi nội dung. Giữ lần đó là lỗi, không chạy lại;
phần tiếp tục bỏ qua bản ghi đã có và thu 59 lần thử đầu còn lại. Bằng chứng được
giữ tại `/tmp/third-9695-development-v3` trên máy thu.

Điểm chính giữ mọi lỗi trong mẫu số 30 mỗi nhánh. Góc nhìn chỉ xét văn bản dùng
bộ kiểm tra đã được đọc: đầu vào và câu trả lời khớp, transcript cuối thuộc đúng
lượt, generation-complete rồi turn-complete ở trạng thái idle, và xác nhận đã
thu hồi tiến trình khi cleanup phải cưỡng chế. Không biến cleanup lỗi thành
thành công hoặc chấp nhận bằng chứng thiếu. Người chấm độc lập đọc văn bản ẩn
nhãn; cả hai cách tính giữ 30 yêu cầu và các đáp án còn tranh chấp.

## Ứng viên tiếp nối đầu tiên: chưa chứng minh cải thiện

Hai người chấm độc lập hoàn tất 60 câu trả lời và 30 cặp, chỉ đọc gói ẩn nhãn,
hướng dẫn và mẫu của mình. Mã gói chuẩn:
`0276e5f238704e13b30c7852a5ee2ed95777676661881af05af917119c3966bc`.

| Chỉ số | Lời hướng dẫn #9711 | Ứng viên tiếp nối đầu tiên |
|---|---:|---:|
| Tốt, tính mọi kết quả | 15/30 | 16/30 |
| Tốt, chỉ xét văn bản hoàn chỉnh | 16/30 | 16/30 |
| Tốt trên 29 cặp có văn bản ở cả hai nhánh | 16/29 | 15/29 |
| Đúng, chỉ xét văn bản | 21/30 | 21/30 |
| Độ dài phù hợp, chỉ xét văn bản | 21/30 | 21/30 |
| Cả hai người chấm thích hơn | 9/30 | 5/30 |
| Worker kết thúc bình thường | 26/30 | 29/30 |
| Văn bản hoàn chỉnh nhưng cleanup cưỡng chế | 3/30 | 1/30 |
| Trung vị đến văn bản đầu, lần kết thúc bình thường | 1.446,5 ms | 1.378 ms |
| P90 đến văn bản đầu, cùng nhóm | 2.569 ms | 1.618,2 ms |
| Trung vị số từ, cùng nhóm | 18,5 | 20 |

Mức tăng một trường hợp ở điểm chính bị ảnh hưởng bởi chênh lệch lỗi hạ tầng và
cleanup. Không còn tăng khi chỉ xét văn bản; trên các cặp đầy đủ thì giảm. Sáu
câu từ tốt thành không tốt, sáu câu cải thiện; một cải thiện là baseline không
có câu trả lời. Người chấm thấy sửa tiền đề không cần thiết, từ chối quá máy móc
và giải thích thừa. Không phát hành ứng viên này dựa vào bằng chứng hiện có.
Đạt mục tiêu độ trễ văn bản, chưa đo âm thanh. Sáu tranh chấp tham chiếu mỗi
nhánh vẫn chưa được tính đúng. Không ai báo biết nguồn, nhưng một câu trả lời
thiếu khiến so sánh chưa được che nguồn hoàn toàn.

## Bản sửa hẹp hơn: kết quả chưa đủ, giữ bản nháp

Bản sửa yêu cầu đúng thông tin và mức chi tiết được hỏi, chấp nhận diễn đạt tương
đương và suy luận trực tiếp từ đoạn văn, chỉ sửa sai cần thiết trong đáp án.
Thu lại cùng 30 yêu cầu phát triển, mỗi nhánh một lần, so với lời #9711 không đổi.
Giữ toàn bộ kết quả cũ. Đây là phát triển lặp, không phải kiểm định độc lập.

Cả 60 câu đều qua kiểm tra văn bản hoàn chỉnh. Điểm chính vẫn tính ba lỗi cleanup
cưỡng chế ở baseline và hai ở ứng viên là thất bại. Hai người chấm độc lập hoàn
tất 60 câu và 30 cặp. Bộ tính điểm từ chối 30 trường nhận biết nguồn còn null
trong cặp của Reviewer 1; người chấm gửi bản niêm phong mới chỉ đổi chúng thành
false. Giữ nguyên phiếu, lý do, câu trả lời và file cũ. Cả hai không biết nguồn.

Mã gói chuẩn:
`0daf8532c965e589e015841e6ef68fec09f78c340c806183523d026f839804e2`.
Mã hai bản chấm được chấp nhận:
`4ed510e90449cf8b779a07cbc5e71722117a7813bdc4c05a264c75e95a6d8a29`
và `926cc58cf27c1503b15aa8e62ccc8bb4bb3d8e61020363ab2d9bb82160fb5b6c`.

| Chỉ số | Lời hướng dẫn #9711 | Ứng viên hẹp hơn |
|---|---:|---:|
| Tốt, tính mọi kết quả | 13/30 | 18/30 |
| Tốt, văn bản hoàn chỉnh (30 cặp đầy đủ) | 15/30 | 18/30 |
| Đúng, chỉ xét văn bản | 22/30 | 21/30 |
| Độ dài phù hợp, chỉ xét văn bản | 21/30 | 24/30 |
| Đúng tính cách, chỉ xét văn bản | 27/30 | 27/30 |
| Cả hai người chấm thích hơn, cặp văn bản đầy đủ | 4/30 | 7/30 |
| Worker kết thúc bình thường | 27/30 | 28/30 |
| Văn bản hoàn chỉnh nhưng cleanup cưỡng chế | 3/30 | 2/30 |
| Trung vị đến văn bản đầu, lần kết thúc bình thường | 1.283 ms | 1.490,5 ms |
| P90 đến văn bản đầu, cùng nhóm | 1.887,4 ms | 1.699,8 ms |
| Trung vị đến văn bản đầu, văn bản hoàn chỉnh | 1.341,5 ms | 1.490,5 ms |
| P90 đến văn bản đầu, văn bản hoàn chỉnh | 2.186,1 ms | 1.694,6 ms |
| Trung vị hoàn tất lượt, văn bản hoàn chỉnh | 2.375 ms | 2.130 ms |
| Trung vị số từ, văn bản hoàn chỉnh | 14,5 | 12,5 |

Năm câu văn bản cải thiện, hai câu giảm. Hai câu giảm đưa ra khẳng định không
được đoạn văn hỗ trợ: uncertainty-043 bỏ qua trước/sau cuộc chinh phục;
uncertainty-050 gán bờ biển mà đoạn văn không gán cho sa mạc. Ngắn hơn không chứng
minh đúng hơn. Bảy tranh chấp tham chiếu mỗi nhánh vẫn chưa tính đúng; không đổi
đáp án. Người chấm là agent: bảy cặp cùng thích ứng viên không phải phiếu của
người và không đạt mục tiêu 50% sở thích con người.

Trung vị đến văn bản đầu tăng 16,2% trên lần kết thúc bình thường và 11,1% trên
mọi văn bản đã kiểm tra hoàn chỉnh. Cả hai vượt giới hạn 10%, dù P90 và thời gian
hoàn tất tốt hơn. Việc dọn cache build trên Mac dùng chung trùng các lượt thu cuối;
hai binary chạy không đổi được sao chép sang LampSSD và kiểm tra hash trước khi
dọn. Độ trễ này không xác lập nguyên nhân trên thiết bị. Giữ bản thu, biên nhận
chuyển binary và điểm ở `/tmp/third-9695-development-v4`. Không thay lần thử nào.

Bản sửa vẫn là nháp: chưa giải quyết giảm độ đúng và vượt mục tiêu độ trễ.
380 kiểm thử Rust cục bộ, Clippy nghiêm ngặt trên Mac/ARM64 và kiểm tra định dạng
đều đạt; chúng không chứng minh chất lượng câu trả lời. Chưa có kết quả kiểm định,
hai đèn, âm thanh hay sở thích con người. Fast A/B niêm phong của #9711 vẫn dùng
byte ứng viên ban đầu; thử nghiệm này không thay đổi lượt chạy đó.

## Bản sửa về căn cứ: đóng băng trước khi thu

Theo yêu cầu lúc 17:10 của người giữ đèn, bản tiếp theo giữ ngày, nơi và quan hệ
trong đoạn văn, nói rõ khi thiếu dữ kiện thay vì điền bằng một dữ kiện liên quan.
Lời hướng dẫn giảm từ 1.704 xuống 1.588 byte. Đây là quy tắc chung, không chứa tên
hay đáp án riêng của ca thử.

Quy trình v5 giữ baseline, binary worker, 30 yêu cầu, lần thử đầu, thứ tự xen kẽ
nhánh chạy tuần tự và người chấm ẩn nhãn. Mục tiêu: đúng ít nhất 22/30 ở cách tính
văn bản đã kiểm tra, hết cả hai lỗi khẳng định thiếu căn cứ của v4, trung vị đến
văn bản đầu tăng không quá 10%; báo cả nhóm kết thúc bình thường và nhóm văn bản
hoàn chỉnh, không chọn nhóm có lợi hơn. Giữ mọi thử nghiệm cũ. Build cục bộ dùng
LampSSD và xong trước khi thu; Mac dùng chung và mô hình từ xa vẫn là yếu tố không
kiểm soát. Bằng chứng được giữ ở `/tmp/third-9695-development-v5`.

## Kết quả bản sửa về căn cứ: đạt mục tiêu phát triển được giao

Hai người chấm độc lập niêm phong đủ 60 câu và 30 cặp; mọi trường nhận biết nguồn
đều là boolean và không ai biết nguồn. Mã gói chuẩn:
`7e2b25ee6236f2840ec90dadf469440cbd4d09e0ad6a3ea5a2d08ff40cfc3d68`.
Mã hai bản chấm:
`db268eaf41810c4341f14642820d048f17a45a1f994614e8fbe6dc538e33f9ff`
và `f9ebbe478441172163c06c0e448fa1ff39a40c8007711bf6f393d758a5ee86c7`.

| Chỉ số | Lời hướng dẫn #9711 | Ứng viên về căn cứ |
|---|---:|---:|
| Tốt, tính mọi kết quả | 16/30 | 19/30 |
| Đúng, tính mọi kết quả | 21/30 | 21/30 |
| Tốt, chỉ xét văn bản hoàn chỉnh | 18/30 | 20/30 |
| Đúng, chỉ xét văn bản hoàn chỉnh | 23/30 | 22/30 |
| Độ dài phù hợp, chỉ xét văn bản | 24/30 | 26/30 |
| Đúng tính cách, chỉ xét văn bản | 27/30 | 28/30 |
| Cả hai người chấm thích hơn, cặp văn bản đầy đủ | 4/30 | 10/30 |
| Worker kết thúc bình thường | 28/30 | 29/30 |
| Văn bản hoàn chỉnh nhưng cleanup cưỡng chế | 2/30 | 1/30 |
| Trung vị đến văn bản đầu, lần kết thúc bình thường | 1.384,5 ms | 1.291 ms |
| P90 đến văn bản đầu, cùng nhóm | 1.913,6 ms | 1.619,8 ms |
| Trung vị đến văn bản đầu, văn bản hoàn chỉnh | 1.401 ms | 1.277,5 ms |
| P90 đến văn bản đầu, văn bản hoàn chỉnh | 2.559,2 ms | 1.617,9 ms |
| Trung vị hoàn tất lượt, văn bản hoàn chỉnh | 2.587 ms | 2.708 ms |
| Trung vị số từ, văn bản hoàn chỉnh | 19 | 19,5 |

Ứng viên đạt mức đúng 22/30 được giao. Cả hai người chấm chấp nhận phân biệt
trước/sau cuộc chinh phục ở uncertainty-043 và không bịa quan hệ sa mạc/bờ biển
ở uncertainty-050. Lượt này không còn hai lỗi thiếu căn cứ của v4. Trung vị đến
văn bản đầu giảm 6,8% trên lần kết thúc bình thường và 8,8% trên mọi văn bản đã
kiểm tra; cả hai đạt giới hạn +10%. Trung vị hoàn tất lượt chậm hơn 4,7%; văn bản
đầu không phải âm thanh phát ra. Build cục bộ trên LampSSD xong trước khi thu.
Hai nhánh dùng cùng worker/driver đã kiểm tra hash; builder này không chuyển
binary hay dọn cache trong lượt thu này.

Không phải cải thiện độ đúng tổng thể: baseline mới đúng 23/30, ứng viên 22/30.
Năm câu văn bản thành tốt, ba câu giảm: số tập còn tranh chấp (facts-043), lời
nói tra cứu không được quan sát (facts-046), và từ chối tên quốc gia có sẵn trong
đoạn văn (context-050). Năm tranh chấp baseline và sáu tranh chấp ứng viên vẫn
chưa tính đúng; không đổi tham chiếu. Điểm chính vẫn tính cả ba lỗi cleanup là
thất bại.

Nguồn chính xác này qua 380 kiểm thử Rust cục bộ, Clippy nghiêm ngặt Mac/ARM64,
kiểm tra định dạng toàn bộ và diff. Đạt mốc phát triển được giao, chưa đạt cổng
phát hành hay mục tiêu hai đèn/sở thích con người. PR vẫn là nháp, chờ đọc mã,
CI ở head cuối và bằng chứng thiết bị riêng; ghi rõ các lỗi chất lượng còn lại.
Ứng viên cũ của #9711 và hai kit tối nay không đổi. Không thay kết quả này bằng
một lượt phát triển khác.

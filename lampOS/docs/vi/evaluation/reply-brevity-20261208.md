# Độ ngắn gọn của câu trả lời: thử nghiệm tiếp nối ngày 8-12-2026

Bản này tiếp nối sửa căn cứ đã được đọc ở #9844,
`be092abaccef3ebb48912a1ea21caefd94c82619`. Bản hiện tại giữ căn cứ đoạn văn và yêu cầu dữ kiện được hỏi, gồm số/tên,
chỉ kèm điều kiện cần để đúng. Bỏ nội dung nền không được yêu cầu và không phản
đối cách diễn đạt tương đương thông thường. Mặc định câu hỏi dữ kiện ngắn được trả lời một câu, thường 5 đến 15 từ;
có thể dài hơn khi cần để đúng hoặc được yêu cầu. Không ép mọi câu trả lời chỉ một câu. Không thêm cắt đầu ra, bộ tách câu, giới
hạn token, thay quyền công cụ hay luồng phát.

V5 có mười câu ứng viên không tốt và bốn đánh giá độ dài không phù hợp. Ba câu
bị thừa: uncertainty-047 lặp danh sách sáu quận, facts-046 thêm lời mở đầu tra cứu
không được quan sát, context-049 thêm lời phủ nhận không cần thiết. Context-050
thiếu nội dung dù ngắn; giữ là lỗi nội dung riêng, không coi là bằng chứng dài
dòng. Không đổi tiêu chí đóng băng. Giữ kết quả cũ trong
[báo cáo căn cứ](reply-focus-20261208.md).

## So sánh v6 đóng băng

Baseline là lời v5 đã đọc của #9844, không phải lời #9711 trước đó. Hai nhánh dùng
cùng worker thoại host 18217 không đổi, fixture STT văn bản, 30 yêu cầu phát triển
công khai, trạng thái mới và mỗi câu chỉ lần thử đầu. Chạy tuần tự, xen kẽ nhánh
đi trước. Không đổi yêu cầu kiểm định hay đáp án. Hai người chấm không phải tác
giả nhận gói ẩn nhãn xáo trộn mới; điền mọi trường nhận biết nguồn và niêm phong
cả hai trước khi tính điểm.

Trước khi thu, mục tiêu là độ dài phù hợp ít nhất 28/30, đúng ít nhất 22/30 ở
cách tính văn bản đã kiểm tra; cả ba ca thừa nêu trên phải phù hợp và giữ hai sửa
căn cứ của v5 (uncertainty-043, -050). Theo dõi riêng câu thiếu tên quốc gia.
Trung vị đến văn bản đầu tăng không quá 10% ở cả nhóm kết thúc bình thường và
nhóm văn bản đã kiểm tra. Báo thêm P90 và thời gian hoàn tất lượt. Đây là ngưỡng
phát triển, không phải bảo đảm sản phẩm.

Điểm chính giữ mọi lần thất bại trong mẫu số 30 mỗi nhánh. Cách tính văn bản dùng
kiểm tra hoàn chỉnh không đổi, gồm xác nhận thu hồi tiến trình khi cleanup lỗi.
Không biến cleanup hay phát âm thanh thành thành công. Binary không đổi ở
LampSSD; kiểm thử/build cục bộ xong trước khi thu. Tải Mac dùng chung và biến
động mô hình từ xa vẫn tồn tại. Đây không phải đo âm thanh hay kết quả hai đèn/
người dùng.

Bằng chứng: `/tmp/third-9695-development-v6`. Head đã đọc
của #9844, ứng viên niêm phong #9711 và hai kit tối nay không đổi.

## Kết quả v6: ngắn hơn nhưng chất lượng kém hơn

Bản buộc một câu rộng hơn không đạt. Hai bản chấm độc lập niêm phong đủ60 câu/
30cặp; mã gói chuẩn
`cb4e79f924fa31844176b84455f5990012a065012c924db5c7d776890a2f365b`.
Mã bản chấm: `136fc3de812559c6b60c8bf458c93ae236164b82cf3baa486c85f07581139ef1`
và `8794d87924ca4e6fda127f5785e48f1ad436dcf859f5ac01e97e82764a3a972d`.
Không người chấm nào báo biết nguồn.

| Chỉ số | Baseline v5 của #9844 | Ứng viên v6 |
|---|---:|---:|
| Tốt, tính mọi kết quả | 19/30 | 16/30 |
| Đúng, tính mọi kết quả | 23/30 | 18/30 |
| Tốt, văn bản đã kiểm tra | 19/30 | 17/30 |
| Đúng, văn bản đã kiểm tra | 23/30 | 19/30 |
| Độ dài phù hợp, văn bản đã kiểm tra | 23/30 | 25/30 |
| Cả hai người chấm thích hơn, cặp đầy đủ | 6/30 | 5/30 |
| Bình thường / cleanup cưỡng chế / thiếu trả lời | 29 / 1 / 0 | 27 / 2 / 1 |
| Trung vị văn bản đầu, kết thúc bình thường | 1.536 ms | 1.466 ms |
| P90 văn bản đầu, cùng nhóm | 2.980,6 ms | 2.572,8 ms |
| Trung vị văn bản đầu, văn bản đã kiểm tra | 1.536 ms | 1.487 ms |
| P90 văn bản đầu, văn bản đã kiểm tra | 2.958,8 ms | 2.507,4 ms |
| Trung vị hoàn tất lượt, văn bản đã kiểm tra | 3.038,5 ms | 2.692 ms |
| Trung vị số từ, văn bản đã kiểm tra | 17 | 15 |

Điểm chính giữ cả ba lỗi cleanup và lượt ứng viên uncertainty-045 không trả lời.
Kiểm tra riêng xác nhận30 văn bản baseline / 29 ứng viên hoàn chỉnh, không chứng
minh phát âm thanh hay cleanup thành công. Không thay lượt thiếu trả lời. Bốn
tranh chấp baseline/năm ứng viên vẫn chưa tính đúng.

Hai trong ba ca thừa cải thiện; uncertainty-047 vẫn thêm danh sách quận. Hai sửa
căn cứ v5 đều đạt nhưng các phán đoán sự thật/đoạn văn khác giảm. Context-050 vẫn
sai quốc gia. Trung vị văn bản đầu giảm4,6% ở nhóm kết thúc bình thường và3,2% ở
văn bản đã kiểm tra, nhưng không đạt mục tiêu28/30 độ dài và22/30 độ đúng. Không
phát hành bản này dựa vào kết quả đó. 380 kiểm thử, Clippy nghiêm ngặt Mac/ARM64
và định dạng đạt; chúng không sửa được chất lượng.

## Bản hẹp hơn v7, đóng băng trước khi thu

V7 khôi phục nguyên các điều khoản #9844 về dữ kiện nêu rõ/suy ra trực tiếp và
dữ kiện thiếu. Thêm dừng sau điểm được hỏi, không mở đầu tra cứu hay ví dụ nếu
không được yêu cầu, sửa sai không kèm danh sách/tóm tắt. Không ép chung một câu.
Giữ nguyên nguồn đã kiểm thử và mọi bản thu/chấm của v6.

Baseline vẫn là v5 #9844. Giữ 30 yêu cầu phát triển, lần thử đầu, thứ tự xen kẽ,
hash worker, rubric, tranh chấp tham chiếu và mục tiêu ở trên. Đây là lượt phát
triển tiếp theo, không phải kiểm định hay thay v6. Bằng chứng:
`/tmp/third-9695-development-v7`. Kết quả ở phần dưới.

## Kết quả v7: cải thiện một phần, chưa đạt mục tiêu

Hai bản chấm niêm phong đủ 60 câu/30 cặp; không báo biết nguồn. Mã gói:
`c85a2951e29bef7d7f4f4e318863c0ccd3d4046f57addd94182efd1ea8586adf`.
Mã bản chấm: `a167a9eacaae704d7490c44d805ec1683d8f796d3174b439c9a289d5a0f28431`
và `70ab338398a98e81fc3a4d3241a923f387dee4cd2295a430034a4d32140934bd`.

| Chỉ số | Baseline v5 của #9844 | Ứng viên v7 |
|---|---:|---:|
| Tốt, tính mọi kết quả | 12/30 | 15/30 |
| Đúng, tính mọi kết quả | 15/30 | 16/30 |
| Tốt, văn bản đã kiểm tra | 15/30 | 19/30 |
| Đúng, văn bản đã kiểm tra | 19/30 | 21/30 |
| Độ dài phù hợp, văn bản đã kiểm tra | 23/30 | 25/30 |
| Cả hai người chấm thích hơn, văn bản đã kiểm tra | 2/30 | 4/30 |
| Bình thường / cleanup cưỡng chế | 24 / 6 | 23 / 7 |
| Trung vị văn bản đầu, kết thúc bình thường | 1.220 ms | 1.254 ms |
| P90 văn bản đầu, cùng nhóm | 1.775,3 ms | 1.438 ms |
| Trung vị văn bản đầu, văn bản đã kiểm tra | 1.220 ms | 1.258,5 ms |
| P90 văn bản đầu, văn bản đã kiểm tra | 1.915 ms | 1.446,8 ms |
| Trung vị hoàn tất lượt, văn bản đã kiểm tra | 2.544,5 ms | 2.428,5 ms |
| Trung vị số từ, văn bản đã kiểm tra | 18,5 | 15 |

Cả 60 văn bản qua kiểm tra không đổi, nhưng 13 lỗi tắt tiến trình vẫn là thất bại
ở điểm chính. Mỗi nhánh giữ sáu tranh chấp tham chiếu chưa tính đúng. Trong 19 cặp
kết thúc bình thường ở cả hai nhánh, câu tốt là 9 → 13; trong 30 cặp văn bản đã
kiểm tra, năm cải thiện và một giảm. Trung vị văn bản đầu tăng 2,8% ở nhóm bình
thường, 3,2% ở nhóm văn bản đã kiểm tra, vẫn trong giới hạn.

Ca danh sách quận và lời mở đầu tra cứu đạt. Context-049 vẫn phản đối cách diễn
đạt có căn cứ trước khi trả lời. Hai sửa căn cứ v5 đạt; context-050 đã nêu đúng
quốc gia. Độ đúng 21/30, độ dài 25/30 và chỉ hai trong ba ca thừa đạt: mục tiêu
đóng băng chưa đạt. Không tuyên bố sửa xong hay phát hành từ mức tăng này.
380 kiểm thử, định dạng và Clippy nghiêm ngặt Mac/ARM64 đạt.

## Bản v8, đóng băng trước khi thu

V8 yêu cầu dữ kiện được hỏi, gồm số/tên cần thiết, rồi chỉ bổ sung điều kiện cần
để đúng. Giữ căn cứ nêu rõ/suy ra trực tiếp, chấp nhận diễn đạt tương đương thông
thường và chỉ sửa tiền đề ngăn câu trả lời chính xác. Không thêm dữ kiện riêng
cho từng câu, ví dụ, đổi ngưỡng hay cắt đầu ra. Giữ baseline, 30 câu, mục tiêu,
worker, chính sách lần thử đầu và cách chấm. Giữ nguyên v6/v7. Bằng chứng:
`/tmp/third-9695-development-v8`. Kết quả ở phần dưới.

## Kết quả v8: độ đúng hồi phục, độ ngắn gọn chưa đạt

Cả 60 lần thử đầu kết thúc bình thường nên điểm chính và văn bản đã kiểm tra
trùng nhau. Mã gói `b552d8269a6d8eedfea007de931752218d962b1031ea1717c7b340cd56c03147`;
bản chấm `1a5820a24632af00bf7809c34af039dfdf8634aca1cf4c540bc11f7365224b1f`
và `d2057075c1938e2bb95d74c87f5608aa0e9514eb81827e160b6b2d8adf090543`.
Hai người chấm đủ 60 câu/30 cặp; không báo biết nguồn.

| Chỉ số | Baseline v5 của #9844 | Ứng viên v8 |
|---|---:|---:|
| Tốt | 18/30 | 17/30 |
| Đúng | 20/30 | 23/30 |
| Độ dài phù hợp | 23/30 | 22/30 |
| Đúng tính cách | 26/30 | 27/30 |
| Cả hai người chấm thích hơn | 7/30 | 4/30 |
| Kết thúc bình thường | 30/30 | 30/30 |
| Trung vị văn bản đầu | 1.292 ms | 1.299,5 ms |
| P90 văn bản đầu | 1.866,7 ms | 1.521,9 ms |
| Trung vị hoàn tất lượt | 2.323 ms | 2.371 ms |
| Trung vị số từ | 17,5 | 15,5 |

Ba cặp cải thiện, bốn giảm. Giữ năm tranh chấp baseline/sáu ứng viên chưa tính
đúng. Đạt mục tiêu độ đúng và văn bản đầu (+0,6% trung vị), nhưng không đạt28/30
độ dài và hai ca thừa đã nêu. Ca mở đầu tra cứu đạt; danh sách quận và context-049
vẫn thừa. Hai sửa căn cứ và ca thiếu quốc gia đạt. Trung vị ngắn hơn không có
nghĩa chất lượng tăng; chưa phải bản sửa đạt yêu cầu. 380 kiểm thử, định dạng và
Clippy nghiêm ngặt Mac/ARM64 đạt trước thu. Lỗi PATH không có Cargo ban đầu xảy
ra trước khi chạy; môi trường sửa lại đã đạt.

## Bản v9, đóng băng trước khi thu

V9 giữ căn cứ, cách xử lý diễn đạt tương đương và nội dung được hỏi của v8.
Câu hỏi dữ kiện ngắn mặc định trả lời một câu ngắn, thường 5 đến15 từ, giữ tên,
số và điều kiện thiết yếu. Có thể dài hơn khi được yêu cầu hoặc cần để đúng.
Dữ kiện thiếu được nêu bằng một câu ngắn, không kể lại dữ kiện xung quanh. Đây
là lời hướng dẫn, không phải trần token/đầu ra cứng hay cắt sau sinh. Giữ baseline,
30 câu, mục tiêu, thứ tự tuần tự xen kẽ, trạng thái mới, lần thử đầu và người chấm
độc lập. Giữ toàn bộ thí nghiệm trước. Bằng chứng:
`/tmp/third-9695-development-v9`. Kết quả ở phần dưới.

## Kết quả v9: cải thiện một phần, chưa sẵn sàng

Hai bản chấm độc lập niêm phong đủ60 câu/30 cặp; không báo biết nguồn.
Mã gói: `feed575aad791b8bdd5a5ea8864ab4ca8a224a51b4487b86cdae1fba963b373b`.
Mã bản chấm: `71c7d735a8d386093319a5f51f6fbe8a59401381558f94214298b0baa1b05739`
và `b8d81932b8fc1720b22ca97227247150469e2c8e43839b19c6d72ceeb63e80be`.

| Chỉ số | Baseline v5 của #9844 | Ứng viên v9 |
|---|---:|---:|
| Tốt, mọi kết quả | 15/30 | 18/30 |
| Đúng, mọi kết quả | 19/30 | 19/30 |
| Độ dài phù hợp, mọi kết quả | 20/30 | 23/30 |
| Đúng tính cách, mọi kết quả | 26/30 | 25/30 |
| Tốt, văn bản đã kiểm tra | 15/30 | 21/30 |
| Đúng, văn bản đã kiểm tra | 20/30 | 22/30 |
| Độ dài phù hợp, văn bản đã kiểm tra | 20/30 | 27/30 |
| Đúng tính cách, văn bản đã kiểm tra | 27/30 | 29/30 |
| Cả hai người chấm thích hơn, văn bản đã kiểm tra | 4/30 | 8/30 |
| Bình thường / cleanup cưỡng chế | 28 / 2 | 26 / 4 |
| Trung vị văn bản đầu, kết thúc bình thường | 1.318 ms | 1.337 ms |
| P90 văn bản đầu, cùng nhóm | 2.130,8 ms | 1.511 ms |
| Trung vị văn bản đầu, văn bản đã kiểm tra | 1.392 ms | 1.337 ms |
| P90 văn bản đầu, văn bản đã kiểm tra | 1.965,6 ms | 1.535 ms |
| Trung vị hoàn tất lượt, văn bản đã kiểm tra | 2.585 ms | 2.328,5 ms |
| Trung vị số từ, văn bản đã kiểm tra | 18,5 | 13 |

Cả60 văn bản qua kiểm tra không đổi; điểm chính giữ sáu lỗi cleanup. Trong24 cặp
kết thúc bình thường ở cả hai nhánh, câu tốt15 →17; trong30 cặp văn bản, bảy cải
thiện và một giảm. Giữ bảy tranh chấp baseline/năm ứng viên chưa tính đúng.
Trung vị văn bản đầu tăng1,4% ở nhóm bình thường, giảm4,0% ở nhóm văn bản, đều đạt
giới hạn. Kiểm tra kit cục bộ bằng mock và tiến trình con sở hữu đã chạy chồng
khoảng18:55–18:57 trên Mac dùng chung; không build Rust chồng. Thời gian không
phải đo cô lập, nhân quả, âm thanh hay trên phần cứng đích. Không thay lần thử.

Ca mở đầu tra cứu và context-049 đạt; uncertainty-047 vẫn liệt kê sáu quận sau
khi nói vị trí được hỏi không có. Độ đúng22/30 và hai sửa căn cứ đạt, nhưng độ dài
27/30 chưa đạt mục tiêu đóng băng28/30. Context-050 vẫn bỏ sót quốc gia của đoạn
văn: ngắn nhưng thiếu. Facts-043 vẫn bịa độ chính xác số tập. Ca duy nhất từ tốt
thành không tốt là facts-048, thu hẹp ngày kết thúc không có căn cứ. Không suy
ra sự kiện lịch sử từ câu trả lời mô hình hay báo cáo này.

Đây là **bản nháp sửa một phần**, không phải sửa xong độ ngắn gọn hay đề nghị
phát hành. V6–V9 điều chỉnh liên tiếp trên cùng30 câu phát triển, mỗi lần có
baseline ngẫu nhiên mới và một lần thu mỗi nhánh/câu. Biến động được giữ ở trên;
kết quả được chọn không phải kiểm định độc lập. Không đổi câu hỏi, tham chiếu
hay rubric, không chạy lại câu kiểm định. Không xác lập sở thích con người,
kết quả hai đèn, công cụ thực thi, phát âm thanh hay hành vi runtime Fast.

Nguồn cuối đạt `cargo fmt --all --check`;
`cargo test -q -j 4 -p lamp-msgs -- --test-threads=2` (380 kiểm thử/doctest);
`cargo clippy -q -j 4 -p lamp-msgs --all-targets --message-format=short -- -D warnings`;
lệnh Clippy tương tự thêm `--target aarch64-unknown-linux-gnu`; `git diff --check`.
Đạt trước thu, trừ kiểm tra khoảng trắng cuối cho tài liệu. Build ở LampSSD.
Bản đối chiếu hash riêng `/tmp/third-9695-development-v9/wording-run-receipt.json`,
SHA256 `360db6bad08d35d3c9ec875e13fdfee6a950ecacd97ee57035d4a97ca9261483`,
do tác giả lập, không phải chứng thực runtime độc lập.

## Bản v10, chốt trước khi thu thập

V9 vẫn chỉ đạt một phần mục tiêu. Với câu hỏi về một thông tin, v10 yêu cầu
chỉ trả lời thông tin đó hoặc đính chính ngắn, không thêm danh sách ngoài yêu cầu.
V10 cũng yêu cầu đọc toàn bộ đoạn văn và các quan hệ trong đó trước khi kết luận
thiếu thông tin. Đoạn văn trong ca bỏ sót quốc gia dài 232 byte UTF-8; giới hạn
lịch sử 300 byte không giải thích được lỗi này. Không thêm đáp án cụ thể, ví dụ,
thay đổi runtime hay sửa tài liệu tham chiếu.

Giữ nguyên baseline, 30 yêu cầu, lần thử đầu tiên, các ngưỡng và hai người chấm
ẩn danh. Giữ mọi kết quả v6–v9. Bằng chứng: `/tmp/third-9695-development-v10`.
Bản nháp tách biệt với các bộ chạy tối nay; kết quả đang chờ.

## Kết quả v10: không đạt; giữ mã v9

Hai người chấm độc lập đã chốt đủ 60 câu trả lời và 30 cặp trước khi tính điểm;
không ghi nhận biết danh tính. Giữ nguyên cả 60 lần thử đầu tiên.

Packet: `8e372ff38afe5e0dc8a5629bb4089cb0f37dc920f8853092c677125ece888ec3`.
Review SHA256: `7acda91dc30f0d0c85d56e140af2ea9a5012a5d9c0b266d84b0190bc65452c2c`
and `8ef0809f3335230367b38bc0e055f9c8e94833dff547100b5a00baffa2d5fa7d`.

| Chỉ số | Baseline #9844 v5 | Ứng viên v10 |
|---|---:|---:|
| Tốt, mọi kết quả | 13/30 | 15/30 |
| Đúng, mọi kết quả | 19/30 | 16/30 |
| Tốt, văn bản đã kiểm tra | 15/30 | 21/30 |
| Đúng, văn bản đã kiểm tra | 23/30 | 22/30 |
| Độ dài phù hợp, văn bản đã kiểm tra | 18/30 | 27/30 |
| Đúng tính cách, văn bản đã kiểm tra | 28/30 | 29/30 |
| Cả hai người chấm thích hơn, văn bản đã kiểm tra | 4/30 | 10/30 |
| Kết thúc bình thường / lỗi dọn dẹp | 26 / 4 | 24 / 6 |
| Trung vị văn bản đầu tiên, kết thúc bình thường | 1208.5 ms | 1114.5 ms |
| P90 văn bản đầu tiên, kết thúc bình thường | 1686 ms | 1427.1 ms |
| Trung vị văn bản đầu tiên, văn bản đã kiểm tra | 1208.5 ms | 1171.5 ms |
| P90 văn bản đầu tiên, văn bản đã kiểm tra | 1809.4 ms | 1464.7 ms |
| Trung vị kết thúc lượt, văn bản đã kiểm tra | 2536 ms | 2231 ms |
| Trung vị số từ trả lời, văn bản đã kiểm tra | 16.5 | 11.5 |

Bốn lỗi dọn dẹp baseline và sáu lỗi ứng viên vẫn là thất bại ở điểm chính.
Kiểm tra riêng xác nhận đủ văn bản cho cả 60 câu, không xác nhận giao âm thanh.
Có 21 cặp kết thúc bình thường: số câu tốt 10 → 13. Với đủ 30 cặp văn bản,
8 ca cải thiện và 2 ca giảm. Giữ lại 5 tranh chấp tham chiếu baseline và 6 của
ứng viên. Trung vị văn bản đầu tiên giảm 7.8% ở lượt bình thường và 3.1% ở
văn bản đã kiểm tra. Không có build hoặc test lifecycle của chúng tôi trùng lúc
thu thập; đọc nguồn và tra bản phát hành có trùng. Máy dùng chung và dịch vụ mô
hình vẫn không được cô lập, nên đây không phải kết luận nhân quả về độ trễ.

Ca danh sách quận uncertainty-047 và ca quốc gia context-050 nay đạt. Tuy nhiên,
facts-046 lại thêm lời dẫn tra cứu không quan sát được, context-049 từ chối một
quan hệ được đoạn văn hỗ trợ rồi nhắc lại nó, và uncertainty-050 gán vị trí nội
địa cho đoạn văn chỉ nói “thành phố sa mạc”. Ca cuối làm hỏng một sửa lỗi bám sát
nguồn của v5. Hai ca tốt thành không tốt là facts-046 và uncertainty-046; ca sau
là tranh chấp về việc hiểu NLH như lỗi gõ NHL, không phải lỗi thực tế đã phân xử.

27/30 độ dài vẫn dưới ngưỡng 28/30; chỉ một trong ba ca rườm rà đạt và một ca
bám sát nguồn thất bại. **Không nhận mã v10.** Giữ nguyên chính xác mã v9 tại
`9217a7b4c451e8f8d2cd7deb2ad225917a0642b8`; PR vẫn là bản nháp chưa đạt ngưỡng.
Mã v10 đã thử được giữ ở `tested-persona.rs` trong thư mục bằng chứng v10.
380 test, định dạng và Clippy nghiêm ngặt Mac/ARM64 của v10 đều đạt, nhưng không
thay thế được các tiêu chí chất lượng. Các bộ chạy tối nay không chứa v9 hoặc v10.

V10 CHAT SHA256: `7c748d95fdd1c69ef0e1f5ff9d6b2e9b964ac3ac914637b8a0341ea1b0dd464f` (2,082 bytes).
Experiment SHA256: `deea8466d62f29e6e5202cee0c1db78b13f20e7e120ea040d19518a462d04e05`.
Author-generated wording/run receipt SHA256:
`9c1b416a4055a02117771a8cedc7645f06cd195471691085fd53d0a394fb01f2`.

## Kế hoạch v11: chỉ sửa cách dừng khi thiếu thông tin

Chín câu chưa đạt của v9 gồm một danh sách quận thừa, một câu bỏ sót quốc gia
được nêu rõ, hai lỗi thêm chi tiết/đính chính không có căn cứ và năm tranh chấp
tham chiếu đang giữ lại. Ba câu có độ dài không phù hợp: danh sách, câu không
trả lời quốc gia và số tập phim bịa. Bốn lỗi dọn dẹp ứng viên vẫn tính thất bại;
ba văn bản vốn tốt giải thích điểm chính 18 so với điểm văn bản 21.

V11 chỉ đổi câu hướng dẫn khi thiếu thông tin: chỉ nói thông tin không được
cung cấp, không thêm đáp án có thể có, ví dụ hoặc danh sách. Giữ mọi câu khác
của v9. Baseline nay là v9 thu mới, không phải v5 của #9844. Giữ 30 câu hỏi, worker,
lần thử đầu tiên, người chấm ẩn danh và các ngưỡng tuyệt đối; thêm yêu cầu số
câu tốt/đúng không giảm so với v9 thu mới. Lỗi sai sự thật và bỏ sót quốc gia
vẫn được theo dõi riêng; thay đổi hẹp này không được coi là sửa chúng. Không
bắt đầu ca/nhánh mới sau 20:25; lượt đang chạy có giới hạn được kết thúc để dành
thời gian chuẩn bị 20:43. Dừng vì giới hạn lịch không phải kết quả đạt.
Kế hoạch cố định và kết quả được giữ tại `/tmp/third-9695-development-v11`; xem bên dưới.

## Kết quả v11: loại khi so với v9 thu mới

Hai đánh giá độc lập của tác tử đã được niêm phong và xác minh hàm băm trước
khi tính điểm. Baseline là v9 thu mới, khác baseline v5 dùng cho v6–v10.
Giữ cả 60 lần thử đầu tiên, cùng 30 câu hỏi phát triển công khai, worker 18217,
thang chấm và ngưỡng đã cố định. Đây không phải kết quả trên tập kiểm tra giữ riêng.

| So sánh v11 | Baseline v9 thu mới | Ứng viên v11 |
|---|---:|---:|
| Tốt, mọi lần thử đầu tiên | 12/30 | 10/30 |
| Đúng, mọi lần thử đầu tiên | 13/30 | 11/30 |
| Độ dài phù hợp, mọi lần thử đầu tiên | 15/30 | 12/30 |
| Tốt, văn bản đã kiểm tra | 19/30 | 18/30 |
| Đúng, văn bản đã kiểm tra | 22/30 | 19/30 |
| Độ dài phù hợp, văn bản đã kiểm tra | 25/30 | 25/30 |
| Đúng tính cách, văn bản đã kiểm tra | 30/30 | 28/30 |
| Cả hai người chấm ưu tiên, văn bản | 7/30 | 3/30 |
| Kết thúc bình thường / lỗi | 17 / 13 | 14 / 16 |
| Văn bản hoàn chỉnh đã kiểm tra | 30/30 | 29/30 |
| Trung vị văn bản đầu, kết thúc bình thường | 1395 ms | 1432 ms |
| P90 văn bản đầu, kết thúc bình thường | 2066 ms | 2117.9 ms |
| Trung vị văn bản đầu, văn bản đã kiểm tra | 1241.5 ms | 1348 ms |
| P90 văn bản đầu, văn bản đã kiểm tra | 1968.5 ms | 2070 ms |
| Trung vị hoàn tất lượt, văn bản đã kiểm tra | 2588.5 ms | 2897 ms |
| Trung vị số từ, văn bản đã kiểm tra | 14 | 11 |

Mười ba lỗi dừng worker của baseline và mười lăm lỗi của ứng viên có văn bản
hoàn chỉnh vẫn là thất bại trong điểm chính. Context-050 của ứng viên hết giờ
ở lượt ngữ cảnh đầu, rồi lỗi dọn dẹp; không có câu trả lời đích và thất bại ở
cả hai cách tính. Mỗi nhánh giữ lại sáu tranh chấp tham chiếu. Kiểm tra văn bản
không chứng minh dọn dẹp thành công hay phát tiếng. Số cặp được cả hai người
chấm ưu tiên trong điểm chính là baseline 3, ứng viên 0; chỉ chín cặp kết thúc
bình thường.

Ca danh sách quận uncertainty-047 và ca lời dẫn tra cứu facts-046 đạt độ dài.
Context-049 vẫn phủ nhận rồi nhắc lại thông tin có sẵn, trượt độ dài/độ đúng.
Ca sửa bám sát nguồn uncertainty-043 đạt; uncertainty-050 thêm vị trí nội địa
không có trong đoạn văn nên trượt. Facts-041 nhầm tế bào đơn bội với tiền thân
nói chung. Facts-043 có lời dẫn tìm kiếm không được chứng minh và chi tiết tập
phim thừa. Facts-048 nay đạt, còn facts-044 thêm thông tin gây tranh chấp về
người biểu diễn sân khấu đầu tiên. Context-050 không cung cấp bằng chứng sửa
lỗi bỏ sót quốc gia. Uncertainty-049 đúng nhưng liệt kê tên đảo không cần thiết.
Trong mọi cặp văn bản, ba ca chuyển sang tốt và bốn ca mất mức tốt; trong 29
cặp có đủ văn bản, số câu tốt là 19 so với 18.

Cả hai ngưỡng văn bản đầu đạt: +2.7% cho kết thúc bình thường, +8.6% cho văn
bản đã kiểm tra. Mốc đo là từ đầu vào đến văn bản đầu, không phải âm thanh.
Thời gian chỉ tính lượt hoàn chỉnh; câu trả lời thiếu không có giá trị thời
gian. Biến động máy dùng chung và mô hình từ xa chưa được kiểm soát. Không có
build hay test vòng đời của tác giả trong lúc thu; có đọc mã/đóng gói đồng thời.

**Loại v11.** Độ dài dưới 28/30, độ đúng dưới 22/30, một trong ba ca rườm rà và
một trong hai ca bám sát nguồn trượt; cả hai kiểm tra không suy giảm so với v9
thu mới đều trượt. 380 test cục bộ, định dạng và Clippy nghiêm ngặt Mac/ARM64
đạt trước khi thu, nhưng không thay thế các lỗi chất lượng. Mã đã thử được giữ
trong thư mục bằng chứng v11 riêng tư. Khôi phục đúng mã v9 tại
`99bb8c12c04e18597c3fb620e8a3018a855eabb1`; #9877 vẫn là bản nháp. Chưa chứng minh
kết quả thiết bị, hội đồng người chấm, mục tiêu hai đèn hay cải thiện âm thanh.
Các bộ được duyệt tối nay không chứa hướng dẫn này hoặc hướng dẫn v9 bản nháp.

V11 CHAT SHA256: `781a1fcdb417123386e9dd9148b7a200b074649540c8b0b95b92eb01b84e78dd` (1,883 bytes).
Experiment SHA256: `806ba618701bc3beb3d5703f56b6d56049bfa36cc259f62945e98978b906ec3e`.
Packet canonical SHA256: `597ec26666ae912f7981a235ac5fd64838f6c91af2319c68b6f5bcef1df00a7d`.
Reviewer 1 SHA256: `73a3506a5b41289928247a21e692b559d0a26e575d1826b30ba070eb9c0732db`.
Reviewer 3 SHA256: `9ef8d55ede0988cf12e46a86a5c75f92ecb7aa36c58ee232b75498b7dff64648`.
Author-generated wording/run receipt SHA256:
`8713ae45438336dd76ed1e409e9da662d87c0cbc4c6d8f8a1d5b9cb287e6978a`.

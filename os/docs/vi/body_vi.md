# Tư thế nghỉ của tay đèn

Khi gập tay, khớp vai hoặc khuỷu có thể chạm điểm tựa trước khi đạt
vị trí đã đo. Nếu tải trên 100, sai lệch lớn hơn 6 đơn vị và khớp
dịch chuyển không quá 6 đơn vị trong 1,5 giây, bộ điều khiển lấy vị trí
hiện tại làm mục tiêu và giữ trong 2 giây.

Nếu khớp đang hướng đến vị trí gập đã đo và dừng cao hơn vị trí đó
từ 7 đến 50 đơn vị, bộ điều khiển giữ mục tiêu mới trong lần nghỉ này.
Điều kiện là các số đo ổn định, khớp không bị nhấc khỏi vị trí nghỉ và
đây không phải lần kẹt lặp lại ở cùng vị trí. Quy tắc này áp dụng cả
khi khớp kẹt ngay trước lúc tay gập xong (#8659).

Điểm tựa được giữ có thể chỉ là một bàn tay hoặc vật đã được lấy đi, nên
sau 3 phút, rồi cứ 5 phút một lần, bộ điều khiển thử gập lại: mục tiêu hạ
10 đơn vị mỗi giây và không bao giờ thấp hơn khớp quá 12 đơn vị. Nếu khớp
đi theo, tay hạ xuống vị trí gập; nếu khớp đứng yên nửa giây, điểm tựa
được giữ nguyên.

Khi đứng: nếu việc nới mục tiêu đứng không làm giảm tải và khớp vẫn thiếu
hơn 20 (tối đa 80) đơn vị với tải trên 150 thêm 60 giây, bộ bảo vệ tải coi
đó là quá tải: đèn ngồi xuống và thả lỏng tay sau khi gập.

Khi có người nhấc tay đèn, khớp vẫn trở về mục tiêu nghỉ trước đó sau
2 giây và tiếp tục nhường nếu còn lực cản. Tư thế đã lưu không thay đổi.

[Xem thêm tài liệu thân đèn bằng tiếng Anh](../body.md).

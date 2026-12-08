#!/bin/bash
# Test nhanh các driver / service trong code/ trên board thật.
# Chạy: sudo bash run_board_tests.sh      → log ở /tmp/hat_driver_test.log
# Tạm dừng hat-test (tranh GPIO/SPI/PWM), chạy xong tự bật lại.
[ "$(id -u)" = 0 ] || { echo "Hãy chạy bằng sudo"; exit 1; }
cd "$(dirname "$0")/drivers" || exit 1
LOG=/tmp/hat_driver_test.log
exec > >(tee "$LOG") 2>&1
WAS=$(systemctl is-active hat-test); WASFAN=$(systemctl is-active lamp-fan)
systemctl stop hat-test lamp-fan 2>/dev/null
trap '[ "$WASFAN" = active ] && systemctl start lamp-fan; [ "$WAS" = active ] && systemctl start hat-test; echo; echo "== XONG — log: $LOG"' EXIT

# Chạy riêng 1 bước: sudo bash run_board_tests.sh 5
ONLY="$1"
step() { echo; echo "================ $* ================"; }
want() { [ -z "$ONLY" ] || [ "$ONLY" = "$1" ]; }

if want 1; then
step "1. SEN63C (10 s)"
timeout -s INT 10 python3 -u hat_sen63c.py; echo "rc=$?"

fi
if want 2; then
step "2. LED: cầu vồng 10 s → đỏ 2 s → tắt (NHÌN ĐÈN)"
python3 hat_led.py; python3 hat_led.py solid ff0000; sleep 2; python3 hat_led.py off; echo "rc=$?"

fi
if want 3; then
step "3. Quạt 100% / 60% / 0% (mỗi mức 5 s, in RPM)"
for s in 100 60 0; do echo "-- $s %"; python3 -u hat_fan.py $s; done

fi
if want 4; then
step "4. Service quạt lamp_fan.py --once, rồi chạy 6 s và dừng"
python3 -u ../services/lamp_fan.py --once
timeout -s TERM 6 python3 -u ../services/lamp_fan.py; echo "rc=$? (khi dừng quạt phải về 60%)"
python3 -c "from hat_fan import Fan,Tacho;import time;t=Tacho();time.sleep(2.5);print('RPM sau khi service dừng:',t.rpm)"

fi
if want 5; then
step "5. Đầu vào 40 s — GẠT CÔNG TẮC 2 lần, NHẤN Nút 2, Nút 3, CHẠM Touch 1, Touch 2"
timeout -s INT 40 python3 -u hat_inputs.py; echo "rc=$?"

fi
if want 6; then
step "6. Ampli auto (dry-run 6 s, phát tone 1 s ở giây thứ 1)"
( sleep 1; speaker-test -D plughw:CARD=Lite -c 2 -t sine -f 440 -l 1 -p 1 >/dev/null 2>&1 & sleep 1.2; kill %1 2>/dev/null ) &
LAMP_AMP_CARDS=Lite timeout -s INT 6 python3 -u ../services/lamp_amp_auto.py --dry-run --hold 2; echo "rc=$?"
wait
fi

#!/bin/bash
# Cài thư viện + bật overlay cho web app test HAT v2 (OrangePi 4 Pro / A733).
# Chạy: sudo bash setup_hat_test.sh   → sau đó: sudo reboot
set -e
[ "$(id -u)" = 0 ] || { echo "Hãy chạy bằng sudo"; exit 1; }

apt-get update
apt-get install -y gpiod python3-libgpiod python3-spidev python3-serial \
  i2c-tools alsa-utils v4l-utils usbutils

ENV=/boot/orangepiEnv.txt
WANT="spi3-cs0-cs1-spidev i2c0 uart7 pwm5"
# Các overlay chiếm chân HAT đang dùng làm GPIO → phải tắt
BAD="i2c1 uart8 uart2 spwm2 pwm0 pwm2 pwm3 pwm4 pwm6 pwm7 i2c2 i2c3"

cur=$(grep -E '^overlays=' "$ENV" | cut -d= -f2- || true)
new=""
for o in $cur; do
  case " $BAD " in
    *" $o "*) echo "Bỏ overlay xung đột: $o" ;;
    *) new="$new $o" ;;
  esac
done
for o in $WANT; do
  case " $new " in *" $o "*) ;; *) new="$new $o" ;; esac
done
new=$(echo $new)

cp "$ENV" "$ENV.bak.$(date +%s)"
if grep -q '^overlays=' "$ENV"; then
  sed -i "s/^overlays=.*/overlays=$new/" "$ENV"
else
  echo "overlays=$new" >> "$ENV"
fi
echo "Đã ghi: overlays=$new"
echo "Reboot để overlay có hiệu lực:  sudo reboot"

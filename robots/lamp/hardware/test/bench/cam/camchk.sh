#!/bin/bash
# camchk.sh — on the lamp: camera on USB, its video node, one real frame in /tmp/cam.jpg (read-only otherwise)
echo "== $(hostname) $(date +%T) build $(grep -m1 ^BUILD= /var/lib/lamp-test/factory.env 2>/dev/null | cut -d= -f2)"
echo "usb: $(lsusb | grep -c 01da:5875)x 01da:5875 $(lsusb | grep 01da:5875 | cut -d' ' -f7- | head -1)"
echo "all usb:"; lsusb | grep -v "root hub" | cut -d" " -f6- | sed "s/^/  /"; echo "kernel usb/uvc:"; dmesg 2>/dev/null | grep -iE "uvc|usb [0-9-.]+: (new|device descriptor|can.t|error|unable)|over-current" | tail -6 | cut -c1-150 | sed "s/^/  /"
echo "nodes: $(ls /dev/video* 2>/dev/null | tr '\n' ' ')"
echo "lamp-eyes: $(systemctl is-active lamp-eyes 2>/dev/null)"
dev=""; for d in /dev/video*; do v4l2-ctl -d $d --list-formats 2>/dev/null | grep -q MJPG && { dev=$d; break; }; done
echo "mjpg node: ${dev:-none}"
# drop the last run's frame before any exit, so an old frame is never taken as this run's
rm -f /tmp/c*.jpg /tmp/cam.jpg
[ -n "$dev" ] || exit 1
for p in /proc/[0-9]*; do ls -l $p/fd 2>/dev/null | grep -q " $dev\$" && echo "held by: $(basename $p) $(tr '\0' ' ' < $p/cmdline | cut -c1-80)"; done
if timeout 25 ffmpeg -hide_banner -loglevel error -f v4l2 -input_format mjpeg -video_size 1280x720 -i $dev -frames:v 20 -y /tmp/c%02d.jpg 2>/tmp/ff.err \
  && mv "$(ls /tmp/c[0-9]*.jpg | tail -1)" /tmp/cam.jpg; then
  rm -f /tmp/c[0-9]*.jpg
  echo "frame: OK $(stat -c %s /tmp/cam.jpg) bytes, 1280x720, 20th frame"
else
  echo "frame: capture FAILED: $(tail -2 /tmp/ff.err | tr '\n' ' ' | cut -c1-200)"; exit 1
fi

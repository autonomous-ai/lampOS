systemctl disable --now pad-tester 2>/dev/null
rm -f /etc/systemd/system/pad-tester.service; rm -rf /opt/pad-tester /tmp/padtest
for u in lamp-voice lamp-ears lamp-controls; do rm -f /etc/systemd/system/$u.service.d/zz-pad-tester-off.conf; rmdir /etc/systemd/system/$u.service.d 2>/dev/null; done
systemctl daemon-reload
systemctl enable lamp-update 2>/dev/null
systemctl start lampos-setup-done.path lampos.target lamp-update
sleep 8
systemctl is-active pad-tester lamp-voice lamp-ears lamp-controls lamp-update | paste -sd' '
ls /etc/systemd/system/*.d/ 2>/dev/null | grep -c pad-tester
sync

set -u
R=/var/tmp/asd-lat; cd $R; chmod 755 lamp-npu; mkdir -p bus
YUNET=/var/lib/lampos-npu/models/faces/yunet_2023mar_320x256_int16.nb
LAMP_NPU=on ./lamp-npu serve --socket $R/npu.sock --state $R/state --bus-root $R/bus --faces-socket $R/faces.sock \
  --faces-model $YUNET --faces-asd-visual-model $R/models/asd_visual_conv3d_int16.nb \
  --faces-asd-audio-model $R/models/asd_audio_int16.nb > $R/serve.log 2>&1 &
SERVE=$!
for i in $(seq 1 60); do grep -q 'asd_audio model .* loaded' $R/serve.log 2>/dev/null && break; sleep 0.5; done
CG=/sys/fs/cgroup$(systemctl show -p ControlGroup --value lamp-eyes.service)
bash -c "echo \$\$ > $CG/cgroup.procs && exec python3 $R/lat.py $R/faces.sock $R/lat.txt" 2>&1
kill $SERVE; wait $SERVE 2>/dev/null
echo "--- serve.log"; grep -v '^$' $R/serve.log | cut -c1-200 | tail -6
cd /; rm -rf $R

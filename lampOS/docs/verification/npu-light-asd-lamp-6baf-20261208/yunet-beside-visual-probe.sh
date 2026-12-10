# On lamp-6baf, as orangepi in /var/tmp/asd-probe: does the NPU run YuNet while Light-ASD's visual encoder runs?
set -u
P=/var/tmp/asd-probe; cd $P
cp /opt/vpm_run/vpm_run ./vpm_run
cp /var/lib/lampos-npu/models/faces/yunet_2023mar_320x256_int16.nb ./yunet.nb
head -c 245760 /dev/zero > yunet.dat; head -c 627200 /dev/zero > vis.dat
{ printf '[network]\n%s\n[input]\n%s\n[output]\n' $P/yunet.nb $P/yunet.dat; for i in $(seq 0 11); do echo $P/y_o$i.dat; done; } > y.txt
printf '[network]\n%s\n[input]\n%s\n[output]\n%s\n' $P/asd_visual_conv3d_int16.nb $P/vis.dat $P/v_o0.dat > v.txt
times() { grep -o 'run time for this network 0: [0-9]* us' "$1" | awk '{print $7}' | sort -n | awk '{a[NR]=$1} END {print "n="NR, "p50="a[int(NR*0.5)+1]/1000 "ms", "p95="a[int(NR*0.95)]/1000 "ms", "max="a[NR]/1000 "ms"}'; }
./vpm_run -s y.txt -l 200 -b 1 > y_alone.log 2>&1; echo "yunet alone: $(times y_alone.log)"
./vpm_run -s v.txt -l 40 -b 1 > v_alone.log 2>&1; echo "visual alone: $(times v_alone.log)"
./vpm_run -s v.txt -l 40 -b 1 > v_both.log 2>&1 &
V=$!; sleep 1
./vpm_run -s y.txt -l 200 -b 1 > y_both.log 2>&1
wait $V
echo "yunet beside visual: $(times y_both.log)"
echo "visual beside yunet: $(times v_both.log)"
tail -5 y_alone.log; cd /; rm -rf $P

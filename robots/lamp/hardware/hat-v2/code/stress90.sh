#!/bin/bash
# Stress 90% trên 8 nhân (busy 90 ms / nghỉ 10 ms), log nhiệt độ mỗi 5 s. Dùng: bash stress90.sh [giây]
DUR=${1:-300}; LOG=/tmp/stress90.csv
echo "t_s,load1,cpul_C,cpub_C,gpu_C,ddr_C,skin_C,freq_l_MHz,freq_b_MHz,fan_rpm" > $LOG
python3 - "$DUR" <<"PY" &
import multiprocessing as mp, time, sys
d=float(sys.argv[1])
def w():
    end=time.time()+d
    while time.time()<end:
        t=time.perf_counter()+0.09
        while time.perf_counter()<t: pass
        time.sleep(0.01)
ps=[mp.Process(target=w) for _ in range(mp.cpu_count())]; [p.start() for p in ps]; [p.join() for p in ps]
PY
S=$(date +%s)
tz(){ echo "scale=1;$(cat /sys/class/thermal/thermal_zone$1/temp)/1000" | bc; }
while [ $(( $(date +%s) - S )) -le $((DUR+60)) ]; do
  rpm=$(curl -s -m 2 localhost:8080/api/state | python3 -c "import json,sys;print(json.load(sys.stdin).get(\"rpm\"))" 2>/dev/null)
  fl=$(( $(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq)/1000 )); fb=$(( $(cat /sys/devices/system/cpu/cpu7/cpufreq/scaling_cur_freq)/1000 ))
  echo "$(( $(date +%s)-S )),$(cut -d" " -f1 /proc/loadavg),$(tz 0),$(tz 1),$(tz 4),$(tz 6),$(tz 7),$fl,$fb,$rpm" >> $LOG
  sleep 5
done
echo DONE >> $LOG

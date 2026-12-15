F=/var/tmp/sdtest.bin; S=/sys/block/mmcblk1/stat
( while sleep 5; do set -- $(cat $S); echo "  $(date +%T) inflight $9 writes-sectors $7"; done ) & M=$!
t=$(date +%s); head -c 1073741824 /dev/urandom > /tmp/sd.src 2>/dev/null || dd if=/dev/urandom of=/tmp/sd.src bs=1M count=1024 status=none
a=$(sha256sum /tmp/sd.src | cut -c1-16)
t=$(date +%s); timeout 240 dd if=/tmp/sd.src of=$F bs=4M oflag=direct conv=fsync status=none; r=$?; w=$(( $(date +%s)-t ))
rm -f /tmp/sd.src; echo 3 > /proc/sys/vm/drop_caches
t=$(date +%s); b=$(timeout 120 dd if=$F bs=4M iflag=direct status=none | sha256sum | cut -c1-16); rd=$(( $(date +%s)-t ))
kill $M; rm -f $F
echo "write rc=$r ${w}s ($(( 1024/(w>0?w:1) )) MB/s)  read ${rd}s ($(( 1024/(rd>0?rd:1) )) MB/s)  verify: $([ "$a" = "$b" ] && echo MATCH || echo "MISMATCH $a $b")"
dmesg | grep -i -E "mmcblk1|i/o error|blk_update|timeout" | tail -5

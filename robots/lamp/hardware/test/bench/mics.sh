[ "$(hostname)" = lamp-dbda ] || exit 1
systemctl stop lamp-voice lamp-ears; sleep 1
echo "REC start $(date +%T)"
arecord -q -D plughw:device_cmedia,0 -f S16_LE -r 48000 -c 1 -d 10 /tmp/mic-cmedia.wav & a=$!
arecord -q -D plughw:device_micro2,0 -f S16_LE -r 48000 -c 1 -d 10 /tmp/mic-jieli.wav & b=$!
wait $a $b; echo "REC done $(date +%T)"
for f in cmedia jieli; do python3 - /tmp/mic-$f.wav $f <<'P'
import sys, wave, struct, math
w=wave.open(sys.argv[1]); n=w.getnframes(); d=struct.unpack("<%dh"%n, w.readframes(n))
r=math.sqrt(sum(x*x for x in d)/max(n,1)); print(f"{sys.argv[2]}: {n/48000:.1f}s level {20*math.log10(max(r,1)/32768):.1f} dBFS peak {max(abs(x) for x in d)}")
P
done
for f in cmedia jieli; do echo "PLAY $f $(date +%T)"; aplay -q -D device_speaker /tmp/mic-$f.wav; sleep 1; done
systemctl start lamp-ears lamp-voice; echo "voice: $(systemctl is-active lamp-voice) ears: $(systemctl is-active lamp-ears)"

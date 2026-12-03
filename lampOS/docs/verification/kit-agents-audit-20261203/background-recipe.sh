set -eu
lm sim > sim.out 2>&1 &
echo $! > sim.pid
sleep 2
eval "$(head -1 sim.out)"
lm doctor

kill "$(cat sim.pid)"
set +e
wait "$(cat sim.pid)"
result=$?
set -e
printf "Owned sim wait status: %s\n" "$result"
test "$result" -eq 143

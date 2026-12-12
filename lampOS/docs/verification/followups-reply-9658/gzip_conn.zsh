#!/bin/zsh
# Plain against gzip on one client each (#9658, 12 Dec, the PM's c7643446431).
# Numbers only. Two blocks of N requests (default 20): N plain on one curl process,
# then N gzipped on another, so a request that leaves its connection closed shows as
# a new connection on the next one in its own block (num_connects = 1).
#
#   RELAY_URL=https://…/deepseek RELAY_KEY=… zsh gzip_conn.zsh [N] [BODY_KB]
#
# Per request, one line: arm, index, http_code, num_connects, time_connect,
# time_appconnect, time_starttransfer (s), size_upload. The body is gzip_ab.py's
# synthetic one (~60 KB of fixed text and one fixed question, max_tokens 32, no one's
# words); gzip is level 1, as the lamp's flate2 fastest. 2 x N calls in all.
set -eu
N=${1:-20} ; KB=${2:-60}
(( N >= 1 && N <= 20 )) || { print -u2 "at most 20 a block (40 calls)"; exit 2; }
: ${RELAY_URL:?} ${RELAY_KEY:?}
HERE=${0:A:h}
T=$(mktemp -d) ; trap 'rm -rf $T' EXIT
python3.12 -I -c "import sys; sys.path.insert(0, sys.argv[1]); import gzip_ab; open(sys.argv[2],'wb').write(gzip_ab.body(int(sys.argv[3])))" $HERE $T/body.json $KB
python3.12 -I -c "import gzip,sys; open(sys.argv[2],'wb').write(gzip.compress(open(sys.argv[1],'rb').read(), compresslevel=1))" $T/body.json $T/body.json.gz
URL="${RELAY_URL%/}/chat/completions"
# The key goes to curl in a config file, never on its command line.
print -r -- "header = \"authorization: Bearer $RELAY_KEY\"" > $T/auth.cfg ; chmod 600 $T/auth.cfg
FMT='%{http_code} %{num_connects} %{time_connect} %{time_appconnect} %{time_starttransfer} %{size_upload}\n'
block() {   # one curl process, N transfers, so its connection is reused when it can be
  local arm=$1 data=$2 extra=$3 args=() i
  for i in {1..$N}; do
    (( i > 1 )) && args+=(--next)
    args+=(-sS -o /dev/null -K $T/auth.cfg -H 'content-type: application/json' $=extra
           --data-binary @$data -w "$arm $i $FMT" $URL)
  done
  curl $args
}
block plain $T/body.json ''
block gzip $T/body.json.gz '-H content-encoding:gzip'

#!/usr/bin/env bash
# Build and (re)start the search layer container on this machine, next to the model server.
# Addresses and ports come from an env file (SL_ENV_FILE, default ~/.config/search-layer/layer.env;
# see layer.env.example) or the environment; nothing is built in. Variables already set in the
# environment win over the file.
# The key file is mounted read-only; the layer re-reads it when it changes, so placing
# or replacing the key needs no restart.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
keydir=$HOME/.config/search-layer
envfile=${SL_ENV_FILE:-$keydir/layer.env}
if [ -f "$envfile" ]; then
  while IFS='=' read -r k v; do
    case "$k" in SL_*) if [ -z "${!k:-}" ]; then export "$k=$v"; fi ;; esac
  done < <(grep -E '^SL_[A-Z0-9_]+=' "$envfile")
fi
for v in SL_HOST SL_PORT SL_ALLOW SL_UPSTREAM; do
  [ -n "${!v:-}" ] || { echo "$v is not set (see layer.env.example)" >&2; exit 2; }
done
home=${SL_HOME:-$HOME/search-layer-data}
mkdir -p "$home" "$keydir"
chmod 700 "$keydir"
image=${SL_IMAGE:-search-layer}
name=${SL_NAME:-search-layer}
docker build -q -t "$image" "$here" >/dev/null
# Serper: only the live copy (SL_LIVE_NAME, default "search-layer") calls it for real; every other
# copy replays saved answers (0 credits) unless SL_SERPER is set (record needs SL_SERPER_BUDGET).
if [ "$name" = "${SL_LIVE_NAME:-search-layer}" ]; then serper=${SL_SERPER:-real}; else serper=${SL_SERPER:-replay}; fi
docker rm -f "$name" >/dev/null 2>&1 || true
docker run -d --name "$name" --restart unless-stopped --network host \
  --user "$(id -u):$(id -g)" \
  -e SL_ALLOW="$SL_ALLOW" -e SL_HOST="$SL_HOST" -e SL_PORT="$SL_PORT" -e SL_UPSTREAM="$SL_UPSTREAM" \
  -e SL_TIMING_LOG=/data/${SL_TIMING_FILE:-timing.jsonl} -e SL_DEBUG_LOG=${SL_DEBUG_FILE:+/data/$SL_DEBUG_FILE} \
  -e SL_KEY_FILE=/keys/env -e SL_KEY_FILE_HOST="$keydir/env" -e SL_MODE="${SL_MODE:-serper}" \
  ${SL_SEARXNG:+-e SL_SEARXNG=$SL_SEARXNG} ${SL_CACHE_SECONDS:+-e SL_CACHE_SECONDS=$SL_CACHE_SECONDS} \
  ${SL_BREAKER_SECONDS:+-e SL_BREAKER_SECONDS=$SL_BREAKER_SECONDS} ${SL_PAGE_DATES:+-e SL_PAGE_DATES=$SL_PAGE_DATES} \
  ${SL_EXTRA_BINDS:+-e SL_EXTRA_BINDS=$SL_EXTRA_BINDS} \
  ${SL_SERPER_URL:+-e SL_SERPER_URL=$SL_SERPER_URL} ${SL_SEARCH:+-e SL_SEARCH=$SL_SEARCH} \
  ${SL_SERPER_PING_SECONDS:+-e SL_SERPER_PING_SECONDS=$SL_SERPER_PING_SECONDS} ${SL_SERPER_NEWS:+-e SL_SERPER_NEWS=$SL_SERPER_NEWS} \
  ${SL_SERPER_PROBE_SECONDS:+-e SL_SERPER_PROBE_SECONDS=$SL_SERPER_PROBE_SECONDS} ${SL_SWITCH_FILE:+-e SL_SWITCH_FILE=$SL_SWITCH_FILE} \
  -e SL_SERPER="$serper" ${SL_SERPER_BUDGET:+-e SL_SERPER_BUDGET=$SL_SERPER_BUDGET} \
  ${SL_SERPER_FILE:+-e SL_SERPER_FILE=$SL_SERPER_FILE} ${SL_SERPER_HEDGE:+-e SL_SERPER_HEDGE=$SL_SERPER_HEDGE} \
  -v "$home:/data" -v "$keydir:/keys:ro" \
  "$image" >/dev/null
echo "started $name (Serper $serper): $(docker ps --filter name="^$name\$" --format '{{.Status}}')"

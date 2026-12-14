#!/bin/sh
# Offline test of update-claude with stand-in launchers in a made-up home folder. No network, no real Claude Code.
# Usage: test-update-claude.sh /path/to/update-claude
U="$1"; T=$(mktemp -d); fails=0
mk() { # name, version behaviour, update behaviour
  H="$T/$1"; mkdir -p "$H/.local/bin" "$H/mind"
  cat > "$H/.local/bin/claude" <<STUB
#!/bin/sh
case "\$1" in
  --version) $2 ;;
  update) $3 ;;
esac
STUB
  chmod 755 "$H/.local/bin/claude"
}
run() { # name, max seconds, expected text
  H="$T/$1"; s=$(date +%s)
  out=$(HOME="$H" CLAUDE_CONFIG_DIR="$H/config" UPDATE_CLAUDE_PROBE=1 "$U" 2 2>&1); code=$?
  e=$(( $(date +%s) - s ))
  ok=PASS; [ "$code" = 0 ] || ok=FAIL; [ "$e" -le "$2" ] || ok=FAIL
  case "$out" in *"$3"*) ;; *) ok=FAIL ;; esac
  [ "$ok" = PASS ] || fails=$((fails + 1))
  printf '%-22s %s exit %s in %s s (limit %s) | %s\n' "$1" "$ok" "$code" "$e" "$2" "$out"
}
mk normal 'echo "9.9.9 (Claude Code)"' 'echo "Claude Code is up to date (9.9.9)"'
mk version-hangs 'sleep 600' 'echo "Claude Code is up to date (9.9.9)"'
mk update-hangs 'echo "9.9.9 (Claude Code)"' 'sleep 600'
mk update-fails 'echo "9.9.9 (Claude Code)"' 'echo "Error: failed to reach the server"; exit 3'
mk pipe-held 'echo "9.9.9 (Claude Code)"' 'setsid sh -c "echo \$\$ > '"$T"'/held.pid; sleep 600" & sleep 600'
mk no-launcher 'true' 'true'; rm -f "$T/no-launcher/.local/bin/claude"
run normal 3 '9.9.9 (Claude Code) -> 9.9.9 (Claude Code)'
run version-hangs 6 'none -> none'
run update-hangs 5 '9.9.9 (Claude Code) -> 9.9.9 (Claude Code)'
run update-fails 3 '9.9.9 (Claude Code) -> 9.9.9 (Claude Code)'
run pipe-held 11 'starting on the version it has'
run no-launcher 3 'none -> none'
echo "log lines written: $(cat "$T"/*/mind/claude-update.log 2>/dev/null | wc -l)"
[ -f "$T/held.pid" ] && kill "$(cat "$T/held.pid")" 2>/dev/null
rm -rf "$T"
echo "RESULT $([ "$fails" = 0 ] && echo PASS || echo "FAIL ($fails)")"

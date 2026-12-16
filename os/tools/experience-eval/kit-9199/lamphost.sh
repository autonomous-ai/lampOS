# Sourced, not run (#9784). The lamp's ssh target from the team's lamp table, never a hard-coded lamp:
#   LAMP=lamp-xxxx (required), LAMPS_TSV (default ~/lamp-rows/v2/lamps.tsv: name lamp host speaker mac engine note,
#   tab-separated). Sets LNAME (Kai, Finn, ...), LHOST, LSPEAKER ("-" = this Mac) and exports
#   LAMP_SSH_TARGET=<user>@<host> for run.py. The user is LAMP_USER (default orangepi, the team's lamp user) and extra
#   ssh options are LAMP_SSH_OPTS (default none: ssh's default key), the same two names as tools/lamp-lock.sh reads
#   (#10108's ROW, the PM 19:33: a lamp whose login and key are not the team's). Returns 2 for a lamp not in the table.
lamp_from_table() {
  local row
  [[ ${LAMP:-} =~ ^lamp-[0-9a-f]{4}$ ]] || { echo "REFUSED: LAMP=${LAMP:-unset} is not lamp-<4 hex>"; return 2; }
  LAMPS_TSV=${LAMPS_TSV:-$HOME/lamp-rows/v2/lamps.tsv}
  row=$(awk -F'\t' -v l="$LAMP" '!/^#/ && $2 == l {print $1 "\t" $3 "\t" $4; exit}' "$LAMPS_TSV" 2>/dev/null)
  [[ -n $row ]] || { echo "REFUSED: $LAMP is not in $LAMPS_TSV (the team's lamp table)"; return 2; }
  IFS=$'\t' read -r LNAME LHOST LSPEAKER <<<"$row"
  [[ $LHOST =~ ^[A-Za-z0-9.-]+$ ]] || { echo "REFUSED: $LAMP's host '$LHOST' in $LAMPS_TSV is not a host name"; return 2; }
  LAMP_USER=${LAMP_USER:-orangepi}
  [[ $LAMP_USER =~ ^[a-z_][a-z0-9_-]{0,31}$ ]] || { echo "REFUSED: LAMP_USER '$LAMP_USER' is not a login name"; return 2; }
  # Split on spaces, as lamp-lock.sh does; only option-like words (no quotes, no shell characters).
  local w; for w in ${LAMP_SSH_OPTS:-}; do
    [[ $w =~ ^[A-Za-z0-9_.,:/=~+@-]+$ ]] || { echo "REFUSED: LAMP_SSH_OPTS word '$w' is not an ssh option or value"; return 2; }; done
  export LAMP_USER LAMP_SSH_OPTS="${LAMP_SSH_OPTS:-}" LAMP_SSH_TARGET="$LAMP_USER@$LHOST"
}

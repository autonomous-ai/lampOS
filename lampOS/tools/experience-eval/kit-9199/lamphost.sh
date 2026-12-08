# Sourced, not run (#9784). The lamp's ssh target from the team's lamp table, never a hard-coded lamp:
#   LAMP=lamp-xxxx (required), LAMPS_TSV (default ~/lamp-rows/v2/lamps.tsv: name lamp host speaker mac engine note,
#   tab-separated). Sets LNAME (Kai, Finn, ...), LHOST, LSPEAKER ("-" = this Mac) and exports
#   LAMP_SSH_TARGET=orangepi@<host> for run.py. The user is the team's lamp user (orangepi) and the key is ssh's
#   default, as every team kit and ~/seventh-watch/lamp-lock.sh reach a lamp. Returns 2 for a lamp not in the table.
lamp_from_table() {
  local row
  [[ ${LAMP:-} =~ ^lamp-[0-9a-f]{4}$ ]] || { echo "REFUSED: LAMP=${LAMP:-unset} is not lamp-<4 hex>"; return 2; }
  LAMPS_TSV=${LAMPS_TSV:-$HOME/lamp-rows/v2/lamps.tsv}
  row=$(awk -F'\t' -v l="$LAMP" '!/^#/ && $2 == l {print $1 "\t" $3 "\t" $4; exit}' "$LAMPS_TSV" 2>/dev/null)
  [[ -n $row ]] || { echo "REFUSED: $LAMP is not in $LAMPS_TSV (the team's lamp table)"; return 2; }
  IFS=$'\t' read -r LNAME LHOST LSPEAKER <<<"$row"
  [[ $LHOST =~ ^[A-Za-z0-9.-]+$ ]] || { echo "REFUSED: $LAMP's host '$LHOST' in $LAMPS_TSV is not a host name"; return 2; }
  export LAMP_SSH_TARGET="orangepi@$LHOST"
}

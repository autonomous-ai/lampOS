#!/usr/bin/env bash
# Tests for sync-skills.sh with no lamp: folders standing for /var/lib/pai/skills and
# pai-skills' state, and stand-ins for ssh, sshpass and sudo for --lamp. Runs on bash 3.2.
# Run: os/deploy/sync-skills-test.sh
set -uo pipefail
# The runner's own ssh and sudo settings never reach a case.
unset PAI_SSH PAI_SUDO LAMP_SSH LAMP_SUDO

SYNC=$(cd "$(dirname "$0")" && pwd)/sync-skills.sh
REPO=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
failures=0
check() {
  if eval "$2"; then echo "ok: $1"; else echo "FAIL: $1"; failures=$((failures + 1)); fi
}
mode() { stat -c %a "$1" 2>/dev/null || stat -f %Lp "$1"; }
D=$T/skills
S=$T/state
mkdir -p "$S"
sync() { "$SYNC" --dir "$D" --state-dir "$S" "$@" 2>&1; }
OFF_LINE=$'# Installed off until its lamp check (lamp-update\'s install::PRODUCT_SKILLS_OFF).\nenabled = false'

# Independently reconstruct install::SETTINGS for the current build and
# the last fixture with disabled skills. Compare every path and byte.
matches_install() {
  local rev=$1 expected=$T/expected-$1 source=$T/source-$1 file skill kind
  mkdir -p "$expected" "$source"
  git -C "$REPO" archive "$rev" skills os/crates/skills/src/core_agent/briefs os/crates/update/src/install.rs \
    ':(exclude,glob)skills/*/tests/**' | tar -x -C "$source" || return 1
  while read -r kind skill file; do
    mkdir -p "$expected/$skill/$(dirname "$file")" || return 1
    case $kind in
      core_brief) cp "$source/os/crates/skills/src/core_agent/briefs/$skill.py" "$expected/$skill/$file" || return 1 ;;
      skill_file_off) { echo "$OFF_LINE"; cat "$source/skills/$skill/$file"; } >"$expected/$skill/$file" || return 1 ;;
      skill_file) cp "$source/skills/$skill/$file" "$expected/$skill/$file" || return 1 ;;
    esac
  done < <(sed -En '
    s/^ *skill_file!\("([^"]+)", "([^"]+)"\),$/skill_file \1 \2/p
    s/^ *skill_file_off!\("([^"]+)"\),$/skill_file_off \1 skill.toml/p
    s/^ *core_brief!\("([^"]+)"\),$/core_brief \1 scripts\/agent.py/p
  ' "$source/os/crates/update/src/install.rs")
  diff -r "$expected" "$D"
}

# A blank lamp, dry run: everything to add, nothing written.
out=$(sync)
check "a dry run lists startle and reminders to add" '[[ $out == *"add: startle/skill.toml"* && $out == *"add: reminders/skill.toml"* ]]'
check "a dry run writes nothing" '[[ ! -e $D ]]'
check "a dry run says so" '[[ $out == *"dry run: nothing written"* ]]'

# The skills folder is never made: --apply to a folder that isn't there writes nothing.
out=$(sync --apply); code=$?
check "apply to a missing folder fails" '[[ $code -ne 0 && $out == *"is not a folder: nothing written"* ]]'
check "apply to a missing folder makes none" '[[ ! -e $D ]]'
mkdir -p "$D"

# Applied: every product skill's files, no tests, no parked skills, 0644 files.
out=$(sync --apply)
check "fresh sync matches install including every agent brief" 'matches_install HEAD'
check "sit-back is the only installed agent brief" '[[ $(find "$D" -path "*/scripts/agent.py") == "$D/sit-back/scripts/agent.py" ]]'
check "apply writes the product skills" '[[ -f $D/startle/skill.toml && -f $D/reminders/SKILL.md && -f $D/welcome-back/lights/warm_glow.toml ]]'
check "a written file is the repo's own" 'cmp -s "$D/reminders/skill.toml" "$REPO/skills/reminders/skill.toml"'
check "no tests folder is written" '[[ -z $(find "$D" -path "*/tests*") ]]'
check "a skill not in the product is not written" '[[ ! -e $D/desk-tutor && ! -e $D/guard-mode ]]'
for skill in light-out smoky-air feelings room-temperature room-humidity posture seen-celebrate seen-drink seen-eat seen-tired; do
  check "$skill is absent from a fresh sync" '[[ ! -e $D/$skill ]]'
done
check "bedtime-morning keeps its own file" 'cmp -s "$D/bedtime-morning/skill.toml" "$REPO/skills/bedtime-morning/skill.toml"'
check "files are 0644 and folders 0755" '[[ $(mode "$D/startle/skill.toml") == 644 && $(mode "$D/startle") == 755 ]]'
check "nothing is left unpacked beside the folder" '[[ -z $(find "$T" -maxdepth 1 -name ".sync-skills.*") ]]'

# Again: nothing to do.
out=$(sync)
check "a second run finds nothing to add or change" '[[ $out == *"0 to add, 0 to change"* ]]'

# A changed file is put back; the person's own skill and a stray file are never touched.
echo "changed here" >>"$D/reminders/SKILL.md"
mkdir -p "$D/my-own-skill" && echo mine >"$D/my-own-skill/skill.toml"
echo mine >"$D/startle/notes.md"
out=$(sync)
check "a changed file is listed as a change" '[[ $out == *"change: reminders/SKILL.md"* ]]'
check "a stray file in a product folder is listed as left" '[[ $out == *"left: startle/notes.md"* ]]'
check "a skill the person installed is not listed" '[[ $out != *my-own-skill* ]]'
sync --apply >/dev/null
check "apply puts the changed file back" 'cmp -s "$D/reminders/SKILL.md" "$REPO/skills/reminders/SKILL.md"'
check "apply never deletes a stray file" '[[ $(cat "$D/startle/notes.md") == mine ]]'
check "apply never touches a skill the person installed" '[[ $(cat "$D/my-own-skill/skill.toml") == mine ]]'

# An older revision still needs its prefix and keeps a manual turn-on.
D=$T/legacy
mkdir -p "$D"  # the script never makes the skills folder (#11630)
git -C "$REPO" show 024e83e616:skills/light-out/skill.toml >"$T/legacy-light-out"
sync --rev 024e83e616 --apply >/dev/null
check "older sync matches install including every agent brief" 'matches_install 024e83e616'
check "an off skill gets the off line above its skill.toml" '[[ $(head -n 2 "$D/light-out/skill.toml") == "$OFF_LINE" ]]'
check "an off skill is otherwise its own file" 'cmp -s <(tail -n +3 "$D/light-out/skill.toml") "$T/legacy-light-out"'

tail -n +3 "$D/light-out/skill.toml" >"$T/on" && cp "$T/on" "$D/light-out/skill.toml"
out=$(sync --rev 024e83e616 --apply)
check "an off skill turned on is said kept on" '[[ $out == *"kept on: light-out"* ]]'
check "an off skill turned on is written without the off line" 'cmp -s "$D/light-out/skill.toml" "$T/legacy-light-out"'

sync --apply >/dev/null
check "a current sync leaves an older posture installation alone" '[[ -f $D/posture/skill.toml ]]'
check "a current sync preserves an earlier manual trial" 'cmp -s "$D/light-out/skill.toml" "$T/on"'

# Use the last revision before Bedtime and Morning shipped enabled.
D=$T/disabled
mkdir -p "$D"
sync_off() { "$SYNC" --rev 43db5a8f15^ --dir "$D" --state-dir "$S" "$@" 2>&1; }
sync_off --apply >/dev/null
cp "$D/bedtime-morning/skill.toml" "$T/default-off"
# Bedtime and Morning, off by its own enabled = false (Jarvis's P2): kept on when `on` names it,
# or when the lamp's file turns it on; off again when the lamp turned it off again.
echo bedtime-morning >"$S/on"
out=$(sync_off --apply)
check "a skill named in on is said kept on" '[[ $out == *"kept on: bedtime-morning (named in"* ]]'
check "a skill named in on is written turned on" 'grep -q "^enabled = true" "$D/bedtime-morning/skill.toml"'
check "turned on differs from the build's file only in enabled" 'diff <(grep -v "^enabled" "$D/bedtime-morning/skill.toml") <(grep -v "^enabled" "$T/default-off") >/dev/null'
rm "$S/on"
out=$(sync_off)
check "a skill whose lamp file turns it on stays on without on" '[[ $out == *"kept on: bedtime-morning (its skill.toml"* && $out == *"0 to change"* ]]'
sed "s/^enabled = true/enabled = false/" "$D/bedtime-morning/skill.toml" >"$T/off" && cp "$T/off" "$D/bedtime-morning/skill.toml"
out=$(sync_off)
check "a skill the lamp turned off again stays off" '[[ $out != *"kept on: bedtime-morning"* && $out == *"0 to change"* ]]'
# Reviewer-two's P2: with `on` still naming it, a file turned off again (and not the build's) wins.
echo bedtime-morning >"$S/on"
{ echo "# turned off again here"; cat "$T/default-off"; } >"$T/off"
cp "$T/off" "$D/bedtime-morning/skill.toml"
out=$(sync_off --apply)
check "a file turned off again wins over on, and is said" '[[ $out == *"left off: bedtime-morning"* && $out != *"kept on: bedtime-morning"* ]]'
check "a file turned off again is left as it is" 'cmp -s "$D/bedtime-morning/skill.toml" "$T/off"'
check "a file turned off again is not listed as a stray" '[[ $out != *"left: bedtime-morning/skill.toml"* ]]'
# With `on` naming it and the lamp's file the build's own, or missing, it is kept on.
cp "$T/default-off" "$D/bedtime-morning/skill.toml"
out=$(sync_off --apply)
check "on with the build's own file keeps it on" '[[ $out == *"kept on: bedtime-morning (named in"* ]] && grep -q "^enabled = true" "$D/bedtime-morning/skill.toml"'
rm "$D/bedtime-morning/skill.toml"
out=$(sync_off --apply)
check "on with the file missing keeps it on" '[[ $out == *"kept on: bedtime-morning (named in"* ]] && grep -q "^enabled = true" "$D/bedtime-morning/skill.toml"'
rm "$S/on"

# An older build: --rev reads that build's lists (startle is not a product skill before 06478cdc2).
out=$("$SYNC" --rev 06478cdc2^ --dir "$T/older" --state-dir "$S" 2>&1)
check "--rev takes that build's PRODUCT_SKILLS" '[[ $out != *"startle/"* && $out == *"add: reminders/skill.toml"* ]]'
"$SYNC" --rev no-such-rev --dir "$T/older" --state-dir "$S" >/dev/null 2>&1; code=$?
check "an unknown --rev fails and writes nothing" '[[ $code -ne 0 && ! -e $T/older ]]'

# --lamp: over stand-in ssh and sudo, password from PAI_SUDO on sudo's stdin only.
mkdir -p "$T/bin" "$T/tmp"
printf '%s\n' '#!/usr/bin/env bash' 'while [[ $1 == -o ]]; do shift 2; done' \
  'echo "ssh $1" >>"$FAKE_LOG"; shift' 'exec bash -c "$*"' >"$T/bin/ssh"
printf '%s\n' '#!/usr/bin/env bash' \
  'if [[ $1 == -S ]]; then read -r password; echo "sudo password: $password" >>"$FAKE_LOG"; shift 3' \
  'elif [[ $1 == -n ]]; then echo "sudo -n" >>"$FAKE_LOG"; shift; fi' 'exec "$@"' >"$T/bin/sudo"
printf '%s\n' '#!/usr/bin/env bash' 'echo "sshpass $1" >>"$FAKE_LOG"; shift' 'exec "$@"' >"$T/bin/sshpass"
chmod +x "$T/bin/ssh" "$T/bin/sudo" "$T/bin/sshpass"
L=$T/lamp-skills
mkdir -p "$L"
export FAKE_LOG=$T/log
: >"$FAKE_LOG"
out=$(PATH=$T/bin:$PATH "$SYNC" --lamp pi@lamp --dir relative 2>&1); code=$?
check "a relative --dir is refused" '[[ $code -eq 2 ]]'
out=$(PATH=$T/bin:$PATH TMPDIR=$T/tmp PAI_SUDO=pw LAMP_SUDO=old "$SYNC" --apply --lamp pi@lamp --dir "$L" --state-dir "$S" 2>&1 </dev/null); code=$?
check "--lamp --apply writes the lamp's folder" '[[ $code -eq 0 && -f $L/startle/skill.toml ]]'
check "--lamp says where it wrote" '[[ $out == *"in $L on pi@lamp"* ]]'
check "--lamp --apply leaves nothing in either temp folder" '[[ -z $(ls -A "$T/tmp") ]]'
check "--lamp goes over ssh to the target" 'grep -q "^ssh pi@lamp" "$FAKE_LOG"'
check "PAI_SUDO reaches sudo on its stdin, over the old LAMP_SUDO" 'grep -q "^sudo password: pw" "$FAKE_LOG" && ! grep -q "^sudo password: old" "$FAKE_LOG"'
check "the password is not in any command line" '! grep -E "^ssh .*pw" "$FAKE_LOG" >/dev/null'
# The old name is read only while PAI_SUDO is unset.
rm -rf "$L" && mkdir -p "$L"
: >"$FAKE_LOG"
out=$(PATH=$T/bin:$PATH TMPDIR=$T/tmp LAMP_SUDO=old "$SYNC" --apply --lamp pi@lamp --dir "$L" --state-dir "$S" 2>&1 </dev/null); code=$?
check "LAMP_SUDO reaches sudo while PAI_SUDO is unset" '[[ $code -eq 0 ]] && grep -q "^sudo password: old" "$FAKE_LOG"'

# A refused sudo (Fourteen's P3) writes nothing and leaves no copy on the lamp.
printf '%s\n' '#!/usr/bin/env bash' 'echo "sudo refused" >>"$FAKE_LOG"; exit 1' >"$T/bin/sudo"
rm -rf "$L" && mkdir -p "$L"
out=$(PATH=$T/bin:$PATH TMPDIR=$T/tmp "$SYNC" --apply --lamp pi@lamp --dir "$L" --state-dir "$S" 2>&1 </dev/null); code=$?
check "a refused sudo fails and writes nothing" '[[ $code -ne 0 && ! -e $L/startle ]]'
check "a refused sudo leaves no copy behind" '[[ -z $(ls -A "$T/tmp") ]]'

# PAI_SSH replaces the ssh command (Jarvis's P3: sshpass for a lamp reached by password).
: >"$FAKE_LOG"
out=$(PATH=$T/bin:$PATH PAI_SSH="sshpass -e ssh" LAMP_SSH=ssh "$SYNC" --lamp pi@lamp --dir "$L" --state-dir "$S" 2>&1 </dev/null)
check "PAI_SSH replaces the ssh command, over the old LAMP_SSH" 'grep -q "^sshpass -e" "$FAKE_LOG"'
# The old name is read only while PAI_SSH is unset.
: >"$FAKE_LOG"
out=$(PATH=$T/bin:$PATH LAMP_SSH="sshpass -e ssh" "$SYNC" --lamp pi@lamp --dir "$L" --state-dir "$S" 2>&1 </dev/null)
check "LAMP_SSH replaces the ssh command while PAI_SSH is unset" 'grep -q "^sshpass -e" "$FAKE_LOG"'

# AppleDouble and Finder files (Jarvis's 09:04 on 06c1: a Mac's tar wrote seven `._*`) are never
# carried, whether macOS tar adds them to the archive or a source tree holds them.
# A stand-in tar that adds a `._` twin beside each file it packs, as macOS tar does for a file
# with extended attributes, and logs whether COPYFILE_DISABLE was set.
printf '%s\n' '#!/usr/bin/env bash' \
  'echo "tar COPYFILE_DISABLE=${COPYFILE_DISABLE:-}" >>"$FAKE_LOG"' \
  'if [[ " $* " == *" -cf "* ]]; then' \
  '  c=; for a in "$@"; do [[ $prev == -C ]] && c=$a; prev=$a; done' \
  '  list=${@: -1}; while IFS= read -r f; do d=$(dirname "$f"); echo junk >"$c/$d/._$(basename "$f")"; echo "$d/._$(basename "$f")" >>"$list"; done < <(cat "$list")' \
  '  : >"$c/.DS_Store"; echo .DS_Store >>"$list"' \
  'fi' \
  'exec "$REAL_TAR" "$@"' >"$T/bin/tar"
chmod +x "$T/bin/tar"
export REAL_TAR=$(command -v tar)
A=$T/apple
mkdir -p "$A"
: >"$FAKE_LOG"
out=$(PATH=$T/bin:$PATH "$SYNC" --apply --dir "$A" --state-dir "$S" 2>&1); code=$?
check "apply through a tar that adds ._ files still writes the skills" '[[ $code -eq 0 && -f $A/startle/skill.toml ]]'
check "no ._ file is written" '[[ -z $(find "$A" -name "._*") ]]'
check "no .DS_Store is written" '[[ -z $(find "$A" -name .DS_Store) ]]'
check "each one is said refused" '[[ $out == *"refused: startle/._skill.toml"* ]]'
check "tar packs with COPYFILE_DISABLE=1" 'grep -q "^tar COPYFILE_DISABLE=1" "$FAKE_LOG"'
rm "$T/bin/tar"
# The lamp's own ._ files (left by an earlier run) are said as safe to remove, never deleted.
echo junk >"$A/startle/._SKILL.md"
out=$("$SYNC" --dir "$A" --state-dir "$S" 2>&1)
check "a ._ file on the lamp is listed as not a skill's" '[[ $out == *"left: startle/._SKILL.md (an AppleDouble or Finder file"* ]]'
check "a ._ file on the lamp is not deleted" '[[ -f $A/startle/._SKILL.md ]]'
# A source tree holding ._x and .DS_Store (a commit made from a Mac) syncs without them.
G=$T/repo
mkdir -p "$G/os/deploy" "$G/os/crates/update/src"
cp "$SYNC" "$G/os/deploy/"
cp "$REPO/os/crates/update/src/install.rs" "$G/os/crates/update/src/"
mkdir -p "$G/os/crates/skills/src/core_agent"
cp -R "$REPO/os/crates/skills/src/core_agent/briefs" "$G/os/crates/skills/src/core_agent/"
git -C "$REPO" archive HEAD skills ':(exclude,glob)skills/*/tests/**' | tar -x -C "$G"
echo junk >"$G/skills/startle/._x" && echo junk >"$G/skills/startle/.DS_Store"
git -C "$G" init -q && git -C "$G" add -A && git -C "$G" -c user.name=t -c user.email=t@t commit -qm t
# A Mac's tar reads a `._x` entry as metadata for the next file and stops (Fourteen on #3184):
# a stand-in tar that fails to unpack any archive holding one, as macOS bsdtar does.
printf '%s\n' '#!/usr/bin/env bash' \
  'if [[ " $* " == *" -x "* && " $* " != *" -f "* ]]; then' \
  '  in=$(mktemp); cat >"$in"' \
  '  if "$REAL_TAR" -tf "$in" | grep -qE "(^|/)(\._[^/]*|\.DS_Store)$"; then echo "Failed to restore metadata" >&2; rm -f "$in"; exit 1; fi' \
  '  "$REAL_TAR" "$@" -f "$in"; s=$?; rm -f "$in"; exit $s' \
  'fi' \
  'exec "$REAL_TAR" "$@"' >"$T/bin/tar"
chmod +x "$T/bin/tar"
mkdir -p "$T/fromrepo"
out=$(PATH=$T/bin:$PATH "$G/os/deploy/sync-skills.sh" --apply --dir "$T/fromrepo" --state-dir "$S" 2>&1); code=$?
rm "$T/bin/tar"
check "a source tree with ._x syncs through a Mac's tar" '[[ $code -eq 0 && -f $T/fromrepo/startle/skill.toml ]]'
check "a source tree's ._x and .DS_Store are not carried" '[[ ! -e $T/fromrepo/startle/._x && ! -e $T/fromrepo/startle/.DS_Store ]]'

# The defaults follow the lamp's layout (Reviewer 4 on #11593). A lamp not yet moved has only the
# old OS's folders: written there, its `on` read there, and the new folder never made (the move
# refuses a store whose new name is already there).
R=$T/root-old
mkdir -p "$R/var/lib/lampOS/skills" "$R/var/lib/lampos-skills-state"
echo bedtime-morning >"$R/var/lib/lampos-skills-state/on"
out=$(SYNC_SKILLS_ROOT=$R "$SYNC" --rev 43db5a8f15^ --apply 2>&1); code=$?
check "a lamp not yet moved is said so" '[[ $code -eq 0 && $out == *"this lamp is not yet moved"* ]]'
check "a lamp not yet moved gets its skills in the old OS's folder" '[[ -f $R/var/lib/lampOS/skills/startle/skill.toml ]]'
check "a lamp not yet moved gets no new skills folder" '[[ ! -e $R/var/lib/pai ]]'
check "a lamp not yet moved has on read from the old OS's state" '[[ $out == *"kept on: bedtime-morning (named in $R/var/lib/lampos-skills-state/on"* ]]'
# A moved lamp: the new folders, even with the old ones still there.
R=$T/root-moved
mkdir -p "$R/var/lib/pai/skills" "$R/var/lib/pai-skills-state" "$R/var/lib/lampOS/skills"
out=$(SYNC_SKILLS_ROOT=$R "$SYNC" --apply 2>&1); code=$?
check "a moved lamp is said so" '[[ $code -eq 0 && $out == *"this lamp is moved to the new names"* ]]'
check "a moved lamp gets its skills in the new folder" '[[ -f $R/var/lib/pai/skills/startle/skill.toml && ! -e $R/var/lib/lampOS/skills/startle ]]'
# Neither folder: refused, nothing made.
R=$T/root-none
mkdir -p "$R"
out=$(SYNC_SKILLS_ROOT=$R "$SYNC" --apply 2>&1); code=$?
check "a lamp with no skills folder is refused" '[[ $code -ne 0 && $out == *"no skills folder found"* && -z $(ls -A "$R") ]]'

echo
if [[ $failures -eq 0 ]]; then echo "all passed"; else echo "$failures failed"; exit 1; fi

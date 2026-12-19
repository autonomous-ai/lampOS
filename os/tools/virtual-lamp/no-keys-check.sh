#!/usr/bin/env bash
# no-keys-check.sh IMAGE: the image holds no key, token or credential. It is published to a registry (nightly, for CI), so a file that slipped into the build
# would be public to whoever can pull it. Looked at: every file name in the image; the text of the folders this repository fills; the lamp's own programs
# (token shapes only); the image's environment and build history. An image from a commit before the rename (a promoted one) has
# the old folder and program names: both are looked at. Only paths and names are printed, never a line of a file. Exit 0 when nothing was found.
#   needs: docker.
set -euo pipefail
IMAGE=${1:?usage: no-keys-check.sh IMAGE}
work=$(mktemp -d)
cid=""
trap '[ -n "$cid" ] && docker rm -f "$cid" >/dev/null 2>&1; rm -rf "$work"' EXIT
cid=$(docker create "$IMAGE")
docker export "$cid" > "$work/fs.tar"
tar -tf "$work/fs.tar" > "$work/names"
found=0
say() { echo "no-keys: FOUND $1" >&2; found=1; }

# 1. File names. The keys folder of a running lamp (home/lamp/.config/lampos, a mount) must be empty in the image.
# A library's own `.env` example inside node_modules is not ours and holds no secret; every other name counts there too.
names='(^|/)(voice-keys\.toml|[^/]*\.credential|credentials?(\.(json|toml))?|\.netrc|\.npmrc|\.git-credentials|\.pypirc|id_(rsa|dsa|ecdsa|ed25519)|[^/]*\.(key|p12|pfx|jks))$|(^|/)\.ssh/|(^|/)\.docker/config\.json$|(^|/)home/lamp/\.config/lampos/.'
while IFS= read -r path; do say "a file: $path"; done < <(grep -E "$names" "$work/names" || true)
while IFS= read -r path; do say "a file: $path"; done < <(grep -E '(^|/)\.env(\.[^/]*)?$' "$work/names" | grep -v '/node_modules/' || true)

# 2. What the files say.
tokens='gh[pousr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{40}|sk-(proj|ant)-[A-Za-z0-9_-]{32}|AIza[0-9A-Za-z_-]{35}|AKIA[0-9A-Z]{16}'
text="$tokens|-----BEGIN [A-Z ]*PRIVATE KEY-----|sk-[A-Za-z0-9]{40}|xox[abp]-[0-9A-Za-z-]{20}"
mkdir "$work/fs"
folders=()
for folder in home root etc opt/lampos usr/local/lib/pai usr/local/lib/lampos usr/local/bin; do grep -qE "^$folder/" "$work/names" && folders+=("$folder"); done
[ ${#folders[@]} -gt 0 ] || { echo "no-keys: FAIL: none of the lamp's folders is in $IMAGE: nothing was checked" >&2; exit 1; }
tar -xf "$work/fs.tar" -C "$work/fs" "${folders[@]}"
while IFS= read -r path; do say "key-like text in: ${path#"$work/fs/"}"; done < <(grep -rlIE --exclude-dir=node_modules -e "$text" "$work/fs" || true)
if [ -d "$work/fs/usr/local/bin" ]; then
  while IFS= read -r path; do say "a token's shape in the program: ${path#"$work/fs/"}"; done < <(LC_ALL=C find "$work/fs/usr/local/bin" -type f \( -name 'pai*' -o -name 'lamp*' \) -exec grep -laE -e "$tokens" {} + || true)
fi

# 3. The image's own settings: an environment value or a build step that carries one.
while IFS= read -r name; do say "an environment variable of the image: $name"; done < <(docker image inspect "$IMAGE" --format '{{range .Config.Env}}{{println .}}{{end}}' | grep -E '^[^=]*(KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL)[^=]*=.' | sed 's/=.*//' || true)
if docker history --no-trunc --format '{{.CreatedBy}}' "$IMAGE" | grep -qE -e "$text"; then say "key-like text in the image's build history"; fi

[ "$found" = 0 ] || { echo "no-keys: FAIL: $IMAGE" >&2; exit 1; }
echo "no-keys: OK: $(wc -l < "$work/names" | tr -d ' ') files, no key, token or credential found"

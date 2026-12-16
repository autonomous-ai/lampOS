#!/usr/bin/env bash
# The commit the stable feed's build was made from, for the public virtual-lamp image: read from the signed manifest on the `lampos-stable` release and
# checked against that build's own tag. Prints `sequence=N`, `commit=SHA` and `ready=true|false` (false: that commit has no lite and full image to build).
#   needs: gh (GH_TOKEN with contents: read), python3. REPO=owner/name.
set -euo pipefail
repo=${REPO:?}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
gh release download lampos-stable --repo "$repo" --pattern lampos-manifest.json --dir "$work"
read -r sequence commit < <(python3 -I -c 'import base64, json, sys
manifest = json.loads(base64.b64decode(json.load(open(sys.argv[1]))["manifest"]))
print(int(manifest["sequence"]), manifest["commit"])' "$work/lampos-manifest.json")
[[ "$commit" =~ ^[0-9a-f]{40}$ ]] || { echo "the stable manifest's commit is not 40 hex digits" >&2; exit 1; }
tagged=$(gh api "repos/$repo/git/ref/tags/lampos-lamp-voice-$sequence" --jq .object.sha)
[ "$tagged" = "$commit" ] || { echo "the stable manifest says $commit, the tag of build $sequence says $tagged" >&2; exit 1; }
ready=false
# A promoted commit may predate the directory move. Use that tree's layout.
workspace=$(gh api "repos/$repo/git/trees/$commit" --jq '.tree[] | select(.type=="tree" and (.path=="os" or .path=="lampOS")) | .path')
[[ "$workspace" == os || "$workspace" == lampOS ]] || exit 1
gh api "repos/$repo/contents/$workspace/tools/virtual-lamp/Dockerfile?ref=$commit" -H 'Accept: application/vnd.github.raw' > "$work/Dockerfile"
if grep -q '^FROM common AS lite' "$work/Dockerfile" && grep -q '^FROM common AS full' "$work/Dockerfile"; then ready=true; fi
printf 'sequence=%s\ncommit=%s\nready=%s\n' "$sequence" "$commit" "$ready"

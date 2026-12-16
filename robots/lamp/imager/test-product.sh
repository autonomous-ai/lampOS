#!/bin/bash
# Exercise the imager's checks in a temporary tree without mounting a disk.
set -euo pipefail
source "$(dirname "$0")/lib/check_product.sh"
err() { echo "$*" >&2; exit 1; }
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
mkdir -p "$root"/{etc/pai/{body,setup},etc/lampOS/update,opt/pai/setup/current,opt/lampOS/update/current}
touch "$root"/etc/pai/setup/{serve,reset-plan}.json "$root/etc/lampOS/update/key.pub" \
      "$root/opt/pai/setup/current/pai-setup" "$root/opt/lampOS/update/current/lamp-update"
wants=$root/etc/systemd/system/multi-user.target.wants
mkdir -p "$wants"
for unit in pai-setup.service pai-setup-done.path lamp-update.service; do
  ln -s "../$unit" "$wants/$unit"
done
check_setup_files "$root"
check_no_sign_in "$root"
reject() {
  local message
  if message=$("$1" "$root" 2>&1); then err "accepted $2"; fi
  [[ $message == *"$2"* ]] || err "unexpected error $message"
}
for file in var/lib/pai-setup/done etc/pai/body/lamp.env; do
  mkdir -p "$root/$(dirname "$file")"
  touch "$root/$file"
  if (check_setup_files "$root") 2>/dev/null; then err "accepted $file"; fi
  rm "$root/$file"
done
for file in var/lib/{pai,lampos}-tasks/.harness/{auth,connections}; do
  mkdir -p "$root/$(dirname "$file")"
  touch "$root/$file"
  reject check_no_sign_in "/$file"
  rm "$root/$file"
done
rm "$root/opt/pai/setup/current/pai-setup"
reject check_setup_files /opt/pai/setup/current/pai-setup

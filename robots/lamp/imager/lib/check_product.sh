#!/bin/bash
# Image checks use the builder's err function. The updater keeps its own paths.
check_setup_files() {
  local root=$1 f unit
  for f in /etc/pai/setup/serve.json /etc/pai/setup/reset-plan.json /etc/lampOS/update/key.pub \
           /opt/pai/setup/current/pai-setup /opt/lampOS/update/current/lamp-update; do
    [ -e "${root}${f}" ] || err "missing after install: ${f}"
  done
  [ ! -e "${root}/var/lib/pai-setup/done" ] || err "setup's marker is there: the lamp would skip setup"
  [ ! -e "${root}/etc/pai/body/lamp.env" ] || err "a lamp.env is there: the body's poses are each lamp's own"
  for unit in pai-setup.service pai-setup-done.path lamp-update.service; do
    [ -L "${root}/etc/systemd/system/multi-user.target.wants/${unit}" ] || err "${unit} is not enabled"
  done
}

check_no_sign_in() {
  local root=$1 f
  # Installed, never signed in: nothing of a person's is on the image.
  for f in /var/lib/{pai,lampos}-tasks/.harness/{auth,connections}; do
    [ ! -e "${root}${f}" ] || err "a sign-in is on the image: ${f}"
  done
}

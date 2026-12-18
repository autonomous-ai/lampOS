#!/bin/bash
# DRY stub play-at.sh (#9784): plays nothing; logs the speaker and the clip it was handed.
[[ -f ${1:-} ]] || { echo "play-at: no such clip: ${1:-}" >&2; exit 2; }
echo "play-at ${PAI_SPEAKER:-${LAMP_SPEAKER:-}} $1" >>"${DRY_WORLD_DIR:?}/play-at.log"
[[ -e ${DRY_WORLD_DIR}/play-fail ]] && { echo "play-at: afplay failed (DRY)" >&2; exit 1; }

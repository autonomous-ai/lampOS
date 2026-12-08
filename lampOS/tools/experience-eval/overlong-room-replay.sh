#!/bin/sh
set -eu
# Render only. Keep the same two WAVs for both legs of the #9828 lamp check.
work=$(mktemp -d "${TMPDIR:-/tmp}/lamp-overlong-room.XXXXXXXX")
cd "$work"
echo "Replay directory: $work"
say -v Samantha -r 185 -o first.aiff 'The meeting began after breakfast. We compared notes about the market and the price of fresh fruit. Several shops had changed their hours since our visit. The oranges by the window were still green.'
say -v Daniel -r 196 -o second.aiff 'On Tuesday the group walked along the river. Everyone agreed that the path was easier in the morning. The clouds cleared above the bridge as the last boat passed. We wrote down the distance before lunch.'
say -v Karen -r 180 -o third.aiff 'We discussed the morning train and the route beside the river. Most of the passengers brought a book or a newspaper. The station opened early and it stayed busy throughout the day.'
ffmpeg -nostdin -hide_banner -loglevel error -y \
  -stream_loop -1 -i first.aiff -stream_loop -1 -i second.aiff -stream_loop -1 -i third.aiff \
  -filter_complex '[0:a]volume=0.57[a];[1:a]volume=0.40,adelay=375:all=1[b];[2:a]volume=0.44,adelay=160:all=1[c];[a][b][c]amix=inputs=3:normalize=0,alimiter=limit=0.85' \
  -t 123 -ac 1 -ar 16000 room.wav
say -v Samantha -r 165 -o call.aiff 'Hey Lamp, what is two plus three?'
ffmpeg -nostdin -hide_banner -loglevel error -y -i call.aiff -ac 1 -ar 16000 call.wav
shasum -a 256 room.wav call.wav

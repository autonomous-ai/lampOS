# Record and share a clip

Show people what your simulated robot learned. Mirror makes an MP4 on your
computer with the room, the robot and any available camera and audio feeds.
Press Record to start a clip. Playing a Moment also captures that run.
You decide whether to save or share the result.

## Before you start

Run `pai sim` and open [Mirror](tutorials/cli/08-mirror.md) in your browser.
Recording is unavailable in the physical robot view. Use Chrome, Edge or Safari on `localhost` or HTTPS.

## Record

1. Press **● Record** at the top right, beside the speaker icon, or press **R**. It turns into a red **■ Stop 0:00** that
   counts up.
2. Make your robot do its trick. Press **T** to hide the panes and **F** for
   full screen if you want a clean picture. The recording keeps going.
3. Press **■ Stop** or **R** again. Recording stops by itself after one minute.

The clip panel opens and plays your clip in a loop. A title card shows your
robot's name and skin. What the robot hears and says appears as captions,
with a small PhysicalAI mark in the corner.

## Trim, then share or save

- Choose the shape at the top right: **16:9** for X and YouTube, or **9:16**
  for phones. The vertical clip keeps the whole picture sharp in the middle,
  with your robot's name above and the captions below.
- Drag the two handles under the picture to cut the start and the end.
  With the keyboard, focus a handle and use the arrow keys (Shift for 2 s).
- **Share…** opens your computer's share sheet with the video attached:
  X, Messages, AirDrop, Mail and the rest. Where a browser can't share files,
  Mirror saves the video and opens a ready X post. Attach the video you just
  saved.
- **Save** puts the MP4 in your Downloads folder.
- **Discard** throws the clip away; **Undo** brings it back for a few seconds.
  After you save or share, it says **Done**.

In Live, use the camera and microphone icons to turn off either input before
recording. The speaker icon is available in every room.

## Clip a moment's run

Moments don't need the Record button. While a moment plays, Mirror captures
its whole run. At the end, press **🎬 Clip** on the result card or **🎬 Clip this run?**
to open the clip panel with that run selected and its score on the title card, for example
"Focus timer ✓ 3/3".

## If something is off

- **● Record is dim:** the robot is not connected yet, or this browser lacks
  WebCodecs H.264. Hover over the button to see which.
- **The clip is silent:** this browser can't encode AAC sound, or the
  microphone and speaker icons were off.
- **Share… only saved the file:** your browser can't share files. Attach the
  saved video to the X post that opened.

# Kit test media on the CDN

A kit's generated media (TTS clips, synthetic test images) is made once and
kept on our CDN by sha256. Every builder pushes and fetches it the same way,
with `lampOS/tools/test-assets.sh`. A clip made with ElevenLabs costs money
each time it is made, and one Mac alone held 8.3 GB of such clips; a kit that
fetches by manifest plays the same bytes on every machine and pays nothing.

## What goes there, and what never does

The bucket is served publicly at `https://cdn.autonomous.ai/lampos/test-assets/`:
anyone with a URL can read a file. So only **machine-generated clips and
synthetic test images** go there.

Never: a recording from a lamp's microphone or of a room, a frame from a lamp's
camera or the Mac's, anything that may hold a real person's voice or face, a
run's output (`out-*/`, `dry-out*/`), a journal, a capture. The script skips
whole path components, starting with the chosen directory itself: `out`,
`out-*`, `*-out`, and names beginning with `rec`, `mic`, `capture`, `journal`,
`dry-out`, `frames`, `faces`, `cam`, `sight`, `chrome` or `profile`.
For example, `out/image.png`, `nested/faces/image.png`, and a selected `faces/`
directory are excluded. Ancestors above the chosen directory are not part of
this filter. A name is not proof: read the list before using `--yes`.

## Layout

    gs://s3-autonomous-upgrade-3/lampos/test-assets/        (bucket)
    https://cdn.autonomous.ai/lampos/test-assets/           (public CDN)
      <owner>/<YYYYMMDD>/manifest.sha256
      <owner>/<YYYYMMDD>/<path relative to the pushed dir>

A manifest line is `<sha256>  <path>` (`shasum -a 256` output). Files are
uploaded with `gsutil cp -n`, so nothing already there is overwritten.

## Push

    lampOS/tools/test-assets.sh push       ~/lamp-rows/<you>/kit-1234 <you>   # prints the list
    lampOS/tools/test-assets.sh push --yes ~/lamp-rows/<you>/kit-1234 <you>   # uploads it

It takes wav, mp3, m4a, aiff, flac, ogg, png, jpg, jpeg and webp, needs
`gsutil` signed in (`gcloud auth login`) for `--yes`, and prints the
manifest's CDN URL. `--dry` prints the list and exits 0.

## Fetch

    lampOS/tools/test-assets.sh fetch <manifest-url> <dest-dir>

Fetch needs Python 3 and curl. Use a physical destination path without `..`: none of its
folders or selected file leaves may be symlinks (including aliases such as
macOS `/tmp`; use `/private/tmp`). It checks every selected manifest entry
before writing: a lowercase 64-hex sha256, a relative path without `..`, and
regular destination files in real directories.

A file with the right sha256 is kept. Otherwise curl writes into an exclusive
0600 temporary file in its destination directory. Fetch verifies its sha256
and then renames it onto the destination. A failed download or hash check
removes that temporary file and preserves the existing destination file.
Directory handles and no-follow opens keep writes tied to the checked
folders. Files successfully fetched earlier in a batch remain if a later
download fails.

`--limit N` selects only the first N lines; `--base URL` downloads from another
directory, and a local manifest file needs it.

Offline checks (synthetic bytes and stubbed curl/gsutil; no network or uploads):

    python3 lampOS/tools/test_test_assets.py

## In a kit

A kit references its media by the manifest URL and each file's sha256, fetches
them before the lock, and fails on a mismatch. It never regenerates a TTS clip
that a manifest already has; a new clip is made once and pushed.

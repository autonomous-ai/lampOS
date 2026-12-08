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
paths that look like these (`out-`, `/out/`, `-out/`, `rec`, `mic`,
`capture`, `journal`, `dry-out`, `frames`, `faces`, `cam`, `sight`, `chrome`,
`profile`), but a name is not proof: push uploads nothing until it is re-run
with `--yes`, so read the list it prints first.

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

A file already in `<dest-dir>` with the right sha256 is kept; any other is
downloaded from the manifest's own directory and checked. A sha256 mismatch
fails the fetch. Before writing anything it refuses the whole manifest if a
line's sha256 is not 64 hex characters or its path is absolute or has a `..`
segment, so no file lands outside `<dest-dir>`. `--limit N` takes only the first N lines; `--base URL`
downloads from another directory, and a local manifest file needs it.

## In a kit

A kit references its media by the manifest URL and each file's sha256, fetches
them before the lock, and fails on a mismatch. It never regenerates a TTS clip
that a manifest already has; a new clip is made once and pushed.

# Phonon in the virtual lamp: the real-model run (10 Dec 2026)

x86_64 Linux server, no key, no cloud. `lamp-phonon` and the virtual-lamp image (`tools/virtual-lamp/Dockerfile`) built from this branch, run with `LAMP_PHONON=on`.

| File | What it holds | How it was made |
|---|---|---|
| `direct-run.txt` | first-run fetch from an empty state dir (time, size and SHA-256 of each file against `lamp_msgs::phonon`), and three tries each of a short and a longer line straight on the socket (first sound, real-time factor, RSS) | `e2e.py WORKDIR RELEASE_DIR crates/msgs/src/phonon.rs` |
| `container-run.txt` | in the container: the stand-in voice says a short and a longer line, and the page's audio socket receives them (blocks, seconds of non-silent speech, first sound after the ask); `lamp-phonon` RSS and peak; the container's whole memory | `docker exec NAME python3 - < container_check.py` |
| `container-phonon.log` | `lamp-phonon`'s own log of the container's first start (model fetched and kept in 31509 ms, loaded and warm); no host path or name in it | the file the entrypoint writes |
| `default-off.txt` | with `LAMP_PHONON` unset: no `lamp-phonon` process, no Phonon line in the container log | `docker run` without the switch |
| `environment.txt` | Docker version, image size | |

The time to first sound is from the ask on the say socket (container) or the request on the Phonon socket (direct) to the first non-silent block. The peak is `VmHWM` of the `lamp-phonon` process; the lamp's `MemoryMax` is 600M = 614,400 kB. The server is faster than the lamp's Arm board, so these figures are not the lamp's.

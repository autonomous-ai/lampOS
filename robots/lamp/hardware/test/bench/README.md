# Bench launchers (hw-first)

Mac-side scripts for the 200-lamp factory round (#1700). They find the kit in
`../tools` and `~/.factory-lamp/kit`. Call them from bash (zsh does not split `$O`).

- `autolamp.sh` — hands-free round: scans 192.168.111.0/24 every minute; new lamps get
  factory env, today's PASS lamps get burn-in (recorded + API) then reset and power off;
  failures are reported and retried after a power-cycle. A burn-in already on record skips
  the burn only when it passed or failed on heat alone (`remote/info.sh` judges it from
  `BURN_IN` and `BURN_IN_DETAIL`); any other failed or unreadable one is reported and left on. `autolamp.sh run ID IP` runs one
  lamp now. State and events in `~/.factory-lamp/auto` (`ID.calibrate` forces calibration).
- `fenv.sh ID IP` / `frun.sh` — factory env, watched to PASS/FAIL (LAMP_VOLUME 70). `frun.sh` clears the old
  `factory-run.status` before the launch and fails when the run did not start, so a PASS read after it is this run's;
  `full.sh` finishes only then
- `burn.sh ID IP` — burn-in --quick, watched to its verdict; it fails, reading no result, when the run has not ended
  within the watch
- `finish.sh ID IP` — burn-in, recorded, then `rst.sh`; it goes on only on a pass or a heat-only failure, judged as
  `remote/burnrec.sh` judges it (thermal FAIL, storage PASS, memory PASS or STOPPED, 0 mismatches), with USB 4/4 and a
  measured peak; anything else (an INCOMPLETE soak too) leaves the lamp on
- `rst.sh ID IP` — SEN63C gate (`sengate.sh`, every reset), factory reset, then `rstoff.sh` checks it over the hotspot via opidev1 and
  powers off; `rst-ship.sh` does the same for a lamp with the lead's SHIP_VERDICT
- `rst-park.sh ID IP` — the lead's "reset and turn it off" for a lamp whose record is not PASS:
  SEN63C recorded, a RESET_OFF note, reset, power off (`rstoff-park.sh`, `park/`); no ship verdict
- every reset goes through `reset-lamp.sh ID IP MODE` (`remote/reset.sh` on the lamp): the right host, the record
  (`pass`, `ship` or `any`), the path unit and every PhysicalAI service stopped first, and the reset unit's launch checked;
  if one fails, nothing is reset. `finish.sh`, `env50off.sh`, `skipoff.sh` and `rec-off.sh` reset through `rst.sh`
  (the SEN63C gate)
- `camhot.sh ID` — over the lamp's hotspot (opidev1): camera on USB, video node, one frame to `cam/`
- `offhot.sh ID` — over the lamp's hotspot (opidev1): power it off
- servo tools: `srvstat.py`, `readrate.py`, `offs.py`, `nudge.py`, `handread.py`,
  `foldoff.py`, `torqueoff.py`; pads: `padwatch.py`
- `sshpass` + `askpass.sh` — stand-in for Macs without sshpass (`PATH=$PWD:$PATH`)

The Device Tests key stays in `~/.factory-lamp/device-tests.key`; never put it here.

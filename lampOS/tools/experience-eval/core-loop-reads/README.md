# Core Loop run helpers

`core10141.zsh` pins the A/B kit, artifact and private Mac 2 paths for the
booked #9697 slot. `preflight` checks the card; `detach-drill` starts the
put-back drill and `detach` starts the two-pair run. `drill` and `live` are
aliases for those detached launches. `_drill` and `_live` are internal child
entry points. Each launch uses `nohup` and a separate process session and
writes `runner-<mode>-<time>.log` in the kit home. A launch line reports the
PID and log; completion requires the kit's final result and put-back checks.

The wrapper records its absolute path before changing directory and writes
the current, reviewed kit hash to its approval file at each entry. The
reviewed kit's lamp-side timer checks the heartbeat every minute, starts
put-back when it is 900 seconds old or the hard deadline arrives, and stops
after put-back. Timer scheduling and restoration add time beyond the stale
threshold; a real drill measures the complete interval.

Run `python3 test_core10141_runner.py` from this directory to exercise all
four public launch commands using local stand-ins. It checks a relative
launch path, a separate process session, mode selection and an older approval
file. `zsh -n core10141.zsh` checks shell syntax. These checks use no lamp;
the real put-back drill and booked device run remain separate.

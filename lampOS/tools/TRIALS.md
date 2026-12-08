# Trial copies and offline tests

`trials.sh nudges` copies the current `rest-your-eyes` skill and shortens its
30-minute presence trigger to 30 seconds in that trial copy. The 45-minute
cooldown, 10-second own-speech wait and 5-second conversation wait stay intact.
The product skill is unchanged; the runner's existing set-aside and put-back
path restores the original directory after the trial.

`bash lampOS/tools/trials-test.sh` checks every row with generated service,
process, journal, bus and memory fixtures in temporary directories. It includes
the copied nudge duration and preserved waits. These host tests do not qualify
physical behavior or authorize a lamp run.

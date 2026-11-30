# Reset-plan capacity prerequisite for #9115

The reset reader accepts 1–65 explicitly listed wipe paths, up from 64.
The reader-only prerequisite keeps the product plan at the same 64 paths;
the dependent scorecard change adds the 65th only after this reader ships.
No directory is added, widened or removed by the prerequisite itself.
Protected paths, plain-path validation, stop-before-wipe ordering and the
reset journal are unchanged.

The nightly scorecard needs a separate state directory, which would make the
product plan contain 65 paths. Ship this reader change before that later plan
change so a lamp one build behind can still read the next plan. The new reader
also accepts the previous plan. A reader from before this prerequisite refuses
the larger plan before starting reset; it must not be paired with that plan.

The focused tests cover both bounds, the old 64-path size, the new 65-path
size, and protected/journal/parent-traversal refusals in the extra slot:

```sh
cargo test -q -p lamp-setup --lib reset::capacity_tests
```

These tests only parse synthetic plans. They do not stop a service, wipe a real
path or access a lamp. Installation and the new scorecard path belong to the
dependent scorecard change.

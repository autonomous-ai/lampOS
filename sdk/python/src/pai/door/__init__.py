"""The robot's paired control door, for `pai pair`, `pai app push|list|remove` and `pai skill push|list|remove`.

These modules are the SDK's (os/crates/tasks/script-helper/src/lampos) with only what those commands use: the same
key and pairings (~/.config/lampos, so a robot paired with `lamp pair` is paired for pai and the other way round),
the same frames and the same words. tests/test_door.py runs both command lines against the SDK's fake door and
compares what they print.
"""

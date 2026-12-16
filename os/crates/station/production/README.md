# Production test matrices

`os/crates/station/production/` contains the versioned test definitions for
the factory station. [The station reader](../src/matrix.rs) embeds both
[version 0](matrix-v0.toml) and the [approved pilot matrix](matrix-v1.toml)
at compile time. Reports identify the matrix used for a run. Preserve past
versions so their results remain interpretable.

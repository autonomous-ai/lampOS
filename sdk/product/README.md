# Product lifecycle hooks

The existing updater crate includes lifecycle.rs as its developer module.
Setup and update already share its lock and durable file helpers, so this
adds no runtime service, SDK or provider dependency. The implementation and
its tests live here in `sdk/product/`; the host crates contain only product hooks.

See [the lifecycle contract](../../os/docs/developer-kit-product.md) and
[its Vietnamese version](../../os/docs/vi/developer-kit-product_vi.md). Bridge
and Mirror are owned separately; product wiring names lamp-bridge and does
not depend on their source directory.

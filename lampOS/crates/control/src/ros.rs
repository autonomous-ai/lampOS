//! The ROS-style layer's door side: the Foxglove frames a connection speaks
//! after `hello` and the `ros` op (docs/ros-door.md). Copied from the
//! developer kit's bridge (`dev/bridge/src/wire.rs`) with its tests; the
//! bridge's open accept and its `Origin` check are not copied: no frame is
//! read here before the pairing proof.
pub mod allow;
pub mod channels;
pub mod feeds;
pub mod publish;
pub mod rules;
pub mod services;
pub mod session;
pub mod shared;
pub mod wire;
pub mod writer;

//! The updater and existing service units still expect this executable.
//! A successful exit keeps the service inactive without triggering a restart.
fn main() {
    eprintln!("lamp-play: off, nothing listening");
}

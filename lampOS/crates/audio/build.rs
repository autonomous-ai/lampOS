fn main() {
    println!("cargo:rerun-if-changed=src/link_clock.c");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        cc::Build::new()
            .file("src/link_clock.c")
            .compile("lamp_capture_clock");
    }
}

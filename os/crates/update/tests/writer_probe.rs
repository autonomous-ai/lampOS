//! The bounded reader must examine lamp-update itself. The library test
//! executable also carries all the fixtures and can exceed the writer limit.
use pai_update::{fixed_copy, manifest::sha256_hex};
use std::{fs, path::Path};

#[test]
fn own_answer_names_the_running_file() {
    let exe = Path::new(env!("CARGO_BIN_EXE_lamp-update"));
    let bytes = fs::read(exe).unwrap();
    assert!(bytes.len() as u64 <= fixed_copy::MOST_BYTES);
    let digest = sha256_hex(&bytes);
    let expected = format!("lamp-update writer-probe 1 {digest}");
    assert_eq!(fixed_copy::answer(&digest), expected);
    assert_eq!(fixed_copy::run_probe(exe).unwrap(), format!("{expected}\n"));
}

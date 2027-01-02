//! What must not get into a release.

use std::path::Path;
use std::process::Command;

fn check(script: &str, program: &Path) -> Option<i32> {
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts");
    let mut bash = Command::new("bash");
    let ended = bash.arg(scripts.join(script)).arg(program).output();
    ended.unwrap().status.code()
}

#[test]
fn a_program_with_the_gate_for_tests_is_refused() {
    let check = |program: &Path| check("check-keychain.sh", program);
    // Built beside this test, with the features the tests are built with.
    assert_eq!(check(env!("CARGO_BIN_EXE_akasha").as_ref()), Some(1));
    assert_eq!(check("/bin/sh".as_ref()), Some(0));
    assert_ne!(check("/nonexistent".as_ref()), Some(0));
}

#[test]
fn a_program_with_pages_that_are_not_finished_is_refused() {
    let check = |program: &Path| check("check-pages.sh", program);
    let refused = i32::from(cfg!(feature = "new-pages"));
    assert_eq!(check(env!("CARGO_BIN_EXE_akasha").as_ref()), Some(refused));
    assert_eq!(check("/bin/sh".as_ref()), Some(0));
    assert_ne!(check("/nonexistent".as_ref()), Some(0));
}

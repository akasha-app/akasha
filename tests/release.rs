//! What must not get into a release.

use std::path::Path;
use std::process::Command;

#[test]
fn a_program_with_the_gate_for_tests_is_refused() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/check-keychain.sh");
    let check = |program: &Path| {
        let mut bash = Command::new("bash");
        let ended = bash.arg(&script).arg(program).output().unwrap();
        ended.status.code()
    };
    // Built beside this test, with the features the tests are built with.
    assert_eq!(check(env!("CARGO_BIN_EXE_akasha").as_ref()), Some(1));
    assert_eq!(check("/bin/sh".as_ref()), Some(0));
    assert_ne!(check("/nonexistent".as_ref()), Some(0));
}

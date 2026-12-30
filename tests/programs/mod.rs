//! Programs a test puts in place to be started.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// Never by writing the file here: a child another test starts meanwhile holds
/// it open for writing until it runs its own program, and Linux refuses to
/// start a program that is open so.
pub fn put(program: &Path, mut content: impl Read) {
    let mut writes = Command::new("/bin/sh")
        .args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"])
        .arg(program)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    std::io::copy(&mut content, &mut writes.stdin.take().unwrap()).unwrap();
    assert!(writes.wait().unwrap().success());
}

//! `akasha erase` as a program, with the components it finds on `PATH`.

use serde_json::{Value, json};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

const AKASHA: &str = env!("CARGO_BIN_EXE_akasha");

/// A Cortex that holds the memory `c7` and forgets it once it is erased.
const CORTEX: &str = r#"#!/bin/sh
[ "$1" = erase ] || exit 2
input=$(cat)
gone="$AKASHA_DIR/cortex-erased"
case "$input" in
  *'"find"'*) [ -e "$gone" ] && echo '{"version":"b","items":[]}' || echo '{"version":"a","items":[{"id":"c7","current":true}]}' ;;
  *'["c7"]'*) : > "$gone"; echo '{"version":"b"}' ;;
  *) echo '{"error":{"code":"missing_entry","message":"x"}}'; exit 1 ;;
esac
"#;

/// An Archive is there, which erases no text.
const ARCHIVE: &str = "#!/bin/sh\nexit 2\n";

fn install(bin: &Path, name: &str, script: &str) {
    let program = bin.join(name);
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn erase(dir: &Path, request: &Value) -> Value {
    let mut child = Command::new(AKASHA)
        .arg("erase")
        .env("AKASHA_DIR", dir.join("data"))
        .env("HOME", dir.join("home"))
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", dir.join("bin").display()),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(request.to_string().as_bytes()).unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn erase_has_the_components_beside_akasha_find_and_erase_the_text() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    for folder in ["bin", "home", "data"] {
        std::fs::create_dir(dir.join(folder)).unwrap();
    }
    install(&dir.join("bin"), "akasha-cortex", CORTEX);
    install(&dir.join("bin"), "akasha-archive", ARCHIVE);

    let found = erase(dir, &json!({ "find": "the code is 9999" }));
    let unreached = json!({ "archive": "unsupported" });
    let expected = json!({ "items": [{ "id": "cortex:c7" }], "unreached": unreached });
    assert_eq!(found, expected);

    let gone = erase(dir, &json!({ "ids": ["cortex:c7"] }));
    let expected = json!({ "erased": ["cortex:c7"], "unknown": [] });
    assert_eq!(gone, expected);

    let again = erase(dir, &json!({ "find": "the code is 9999" }));
    assert_eq!(again, json!({ "items": [], "unreached": unreached }));
}

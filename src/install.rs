//! What the prefilter runs on, fetched for the person: an official build of
//! llama-server and the d1-2B model. Each download is pinned by its checksum,
//! and one that differs is refused rather than run.

use crate::error::{Error, Result};
use crate::places::{Places, make_private};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The build of llama.cpp d1-2B was measured with. Newer builds are not taken
/// on trust: each changes what answers.
const BUILD: &str = "b13559";
const RELEASES: &str = "https://github.com/ggml-org/llama.cpp/releases/download";
/// The operating system and processor Rust names, the name of the release
/// built for them, and its checksum. Other releases need a GPU library or a
/// processor few have; whoever has one starts their own server.
const BUILDS: [(&str, &str, &str, &str); 3] = [
    (
        "macos",
        "aarch64",
        "macos-arm64",
        "59fdff6b7407771bbeb3cfe7122fcb908193905ff8b2046467a87391c9f19d44",
    ),
    (
        "linux",
        "x86_64",
        "ubuntu-x64",
        "d631ae492143ce7c059d2625c33a729a91aa22a75b2c14392dee2ccea6b79ecb",
    ),
    (
        "linux",
        "aarch64",
        "ubuntu-arm64",
        "26f4b72cd67496696aa20777aa7920829bc33f42b44e5841a2d013d00f2e9500",
    ),
];

const MODEL_SOURCE: &str =
    "https://huggingface.co/LiquidAI/d1-2B-GGUF/resolve/929bede74eacc1f46df9785207e979717818c639";
/// Q8_0 is what was measured; the smaller quantizations were not.
const MODEL_FILE: &str = "d1-2B-Q8_0.gguf";
const MODEL_SHA256: &str = "21ae6d9eb6cbb9f5817786b95f3b08f9ea307abef91acc7726ce852c4d7fa687";
const LICENSE: &str = "https://huggingface.co/LiquidAI/d1-2B-GGUF/blob/929bede74eacc1f46df9785207e979717818c639/LICENSE";
/// The name `triage.prefilter.model` gives, when the server is told it.
pub const MODEL_ALIAS: &str = "d1-2B";

/// Writes what is at an address into the file.
type Fetch<'a> = &'a mut dyn FnMut(&str, &mut File) -> std::io::Result<()>;

/// Something to download, and the checksum it must have.
struct Download {
    url: String,
    name: String,
    sha256: String,
}

/// Fetches the build of llama-server for this computer.
pub fn llama_server(places: &Places) -> Result<Value> {
    let build = build_for(std::env::consts::OS, std::env::consts::ARCH).ok_or(Error::Install(
        "there is no build of llama-server for this computer",
    ))?;
    let top = format!("llama-{BUILD}");
    let program = unpack(&folder(places)?, &build, &top, &mut fetch)?;
    Ok(json!({ "program": program, "build": BUILD }))
}

/// Fetches d1-2B, once its license is accepted.
pub fn model(places: &Places, accepted: bool) -> Result<Value> {
    let model = model_for(accepted, &folder(places)?, &mut fetch)?;
    Ok(json!({ "model": model, "alias": MODEL_ALIAS }))
}

fn folder(places: &Places) -> Result<PathBuf> {
    let folder = places.local().join("prefilter");
    make_private(&folder)?;
    Ok(folder)
}

fn fetch(url: &str, file: &mut File) -> std::io::Result<()> {
    let agent = ureq::Agent::config_builder().https_only(true).build();
    let mut response = ureq::Agent::new_with_config(agent)
        .get(url)
        .call()
        .map_err(std::io::Error::other)?;
    std::io::copy(&mut response.body_mut().as_reader(), file)?;
    Ok(())
}

fn digest(file: &mut File) -> Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        match file.read(&mut buffer)? {
            0 => break,
            n => hasher.update(&buffer[..n]),
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Places the download in `dir` under its name, unless it is there already.
fn place(dir: &Path, download: &Download, fetch: Fetch) -> Result<PathBuf> {
    let path = dir.join(&download.name);
    if let Ok(mut there) = File::open(&path)
        && digest(&mut there)? == download.sha256
    {
        return Ok(path);
    }
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    fetch(&download.url, staged.as_file_mut())
        .map_err(|_| Error::Install("the download failed"))?;
    staged.as_file_mut().seek(SeekFrom::Start(0))?;
    if digest(staged.as_file_mut())? != download.sha256 {
        return Err(Error::Install("the download does not match its checksum"));
    }
    staged.persist(&path).map_err(|error| error.error)?;
    Ok(path)
}

/// Unpacks the build of llama.cpp in `dir`, unless it is there already, and
/// gives the path of its llama-server. The archive holds everything below
/// `top`.
fn unpack(dir: &Path, download: &Download, top: &str, fetch: Fetch) -> Result<PathBuf> {
    let unpacked = dir.join(top);
    let program = unpacked.join("llama-server");
    if program.is_file() {
        return Ok(program);
    }
    let stage = tempfile::tempdir_in(dir)?;
    let archive = place(stage.path(), download, fetch)?;
    // The checksum was compared first, so tar reads only the release itself.
    let unpacked_in = std::process::Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(stage.path())
        .status()?;
    let staged = stage.path().join(top);
    if !unpacked_in.success() || !staged.join("llama-server").is_file() {
        return Err(Error::Install("the archive does not hold llama-server"));
    }
    std::fs::rename(staged, &unpacked)?;
    Ok(program)
}

fn build_for(os: &str, arch: &str) -> Option<Download> {
    let (_, _, target, sha256) = BUILDS.iter().find(|(o, a, _, _)| *o == os && *a == arch)?;
    let name = format!("llama-{BUILD}-bin-{target}.tar.gz");
    Some(Download {
        url: format!("{RELEASES}/{BUILD}/{name}"),
        name,
        sha256: (*sha256).into(),
    })
}

fn model_for(accepted: bool, dir: &Path, fetch: Fetch) -> Result<PathBuf> {
    if !accepted {
        return Err(Error::LicenseNotAccepted(LICENSE));
    }
    let model = Download {
        url: format!("{MODEL_SOURCE}/{MODEL_FILE}"),
        name: MODEL_FILE.into(),
        sha256: MODEL_SHA256.into(),
    };
    place(dir, &model, fetch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::Write;

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn download(bytes: &[u8]) -> Download {
        Download {
            url: "https://files.example/thing.bin".into(),
            name: "thing.bin".into(),
            sha256: hex(bytes),
        }
    }

    /// A fetch that writes `bytes` and counts how often it was asked.
    fn serving(
        bytes: Vec<u8>,
        asked: &mut Vec<String>,
    ) -> impl FnMut(&str, &mut File) -> std::io::Result<()> {
        move |url, file| {
            asked.push(url.into());
            file.write_all(&bytes)
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_download_with_its_checksum_is_placed_under_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let mut asked = Vec::new();

        let path = place(
            dir.path(),
            &download(b"weights"),
            &mut serving(b"weights".to_vec(), &mut asked),
        )
        .unwrap();

        assert_eq!(path, dir.path().join("thing.bin"));
        assert_eq!(std::fs::read(&path).unwrap(), b"weights");
        assert_eq!(asked, ["https://files.example/thing.bin"]);
    }

    #[test]
    fn a_download_that_differs_from_its_checksum_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let mut asked = Vec::new();

        let placed = place(
            dir.path(),
            &download(b"weights"),
            &mut serving(b"tampered".to_vec(), &mut asked),
        );

        assert!(matches!(placed, Err(Error::Install(_))), "{placed:?}");
        assert!(names(dir.path()).is_empty(), "{:?}", names(dir.path()));
    }

    #[test]
    fn what_is_there_with_its_checksum_is_not_fetched_again() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("thing.bin"), b"weights").unwrap();
        let mut asked = Vec::new();

        place(
            dir.path(),
            &download(b"weights"),
            &mut serving(b"weights".to_vec(), &mut asked),
        )
        .unwrap();

        assert!(asked.is_empty());
    }

    #[test]
    fn what_is_there_but_altered_is_fetched_anew() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("thing.bin"), b"half a download").unwrap();
        let mut asked = Vec::new();

        let path = place(
            dir.path(),
            &download(b"weights"),
            &mut serving(b"weights".to_vec(), &mut asked),
        )
        .unwrap();

        assert_eq!(std::fs::read(path).unwrap(), b"weights");
        assert_eq!(asked.len(), 1);
    }

    #[test]
    fn llama_server_is_fetched_for_apple_silicon_and_for_linux_alone() {
        let target = |os, arch| build_for(os, arch).map(|build| build.name);
        assert_eq!(
            target("macos", "aarch64").as_deref(),
            Some("llama-b13559-bin-macos-arm64.tar.gz")
        );
        assert_eq!(
            target("linux", "x86_64").as_deref(),
            Some("llama-b13559-bin-ubuntu-x64.tar.gz")
        );
        assert_eq!(
            target("linux", "aarch64").as_deref(),
            Some("llama-b13559-bin-ubuntu-arm64.tar.gz")
        );
        assert_eq!(target("macos", "x86_64"), None);
        assert_eq!(target("windows", "x86_64"), None);
        let build = build_for("macos", "aarch64").unwrap();
        assert_eq!(
            build.url,
            "https://github.com/ggml-org/llama.cpp/releases/download/b13559/llama-b13559-bin-macos-arm64.tar.gz"
        );
        assert_eq!(build.sha256.len(), 64);
    }

    /// A gzipped tar with `top/llama-server`, as the releases are laid out.
    fn archive(top: &str) -> Vec<u8> {
        let source = tempfile::tempdir().unwrap();
        std::fs::create_dir(source.path().join(top)).unwrap();
        std::fs::write(
            source.path().join(top).join("llama-server"),
            "#!/bin/sh\necho serving\n",
        )
        .unwrap();
        let program = source.path().join(top).join("llama-server");
        std::fs::set_permissions(
            &program,
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        let out = source.path().join("out.tar.gz");
        let made = std::process::Command::new("tar")
            .arg("-czf")
            .arg(&out)
            .arg("-C")
            .arg(source.path())
            .arg(top)
            .status()
            .unwrap();
        assert!(made.success());
        std::fs::read(out).unwrap()
    }

    #[test]
    fn the_build_is_unpacked_once_and_its_archive_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = archive("llama-b1");
        let build = Download {
            url: "https://files.example/llama-b1.tar.gz".into(),
            name: "llama-b1.tar.gz".into(),
            sha256: hex(&bytes),
        };
        let mut asked = Vec::new();

        let program = unpack(
            dir.path(),
            &build,
            "llama-b1",
            &mut serving(bytes.clone(), &mut asked),
        )
        .unwrap();
        let again = unpack(
            dir.path(),
            &build,
            "llama-b1",
            &mut serving(bytes, &mut asked),
        )
        .unwrap();

        assert_eq!(program, again);
        assert!(program.starts_with(dir.path()) && program.ends_with("llama-b1/llama-server"));
        let ran = std::process::Command::new(&program).output().unwrap();
        assert_eq!(ran.stdout, b"serving\n");
        assert_eq!(asked.len(), 1);
        assert_eq!(names(dir.path()), ["llama-b1"]);
    }

    #[test]
    fn an_archive_that_differs_from_its_checksum_is_not_unpacked() {
        let dir = tempfile::tempdir().unwrap();
        let build = Download {
            url: "https://files.example/llama-b1.tar.gz".into(),
            name: "llama-b1.tar.gz".into(),
            sha256: hex(b"the real archive"),
        };
        let mut asked = Vec::new();

        let unpacked = unpack(
            dir.path(),
            &build,
            "llama-b1",
            &mut serving(archive("llama-b1"), &mut asked),
        );

        assert!(matches!(unpacked, Err(Error::Install(_))), "{unpacked:?}");
        assert!(names(dir.path()).is_empty(), "{:?}", names(dir.path()));
    }

    #[test]
    fn the_model_is_not_fetched_before_its_license_is_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let mut asked = Vec::new();

        let refused = model_for(false, dir.path(), &mut serving(Vec::new(), &mut asked));

        let Err(error @ Error::LicenseNotAccepted(_)) = refused else {
            panic!("{refused:?}");
        };
        let message = error.to_string();
        assert!(
            message.contains("LFM Open License") && message.contains("--accept-license"),
            "{message}"
        );
        assert!(
            message.contains("https://huggingface.co/LiquidAI/d1-2B-GGUF/"),
            "{message}"
        );
        assert!(asked.is_empty());
    }
}

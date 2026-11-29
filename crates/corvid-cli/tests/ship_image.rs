//! B43 SH-1e: `corvid ship --image-only` against a stand-in container
//! tool that records its arguments and writes an image ID, as `docker
//! build --iidfile` does. Nothing is pushed. Unix-only: the stand-in is
//! a shell script.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const APP: &str = "traces: none\n\nserver shop:\n    route GET \"/count\" -> json Int:\n        return 1\n";
const SEED_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const IMAGE_ID: &str = "sha256:4f1c2a9d0b7e6f5a4c3b2a1908f7e6d5c4b3a29180f7e6d5c4b3a29180f7e6d5";

struct Fixture {
    _dir: tempfile::TempDir,
    app: PathBuf,
    tool: PathBuf,
    log: PathBuf,
}

/// A stand-in `docker`: its arguments go to `calls.log`, and it writes
/// `IMAGE_ID` to the file after `--iidfile`.
fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("shop");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("src").join("main.cor"), APP).unwrap();
    let log = dir.path().join("calls.log");
    let tool = dir.path().join("docker");
    std::fs::write(
        &tool,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{log}'\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = --iidfile ]; then printf '{IMAGE_ID}' > \"$2\"; fi\n  shift\ndone\nexit 0\n",
            log = log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    Fixture { _dir: dir, app, tool, log }
}

fn ship(f: &Fixture, args: &[&str], key: Option<&str>) -> Output {
    let mut command = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")));
    command.arg("ship").arg(&f.app).args(args).env("CORVID_CONTAINER", &f.tool).env_remove("CORVID_ANSWERS").stdin(Stdio::null());
    match key {
        Some(key) => command.env("CORVID_DEPLOY_SIGNING_KEY", key),
        None => command.env_remove("CORVID_DEPLOY_SIGNING_KEY"),
    };
    command.output().unwrap()
}

fn text(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

#[test]
fn the_image_is_built_from_the_package_and_bound_to_it_by_a_signed_statement() {
    let f = fixture();
    let out = ship(&f, &["--image-only", "--tag", "shop:test"], Some(SEED_HEX));
    assert!(out.status.success(), "{}", text(&out));
    let calls = std::fs::read_to_string(&f.log).unwrap();
    let package = f.app.join("target/ship/package");
    assert!(calls.starts_with("build --file ") && calls.contains("package/Dockerfile --tag shop:test --iidfile"), "{calls}");
    assert!(!calls.contains("push"), "--image-only published:\n{calls}");
    assert!(text(&out).contains(&format!("Built `shop:test`, image {IMAGE_ID}")), "{}", text(&out));

    // The statement verifies against the deploy key and names the image
    // and the package attestation it was built from.
    let seed: [u8; 32] = (0u8..32).collect::<Vec<_>>().try_into().unwrap();
    let key = ed25519_dalek::SigningKey::from_bytes(&seed).verifying_key();
    let envelope = std::fs::read(package.join("image-attestation.dsse.json")).unwrap();
    let payload = corvid_abi::verify_envelope(&envelope, &["application/vnd.corvid.ship.image.v1+json"], &key).unwrap();
    let statement: serde_json::Value = serde_json::from_slice(&payload).unwrap();
    assert_eq!(statement["image_id"], IMAGE_ID);
    assert_eq!(statement["tag"], "shop:test");
    use sha2::Digest;
    let attestation = std::fs::read(package.join("build-attestation.dsse.json")).unwrap();
    assert_eq!(statement["package_attestation_sha256"], hex::encode(sha2::Sha256::digest(&attestation)));
}

#[test]
fn the_default_tag_names_the_app_and_its_source() {
    let f = fixture();
    let out = ship(&f, &["--image-only"], Some(SEED_HEX));
    assert!(out.status.success(), "{}", text(&out));
    use sha2::Digest;
    let digest = hex::encode(sha2::Sha256::digest(APP.as_bytes()));
    assert!(std::fs::read_to_string(&f.log).unwrap().contains(&format!("--tag shop:{}", &digest[..12])));
}

/// The key is read before anything is built or written.
#[test]
fn without_the_deploy_key_nothing_is_built() {
    let f = fixture();
    let out = ship(&f, &["--image-only"], None);
    assert!(!out.status.success());
    assert!(text(&out).contains("CORVID_DEPLOY_SIGNING_KEY"), "{}", text(&out));
    assert!(!f.log.exists(), "the container tool ran without a key");
    assert!(!f.app.join("target/ship/package").exists());
}

#[test]
fn image_only_takes_no_host_and_a_tag_needs_it() {
    let f = fixture();
    let out = ship(&f, &["--image-only", "--to", "fly"], Some(SEED_HEX));
    assert!(!out.status.success());
    assert!(text(&out).contains("publishes nothing"), "{}", text(&out));
    let out = ship(&f, &["--tag", "shop:x"], Some(SEED_HEX));
    assert!(!out.status.success());
    assert!(text(&out).contains("pass `--image-only` with it"), "{}", text(&out));
    assert!(!f.log.exists());
}

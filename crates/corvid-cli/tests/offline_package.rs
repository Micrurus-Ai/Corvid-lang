use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::{fs, process::Command};

#[test]
fn locked_local_package_rebuilds_offline_and_checks_cached_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("app");
    let registry = tmp.path().join("registry");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir(&registry).unwrap();
    fs::write(
        root.join("corvid.toml"),
        "name = \"app\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let source = "public fn triple(n: Int) -> Int:\n    return n * 3\n";
    let digest = format!("{:x}", Sha256::digest(source.as_bytes()));
    let package = "@example/math";
    let version = "1.0.0";
    fs::write(registry.join("source.cor"), source).unwrap();
    let index = serde_json::json!({"packages": { (package): {"versions": {
        (version): {"name": package, "version": version, "url": "source.cor", "sha256": digest}
    }}}});
    fs::write(registry.join("index.json"), index.to_string()).unwrap();
    fs::write(root.join("src/main.cor"), "import \"corvid://@example/math/v1.0.0\" use triple\nagent main() -> Int:\n    return triple(4)\n").unwrap();
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .current_dir(&root)
            .env("CORVID_OFFLINE", "1")
            .args(args)
            .output()
            .unwrap()
    };
    let added = cli(&[
        "add",
        "package",
        "@example/math@1",
        "--registry",
        "../registry",
    ]);
    assert!(added.status.success(), "{added:?}");
    let verified = cli(&["package", "verify-lock"]);
    assert!(verified.status.success(), "{verified:?}");
    let cached = root.join(format!("target/cache/packages/{digest}.cor"));
    assert_eq!(fs::read_to_string(&cached).unwrap(), source);
    fs::remove_file(&cached).unwrap();
    let checked = cli(&["check"]);
    assert!(checked.status.success(), "{checked:?}");
    assert_eq!(fs::read_to_string(&cached).unwrap(), source);
    fs::rename(&registry, tmp.path().join("disconnected")).unwrap();
    let run = cli(&["run", "--target", "native"]);
    assert!(run.status.success(), "{run:?}");
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "12");
    fs::write(&cached, source.replace("* 3", "* 5")).unwrap();
    let rejected = cli(&["run"]);
    assert!(!rejected.status.success(), "{rejected:?}");
    assert!(
        String::from_utf8_lossy(&rejected.stderr).contains(&digest),
        "{rejected:?}"
    );

    fs::rename(tmp.path().join("disconnected"), &registry).unwrap();
    let first_lock = fs::read_to_string(root.join("Corvid.lock")).unwrap();
    let mut updated_index = index;
    let versions = &mut updated_index["packages"][package]["versions"];
    versions["1.1.0"] = versions[version].clone();
    versions["1.1.0"]["version"] = "1.1.0".into();
    fs::write(registry.join("index.json"), updated_index.to_string()).unwrap();
    let updated = cli(&["update", package]);
    assert!(updated.status.success(), "{updated:?}");
    let verified = cli(&["package", "verify-lock"]);
    assert!(verified.status.success(), "{verified:?}");
    let lock = root.join("Corvid.lock");
    let updated_lock = fs::read_to_string(&lock).unwrap();
    assert!(updated_lock.contains("corvid://@example/math/v1.1.0"));
    assert!(!updated_lock.contains("corvid://@example/math/v1.0.0"));
    fs::write(&lock, format!("{updated_lock}\n{first_lock}")).unwrap();
    let conflict = cli(&["package", "verify-lock", "--json"]);
    assert!(!conflict.status.success(), "{conflict:?}");
    assert!(
        String::from_utf8_lossy(&conflict.stdout).contains("multiple versions"),
        "{conflict:?}"
    );
}

/// Serves the files under `root` over HTTP until the returned flag is set.
fn serve_folder(root: std::path::PathBuf) -> (String, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    std::thread::spawn(move || {
        while !stopped.load(Ordering::SeqCst) {
            let mut stream = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
                Err(_) => return,
            };
            stream.set_nonblocking(false).unwrap();
            let mut request = [0u8; 2048];
            let n = stream.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..n]);
            let path = request.split_whitespace().nth(1).unwrap_or("/").trim_start_matches('/');
            let (status, body) = match fs::read(root.join(path)) {
                Ok(body) if !path.is_empty() && !path.contains("..") => ("200 OK", body),
                _ => ("404 Not Found", b"not found".to_vec()),
            };
            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(&body);
        }
    });
    (format!("http://{addr}"), stop)
}

#[test]
fn a_package_of_several_files_from_an_http_registry_builds_offline() {
    let tmp = tempfile::tempdir().unwrap();
    // A package of three files: its entry uses a function of its second
    // file, which calls one in the third through an alias.
    let folder = tmp.path().join("pkg");
    fs::create_dir_all(&folder).unwrap();
    let util = "public fn product(a: Int, b: Int) -> Int:\n    return a * b\n";
    fs::write(folder.join("util.cor"), util).unwrap();
    fs::write(
        folder.join("helpers.cor"),
        "import \"./util\" as util\n\npublic fn scale(n: Int, k: Int) -> Int:\n    return util.product(n, k)\n",
    )
    .unwrap();
    fs::write(
        folder.join("math.cor"),
        "import \"./helpers\" use scale\n\npublic fn triple(n: Int) -> Int:\n    return scale(n, 3)\n",
    )
    .unwrap();
    let registry = tmp.path().join("registry");
    fs::create_dir_all(&registry).unwrap();
    let (base, stop) = serve_folder(registry.clone());
    corvid_driver::publish_package(corvid_driver::PublishPackageOptions {
        source: &folder.join("math.cor"),
        name: "@example/math",
        version: "1.0.0",
        out_dir: &registry,
        url_base: &base,
        signing_seed_hex: "0000000000000000000000000000000000000000000000000000000000000000",
        key_id: "test-key",
    })
    .expect("publish");
    // The published second file carries the pin of its import of the third.
    let helpers = fs::read_to_string(registry.join("example-math-1.0.0/helpers.cor")).unwrap();
    assert!(helpers.contains("hash:sha256:"), "{helpers}");
    let util_digest = format!("{:x}", Sha256::digest(util.as_bytes()));

    let root = tmp.path().join("app");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("corvid.toml"), "name = \"app\"\nversion = \"0.1.0\"\n").unwrap();
    fs::write(
        root.join("src/main.cor"),
        "import \"corvid://@example/math/v1.0.0\" use triple\nagent main() -> Int:\n    return triple(4)\n",
    )
    .unwrap();
    let cli = |offline: bool, args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.current_dir(&root).env_remove("CORVID_OFFLINE");
        if offline {
            command.env("CORVID_OFFLINE", "1");
        }
        command.args(args).output().unwrap()
    };
    let index = format!("{base}/index.json");
    let added = cli(false, &["add", "package", "@example/math@1", "--registry", &index]);
    assert!(added.status.success(), "{added:?}");

    // `corvid add` cached every file of the package by its digest, beside the entry.
    let helpers_digest = format!("{:x}", Sha256::digest(helpers.as_bytes()));
    let cached = root.join(format!("target/cache/packages/{helpers_digest}.cor"));
    assert_eq!(fs::read_to_string(&cached).unwrap(), helpers, "corvid add caches the package's second file");
    let cached_util = root.join(format!("target/cache/packages/{util_digest}.cor"));
    assert_eq!(fs::read_to_string(&cached_util).unwrap(), util, "corvid add caches the package's third file");

    // A build online caches it again when it is missing.
    fs::remove_file(&cached).unwrap();
    let online = cli(false, &["check"]);
    assert!(online.status.success(), "{online:?}");
    assert_eq!(fs::read_to_string(&cached).unwrap(), helpers, "an online build caches the second file");

    // With the registry gone, an offline build reads every file from the cache.
    stop.store(true, Ordering::SeqCst);
    fs::rename(&registry, tmp.path().join("disconnected")).unwrap();
    let run = cli(true, &["run"]);
    assert!(run.status.success(), "{run:?}");
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "12");
    let native = cli(true, &["run", "--target", "native"]);
    assert!(native.status.success(), "{native:?}");
    assert_eq!(String::from_utf8_lossy(&native.stdout).trim(), "12");

    // A second file missing from the cache is refused offline, by name.
    fs::remove_file(&cached).unwrap();
    let missing = cli(true, &["run"]);
    assert!(!missing.status.success(), "{missing:?}");
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(
        stderr.contains("helpers.cor") && stderr.contains("package cache") && stderr.contains("corvid add"),
        "{stderr}"
    );

    // A changed cached file is refused by its pin.
    fs::write(&cached, helpers.replace("util.product(n, k)", "util.product(n, k) * 2")).unwrap();
    let tampered = cli(true, &["run"]);
    assert!(!tampered.status.success(), "{tampered:?}");
    assert!(String::from_utf8_lossy(&tampered.stderr).contains(&helpers_digest), "{tampered:?}");
}

#[test]
fn two_clean_directories_build_identical_multi_module_executables() {
    let tmp = tempfile::tempdir().unwrap();
    let build = |name: &str| {
        let dir = tmp.path().join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("math.cor"),
            "public fn triple(n: Int) -> Int:\n    return n * 3\n",
        )
        .unwrap();
        fs::write(
            dir.join("main.cor"),
            "import \"./math\" use triple\nagent main() -> Int:\n    return triple(4)\n",
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
            .current_dir(&dir)
            .env("SOURCE_DATE_EPOCH", "1700000000")
            .args(["build", "main.cor", "--target", "native"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let binary = dir
            .join("target/bin")
            .join(format!("main{}", std::env::consts::EXE_SUFFIX));
        let run = Command::new(&binary).current_dir(&dir).output().unwrap();
        assert!(run.status.success(), "{run:?}");
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "12");
        Sha256::digest(fs::read(binary).unwrap())
    };
    assert_eq!(build("first checkout"), build("second checkout"));
}

use crate::*;
use path_slash::PathExt as _;
use std::fs;
use std::path::Path;

fn workspace() -> assert_fs::TempDir {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("CLI crate is inside the workspace crates directory");
    let source = repo.join("tests/fixtures/multi-crate");
    let temp = fixtures::tempdir();
    for entry in walkdir::WalkDir::new(&source).min_depth(1) {
        let entry = entry.unwrap();
        let destination = temp
            .path()
            .join(entry.path().strip_prefix(&source).unwrap());
        if entry.file_type().is_dir() {
            fs::create_dir(destination).unwrap();
        } else {
            fs::copy(entry.path(), destination).unwrap();
        }
    }
    let manifest = temp.path().join("Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(
        manifest,
        text.replace(
            "../../../crates/",
            &format!("{}/crates/", repo.to_slash_lossy()),
        ),
    )
    .unwrap();
    fs::copy(repo.join("Cargo.lock"), temp.path().join("Cargo.lock")).unwrap();
    temp
}

fn resolve_lock(root: &Path) {
    let output = std::process::Command::new("cargo")
        .current_dir(root)
        .args(["metadata", "--format-version=1", "--quiet"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn cli(root: &Path, command: &str) -> Command {
    let mut cli = Command::cargo_bin("cargo-es-fluent").unwrap();
    let build = root.join("app-target");
    cli.args(["es-fluent", command, "--path"])
        .arg(root)
        .env("CARGO_TARGET_DIR", &build)
        .env("CARGO_BUILD_BUILD_DIR", &build);
    cli
}

#[test]
fn check_all_locales_only_exempts_explicit_fallback_copy_markers() {
    let temp = workspace();
    let root = temp.path();
    resolve_lock(root);
    let assets = root.join("owner-a/i18n");
    fs::create_dir(assets.join("fr")).unwrap();
    for (file, comment) in [
        ("owner-a.ftl", "# Do not add es-fluent: same-as-fallback"),
        ("ui.ftl", "# Product name\n# es-fluent: same-as-fallback"),
    ] {
        let fallback = fs::read_to_string(assets.join("en").join(file)).unwrap();
        fs::write(
            assets.join("fr").join(file),
            format!("{comment}\n{fallback}"),
        )
        .unwrap();
    }

    let output = cli(root, "check")
        .args(["--all-locales", "--output", "json"])
        .assert()
        .failure();
    let report: Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    assert_eq!(report["error_count"], 0);
    assert_eq!(report["warning_count"], 1);
    assert_eq!(report["issues"][0]["kind"], "untranslated_message");
    assert_eq!(report["issues"][0]["key"], "owner_a_greeting");
    assert_eq!(report["issues"][0]["locale"], "fr");
}

#[test]
fn repeated_checks_keep_the_same_metadata_files_and_skip_unchanged_writes() {
    let temp = workspace();
    let root = temp.path();
    resolve_lock(root);
    let check = || {
        cli(root, "check")
            .args(["--all-locales", "--output", "json"])
            .assert()
            .success()
    };
    check();

    let metadata = root.join(".es-fluent");
    let files = [
        metadata.join("inventory-snapshot.json"),
        metadata.join("metadata/owner-a/inventory.json"),
        metadata.join("metadata/owner-b/inventory.json"),
    ];
    let times = files.each_ref().map(|path| {
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
            .unwrap();
        file.metadata().unwrap().modified().unwrap()
    });
    let paths = || {
        walkdir::WalkDir::new(&metadata)
            .into_iter()
            .map(|entry| entry.unwrap().into_path())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let first_paths = paths();
    check();

    let source = root.join("owner-a/src/lib.rs");
    let original = fs::read_to_string(&source).unwrap();
    fs::write(
        &source,
        format!("{original}\n// Edit without changing the inventory.\n"),
    )
    .unwrap();
    check();
    assert_eq!(paths(), first_paths);
    assert!(!metadata.join("target").exists());
    for (path, time) in files.iter().zip(times) {
        assert_eq!(
            fs::metadata(path).unwrap().modified().unwrap(),
            time,
            "{}",
            path.display()
        );
    }

    fs::write(
        source,
        format!("{original}\n#[derive(EsFluent)]\npub struct NewNotice;\n"),
    )
    .unwrap();
    cli(root, "generate").arg("--dry-run").assert().success();
    let snapshot: Value = serde_json::from_slice(&fs::read(&files[0]).unwrap()).unwrap();
    assert!(
        snapshot["packages"]["owner-a"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["name"] == "NewNotice")
    );
    assert_eq!(paths(), first_paths);
}

#[test]
fn direct_inventory_uses_the_application_unit_and_fails_before_unsafe_cleanup() {
    let temp = workspace();
    let root = temp.path();
    let a_manifest = root.join("owner-a/Cargo.toml");
    let b_source = root.join("owner-b/src/api.rs");
    let a = fs::read_to_string(&a_manifest).unwrap();
    fs::write(&a_manifest, format!("{a}schema = {{ package = \"owner-b\", path = \"../owner-b\", features = [\"embedded\"] }}\n")).unwrap();
    let b = fs::read_to_string(&b_source).unwrap();
    let b =
        format!("{b}\n#[cfg(feature = \"embedded\")]\n#[derive(EsFluent)]\npub struct HostOnly;\n");
    fs::write(&b_source, &b).unwrap();
    resolve_lock(root);

    cli(root, "generate")
        .arg("--dry-run")
        .assert()
        .success()
        .stdout(predicate::str::contains("Would update FTL file"));
    assert!(!root.join(".es-fluent/Cargo.toml").exists());
    assert!(!root.join(".es-fluent/target").exists());
    let snapshot = root.join(".es-fluent/inventory-snapshot.json");
    let before = fs::read(&snapshot).unwrap();
    let data: Value = serde_json::from_slice(&before).unwrap();
    let names = data["packages"]["owner-b"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(names.contains(&"OwnerBGreeting"));
    assert!(!names.contains(&"HostOnly"));
    let host_dependency = fs::read_to_string(&a_manifest).unwrap();
    fs::write(
        &a_manifest,
        host_dependency.replace(r#", features = ["embedded"]"#, ""),
    )
    .unwrap();
    resolve_lock(root);
    cli(root, "generate").arg("--dry-run").assert().success();
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&snapshot).unwrap()).unwrap(),
        data
    );
    cli(root, "check")
        .args(["--all-locales", "--output", "json"])
        .assert()
        .success();
    if std::env::var_os("ES_FLUENT_TEST_WASM_INVENTORY").is_some() {
        cli(root, "check")
            .env("CARGO_BUILD_TARGET", "wasm32-unknown-unknown")
            .env("ES_FLUENT_DISPOSABLE_BUILD_CACHE", "1")
            .args(["--all-locales", "--output", "json"])
            .assert()
            .success();
    }

    let translation = root.join("owner-b/i18n/en/ui.ftl");
    let original = fs::read_to_string(&translation).unwrap();
    fs::write(&translation, format!("{original}\nstale = Unused\n")).unwrap();
    cli(root, "clean").assert().success();
    assert_eq!(
        fs::read_to_string(&translation).unwrap().trim(),
        original.trim()
    );

    fs::write(
        &b_source,
        b.replace("domain = \"ui\"", "domain = \"ui\", namespace = file"),
    )
    .unwrap();
    let before = fs::read(&snapshot).unwrap();
    cli(root, "clean")
        .assert()
        .failure()
        .stderr(predicate::str::contains("source-based namespace"));
    assert_eq!(fs::read(&snapshot).unwrap(), before);
    assert_eq!(
        fs::read_to_string(&translation).unwrap().trim(),
        original.trim()
    );
    fs::write(&b_source, &b).unwrap();

    let old = fixtures::tempdir();
    let old_path = old.path();
    fs::create_dir_all(old_path.join("src")).unwrap();
    fs::write(
        old_path.join("Cargo.toml"),
        "[package]\nname = \"es-fluent\"\nversion = \"0.0.1\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(old_path.join("src/lib.rs"), "pub struct Legacy;\n").unwrap();
    let a = fs::read_to_string(&a_manifest).unwrap();
    let legacy_path = toml::Value::String(old_path.to_string_lossy().into_owned());
    fs::write(
        &a_manifest,
        a.replace(
            "[dependencies]",
            &format!(
                "[dependencies]\nlegacy = {{ package = \"es-fluent\", path = {legacy_path} }}"
            ),
        ),
    )
    .unwrap();
    resolve_lock(root);
    cli(root, "clean")
        .assert()
        .failure()
        .stderr(predicate::str::contains("unsupported inventory producer"));
    assert_eq!(fs::read(&snapshot).unwrap(), before);
    assert_eq!(
        fs::read_to_string(&translation).unwrap().trim(),
        original.trim()
    );

    fs::write(&a_manifest, a).unwrap();
    fs::write(
        &b_source,
        format!("{b}\n#[derive(EsFluent)]\npub struct NewNotice;\n"),
    )
    .unwrap();
    resolve_lock(root);
    cli(root, "generate").assert().success();
    let fallback = fs::read_to_string(root.join("owner-b/i18n/en/owner-b.ftl")).unwrap();
    assert!(fallback.contains("new_notice = New Notice"));
}

use crate::*;

#[test]
fn inventory_collection_checks_the_workspace_without_a_runner_manifest() {
    let temp = fixtures::create_workspace();
    Command::cargo_bin("cargo-es-fluent")
        .expect("binary exists")
        .args([
            "es-fluent",
            "generate",
            "--path",
            temp.path().to_str().expect("workspace path"),
            "--dry-run",
            "--force-run",
        ])
        .assert()
        .success();

    let snapshot = std::fs::read(temp.path().join(".es-fluent/inventory-snapshot.json"))
        .expect("read workspace inventory snapshot");
    let snapshot: Value = serde_json::from_slice(&snapshot).expect("parse snapshot");
    assert_eq!(snapshot["packages"]["test-app"], serde_json::json!([]));
    let ignore = std::fs::read_to_string(temp.path().join(".es-fluent/.gitignore"))
        .expect("read workspace metadata ignore file");
    assert_eq!(ignore.trim(), "*");
    assert!(!temp.path().join(".es-fluent/Cargo.toml").exists());
}

#[test]
fn binary_generate_with_invalid_path_fails() {
    Command::cargo_bin("cargo-es-fluent")
        .expect("binary exists")
        .args([
            "es-fluent",
            "generate",
            "--path",
            "/definitely/missing/path",
        ])
        .assert()
        .failure();
}

#[test]
fn binary_generate_rejects_fallback_locale_path_as_file() {
    let temp = fixtures::create_workspace();
    std::fs::remove_dir_all(temp.path().join("i18n/en")).expect("remove fallback dir");
    std::fs::write(temp.path().join("i18n/en"), "not a directory\n").expect("write fallback file");

    Command::cargo_bin("cargo-es-fluent")
        .expect("binary exists")
        .args([
            "es-fluent",
            "generate",
            "--path",
            temp.path().to_str().expect("workspace path"),
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("generation path"))
        .stderr(predicate::str::contains("fallback locale path 'en'"));

    assert!(temp.path().join("i18n/en").is_file());
}

#[test]
fn binary_generate_rejects_assets_dir_path_as_file() {
    let temp = fixtures::create_workspace();
    std::fs::remove_dir_all(temp.path().join("i18n")).expect("remove assets dir");
    std::fs::write(temp.path().join("i18n"), "not a directory\n").expect("write assets file");

    Command::cargo_bin("cargo-es-fluent")
        .expect("binary exists")
        .args([
            "es-fluent",
            "generate",
            "--path",
            temp.path().to_str().expect("workspace path"),
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("generation path"))
        .stderr(predicate::str::contains("assets_dir"));

    assert!(temp.path().join("i18n").is_file());
}

#[cfg(unix)]
#[test]
fn binary_generate_rejects_symlinked_runner_metadata_dir_without_writing_target() {
    let temp = fixtures::create_workspace();
    let outside = fixtures::tempdir();
    std::os::unix::fs::symlink(outside.path(), temp.path().join(".es-fluent"))
        .expect("create .es-fluent symlink");

    Command::cargo_bin("cargo-es-fluent")
        .expect("binary exists")
        .args([
            "es-fluent",
            "generate",
            "--path",
            temp.path().to_str().expect("workspace path"),
            "--dry-run",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(".es-fluent"))
        .stderr(predicate::str::contains("symlink"));

    assert!(!outside.path().join("Cargo.toml").exists());
    assert!(!outside.path().join("src/main.rs").exists());
    assert!(temp.path().join(".es-fluent").is_symlink());
}

#[test]
fn binary_generate_rejects_fallback_ftl_path_as_directory_before_runner() {
    let temp = fixtures::create_workspace();
    let ftl_path = temp.path().join("i18n/en/test-app.ftl");
    std::fs::remove_file(&ftl_path).expect("remove ftl file");
    std::fs::create_dir(&ftl_path).expect("create ftl directory");
    std::fs::write(temp.path().join("src/lib.rs"), "this is not rust\n").expect("break Rust");

    Command::cargo_bin("cargo-es-fluent")
        .expect("binary exists")
        .args([
            "es-fluent",
            "generate",
            "--path",
            temp.path().to_str().expect("workspace path"),
            "--dry-run",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("generation path"))
        .stderr(predicate::str::contains("fallback locale FTL layout"))
        .stderr(predicate::str::contains("Expected FTL path"))
        .stderr(predicate::str::contains("could not compile").not());

    assert!(
        !temp.path().join(".es-fluent").exists(),
        "generate should reject invalid FTL paths before runner metadata"
    );
    assert!(
        !temp.path().join("target").exists(),
        "generate should reject invalid FTL paths before Cargo runs"
    );
}

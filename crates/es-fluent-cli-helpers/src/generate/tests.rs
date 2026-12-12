use super::*;
use es_fluent::registry::{__macro, FtlScope, FtlTypeInfo, FtlVariant};
use es_fluent_shared::meta::TypeKind;
use fs_err as fs;
use std::path::Path;
use toml::Value;

static EMPTY_VARIANTS: &[FtlVariant] = &[];
static ALLOWED_INFO: FtlTypeInfo = FtlTypeInfo::new(
    TypeKind::Struct,
    "AllowedType",
    EMPTY_VARIANTS,
    FtlScope::new("test-crate", None),
    "src/lib.rs",
    "test_crate",
    Some(__macro::namespace_literal("ui")),
);
static DISALLOWED_INFO: FtlTypeInfo = FtlTypeInfo::new(
    TypeKind::Struct,
    "DisallowedType",
    EMPTY_VARIANTS,
    FtlScope::new("test-crate", None),
    "src/lib.rs",
    "test_crate",
    Some(__macro::namespace_literal("errors")),
);
static INVALID_NAMESPACE_INFO: FtlTypeInfo = FtlTypeInfo::new(
    TypeKind::Struct,
    "InvalidNamespaceType",
    EMPTY_VARIANTS,
    FtlScope::new("test-crate", None),
    "src/lib.rs",
    "test_crate",
    Some(__macro::namespace_literal("../escape")),
);
static CLEAN_VARIANTS: &[FtlVariant] = &[FtlVariant::new(
    "Key1",
    __macro::static_entry_id("group_a-Key1"),
    &[],
    "test",
    0,
)];
static CLEAN_INFO: FtlTypeInfo = FtlTypeInfo::new(
    TypeKind::Enum,
    "GroupA",
    CLEAN_VARIANTS,
    FtlScope::new("coverage-test-crate", None),
    "src/lib.rs",
    "coverage_test_crate",
    None,
);
es_fluent::__inventory::submit! {
    es_fluent::registry::__register_ftl_v2(&CLEAN_INFO)
}

fn with_env_var<T>(key: &str, value: Option<&str>, f: impl FnOnce() -> T) -> T {
    temp_env::with_var(key, value, f)
}

fn with_env_vars<T>(vars: &[(&str, Option<&str>)], f: impl FnOnce() -> T) -> T {
    temp_env::with_vars(vars, f)
}

fn string_value(value: &str) -> Value {
    Value::String(value.to_string())
}

fn table(
    entries: impl IntoIterator<Item = (&'static str, Value)>,
) -> toml::map::Map<String, Value> {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

fn write_toml(path: &Path, value: &Value) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }
    fs::write(
        path,
        toml::to_string(value).expect("serialize TOML fixture"),
    )
    .expect("write TOML fixture");
}

fn i18n_config(fallback_language: &str, assets_dir: &str, namespaces: &[&str]) -> Value {
    let mut config = table([
        ("fallback_language", string_value(fallback_language)),
        ("assets_dir", string_value(assets_dir)),
    ]);
    if !namespaces.is_empty() {
        config.insert(
            "namespaces".to_string(),
            Value::Array(namespaces.iter().copied().map(string_value).collect()),
        );
    }
    Value::Table(config)
}

fn write_basic_i18n_config(manifest_dir: &Path) {
    fs::create_dir_all(manifest_dir.join("i18n/en-US")).expect("mkdir en-US");
    fs::create_dir_all(manifest_dir.join("i18n/fr")).expect("mkdir fr");
    write_toml(
        &manifest_dir.join("i18n.toml"),
        &i18n_config("en-US", "i18n", &["ui"]),
    );
}

#[test]
fn resolve_helpers_use_overrides_and_config_defaults() {
    let temp = tempfile::tempdir().expect("tempdir");
    write_basic_i18n_config(temp.path());

    let output_override = temp.path().join("custom-output");
    let assets_override = temp.path().join("custom-assets");
    let generator = EsFluentGenerator::builder()
        .crate_name("my-crate")
        .output_path(&output_override)
        .assets_dir(&assets_override)
        .manifest_dir(temp.path())
        .build();

    assert_eq!(
        generator.resolve_crate_name().expect("crate name"),
        "my-crate"
    );
    assert_eq!(
        generator.resolve_output_path().expect("output"),
        output_override
    );
    assert_eq!(
        generator.resolve_assets_dir().expect("assets"),
        assets_override
    );
    assert_eq!(
        generator.resolve_manifest_dir().expect("manifest"),
        temp.path()
    );
}

#[test]
#[serial_test::serial(process)]
fn resolve_helpers_can_load_defaults_from_manifest_environment() {
    let temp = tempfile::tempdir().expect("tempdir");
    write_basic_i18n_config(temp.path());

    with_env_var("CARGO_MANIFEST_DIR", temp.path().to_str(), || {
        let generator = EsFluentGenerator::builder()
            .crate_name("missing-crate")
            .build();
        assert_eq!(
            generator.resolve_output_path().expect("output path"),
            temp.path().join("i18n/en-US")
        );
        assert_eq!(
            generator.resolve_assets_dir().expect("assets path"),
            temp.path().join("i18n")
        );
        assert_eq!(
            generator.resolve_manifest_dir().expect("manifest path"),
            temp.path()
        );
    });
}

#[test]
#[serial_test::serial(process)]
fn resolve_manifest_dir_reports_missing_environment() {
    let generator = EsFluentGenerator::builder()
        .crate_name("missing-crate")
        .build();

    with_env_var("CARGO_MANIFEST_DIR", None, || {
        let err = generator
            .resolve_manifest_dir()
            .expect_err("missing env should fail");
        assert!(
            matches!(err, GeneratorError::CrateName(message) if message.contains("CARGO_MANIFEST_DIR not set"))
        );
    });
}

#[test]
fn resolve_helpers_report_config_errors_when_manifest_lacks_i18n_toml() {
    let temp = tempfile::tempdir().expect("tempdir");
    let generator = EsFluentGenerator::builder()
        .crate_name("missing-crate")
        .manifest_dir(temp.path())
        .build();

    let output_err = generator
        .resolve_output_path()
        .expect_err("missing config should fail");
    assert!(matches!(output_err, GeneratorError::Config(_)));

    let assets_err = generator
        .resolve_assets_dir()
        .expect_err("missing config should fail");
    assert!(matches!(assets_err, GeneratorError::Config(_)));
}

#[test]
fn resolve_clean_paths_supports_single_or_all_locales() {
    let temp = tempfile::tempdir().expect("tempdir");
    write_basic_i18n_config(temp.path());

    let generator = EsFluentGenerator::builder()
        .crate_name("missing-crate")
        .manifest_dir(temp.path())
        .build();

    let single = generator
        .resolve_clean_paths(false)
        .expect("single clean path");
    assert_eq!(single, vec![temp.path().join("i18n/en-US")]);

    let all = generator
        .resolve_clean_paths(true)
        .expect("all clean paths");
    assert_eq!(
        all,
        vec![temp.path().join("i18n/en-US"), temp.path().join("i18n/fr")]
    );
}

#[test]
fn resolve_clean_paths_rejects_noncanonical_locale_directory_names() {
    let temp = tempfile::tempdir().expect("tempdir");
    fs::create_dir_all(temp.path().join("i18n/en-us")).expect("mkdir en-us");
    fs::create_dir_all(temp.path().join("i18n/fr")).expect("mkdir fr");
    write_toml(
        &temp.path().join("i18n.toml"),
        &i18n_config("en-US", "i18n", &[]),
    );

    let generator = EsFluentGenerator::builder()
        .crate_name("missing-crate")
        .manifest_dir(temp.path())
        .build();

    let all = generator
        .resolve_clean_paths(true)
        .expect_err("noncanonical locale directory should fail");
    assert!(matches!(all, GeneratorError::Config(_)));
}

#[test]
fn resolve_clean_paths_honors_assets_dir_override_for_all_locales() {
    let temp = tempfile::tempdir().expect("tempdir");
    write_basic_i18n_config(temp.path());

    let override_assets = temp.path().join("custom-assets");
    fs::create_dir_all(override_assets.join("es-MX")).expect("mkdir es-MX");
    fs::create_dir_all(override_assets.join("ja")).expect("mkdir ja");

    let generator = EsFluentGenerator::builder()
        .crate_name("missing-crate")
        .manifest_dir(temp.path())
        .assets_dir(&override_assets)
        .build();

    let all = generator
        .resolve_clean_paths(true)
        .expect("all clean paths");
    assert_eq!(
        all,
        vec![override_assets.join("es-MX"), override_assets.join("ja")]
    );
}

#[test]
fn resolve_clean_paths_rejects_invalid_locale_directory_names() {
    let temp = tempfile::tempdir().expect("tempdir");
    fs::create_dir_all(temp.path().join("i18n/en-US")).expect("mkdir en-US");
    fs::create_dir_all(temp.path().join("i18n/fr")).expect("mkdir fr");
    fs::create_dir_all(temp.path().join("i18n/not_a_locale")).expect("mkdir invalid");
    write_toml(
        &temp.path().join("i18n.toml"),
        &i18n_config("en-US", "i18n", &[]),
    );

    let generator = EsFluentGenerator::builder()
        .crate_name("missing-crate")
        .manifest_dir(temp.path())
        .build();

    let all = generator
        .resolve_clean_paths(true)
        .expect_err("invalid locale directory should fail");
    assert!(matches!(all, GeneratorError::Config(_)));
}

#[test]
fn resolve_clean_paths_reports_missing_assets_dir_for_all_locales() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fallback_output = temp.path().join("fallback-output");
    let generator = EsFluentGenerator::builder()
        .crate_name("missing-crate")
        .manifest_dir(temp.path())
        .output_path(&fallback_output)
        .assets_dir(temp.path().join("missing-assets"))
        .build();

    let paths = generator
        .resolve_clean_paths(true)
        .expect_err("missing assets dir should fail");
    assert!(matches!(paths, GeneratorError::Config(_)));
}

#[test]
fn validate_namespaces_allows_configured_namespaces_only() {
    let temp = tempfile::tempdir().expect("tempdir");
    write_basic_i18n_config(temp.path());
    let layout = ResolvedI18nLayout::from_manifest_dir(temp.path()).expect("layout");

    super::inventory::validate_namespaces(&[(&ALLOWED_INFO).into()], temp.path(), Some(&layout))
        .expect("allowed namespace should pass");

    let err = super::inventory::validate_namespaces(
        &[(&DISALLOWED_INFO).into()],
        temp.path(),
        Some(&layout),
    )
    .expect_err("disallowed namespace should fail");
    assert!(matches!(
        err,
        GeneratorError::InvalidNamespace {
            namespace,
            type_name,
            ..
        } if namespace == "errors" && type_name == "DisallowedType"
    ));
}

#[test]
fn validate_namespaces_rejects_malformed_namespace_paths() {
    let temp = tempfile::tempdir().expect("tempdir");

    let err = super::inventory::validate_namespaces(
        &[(&INVALID_NAMESPACE_INFO).into()],
        temp.path(),
        None,
    )
    .expect_err("malformed namespace should fail");

    assert!(matches!(
        err,
        GeneratorError::InvalidNamespacePath {
            namespace,
            type_name,
            details: es_fluent_shared::namespace::NamespacePathError::CurrentOrParentSegment,
        } if namespace == "../escape" && type_name == "InvalidNamespaceType"
    ));
}

#[test]
fn generate_and_clean_handle_empty_inventory() {
    let temp = tempfile::tempdir().expect("tempdir");
    write_basic_i18n_config(temp.path());

    let generator = EsFluentGenerator::builder()
        .crate_name("missing-crate")
        .manifest_dir(temp.path())
        .build();

    let generate_changed = generator.generate().expect("generate");
    assert!(!generate_changed);

    let clean_changed = generator.clean(false, false).expect("clean");
    assert!(!clean_changed);

    let clean_all_changed = generator.clean(true, true).expect("clean all");
    assert!(!clean_all_changed);
}

#[test]
fn clean_marks_changes_when_cleaner_rewrites_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    write_basic_i18n_config(temp.path());

    let target_file = temp.path().join("i18n/en-US/coverage-test-crate.ftl");
    fs::write(
        &target_file,
        "## GroupA\n\ngroup_a-Key1 = Keep\norphan-Old = stale value\n",
    )
    .expect("write stale ftl");

    let generator = EsFluentGenerator::builder()
        .crate_name("coverage-test-crate")
        .manifest_dir(temp.path())
        .build();

    let changed = generator.clean(false, false).expect("clean");
    assert!(changed);
}

#[test]
fn clean_all_does_not_write_an_earlier_locale_when_a_later_locale_is_invalid() {
    let temp = tempfile::tempdir().expect("tempdir");
    write_basic_i18n_config(temp.path());
    let fallback = temp.path().join("i18n/en-US/coverage-test-crate.ftl");
    let fallback_before = "## GroupA\n\ngroup_a-Key1 = Keep\norphan-Old = remove only on success\n";
    fs::write(&fallback, fallback_before).expect("write fallback");
    let invalid = temp.path().join("i18n/fr/coverage-test-crate.ftl");
    fs::write(&invalid, "broken = {\n").expect("write invalid later locale");
    let generator = EsFluentGenerator::builder()
        .crate_name("coverage-test-crate")
        .manifest_dir(temp.path())
        .build();

    let error = generator
        .clean(true, false)
        .expect_err("later locale parse error should fail");

    assert!(error.to_string().contains("Fluent parse errors"));
    assert_eq!(
        fs::read_to_string(fallback).expect("read unchanged fallback"),
        fallback_before
    );
    assert_eq!(
        fs::read_to_string(invalid).expect("read unchanged invalid locale"),
        "broken = {\n"
    );
}

#[test]
#[serial_test::serial(process)]
fn detect_crate_name_works_in_test_environment() {
    with_env_vars(
        &[
            ("CARGO_MANIFEST_DIR", Some(env!("CARGO_MANIFEST_DIR"))),
            ("CARGO_PKG_NAME", Some(env!("CARGO_PKG_NAME"))),
        ],
        || {
            let crate_name = EsFluentGenerator::detect_crate_name().expect("crate name");
            assert_eq!(crate_name, env!("CARGO_PKG_NAME"));
        },
    );
}

#[test]
#[serial_test::serial(process)]
fn detect_crate_name_uses_env_fallback_or_errors_when_unavailable() {
    let temp = tempfile::tempdir().expect("tempdir");

    with_env_vars(
        &[
            ("CARGO_MANIFEST_DIR", temp.path().to_str()),
            ("CARGO_PKG_NAME", Some("env-fallback-crate")),
        ],
        || {
            let crate_name = EsFluentGenerator::detect_crate_name().expect("crate name");
            assert_eq!(crate_name, "env-fallback-crate");
        },
    );

    with_env_vars(
        &[
            ("CARGO_MANIFEST_DIR", temp.path().to_str()),
            ("CARGO_PKG_NAME", None),
        ],
        || {
            let err = EsFluentGenerator::detect_crate_name().expect_err("should fail");
            assert!(
                matches!(err, GeneratorError::CrateName(message) if message.contains("Could not determine crate name"))
            );
        },
    );

    with_env_var("CARGO_MANIFEST_DIR", None, || {
        let err = EsFluentGenerator::detect_crate_name().expect_err("missing env should fail");
        assert!(
            matches!(err, GeneratorError::CrateName(message) if message.contains("CARGO_MANIFEST_DIR not set"))
        );
    });
}

#[test]
#[serial_test::serial(process)]
fn env_helpers_restore_unset_variables() {
    let key = format!("ES_FLUENT_TEST_UNSET_{}_A", std::process::id());
    with_env_var(&key, Some("value"), || {
        assert_eq!(std::env::var(&key).expect("set"), "value");
    });
    assert!(std::env::var(&key).is_err());

    let key_a = format!("ES_FLUENT_TEST_UNSET_{}_B", std::process::id());
    let key_b = format!("ES_FLUENT_TEST_UNSET_{}_C", std::process::id());
    with_env_vars(
        &[(key_a.as_str(), Some("first")), (key_b.as_str(), None)],
        || {
            assert_eq!(std::env::var(&key_a).expect("set"), "first");
            assert!(std::env::var(&key_b).is_err());
        },
    );
    assert!(std::env::var(&key_a).is_err());
    assert!(std::env::var(&key_b).is_err());
}

#[test]
fn collect_type_infos_returns_empty_for_unknown_crate() {
    let infos = super::inventory::collect_type_infos("definitely_unknown_crate_name")
        .expect("valid package name");
    assert!(infos.is_empty());
}

#[test]
fn plan_generate_with_explicit_output_reports_invalid_config() {
    let temp = tempfile::tempdir().expect("tempdir");
    let generator = EsFluentGenerator::builder()
        .crate_name("config-check-crate")
        .manifest_dir(temp.path())
        .output_path(temp.path().join("i18n/en"))
        .build();

    generator
        .plan_generate()
        .expect("an explicit output path works without i18n.toml");

    fs::write(temp.path().join("i18n.toml"), "fallback_language = [\n").expect("write config");
    let error = generator
        .plan_generate()
        .expect_err("an invalid i18n.toml must not skip namespace validation");
    assert!(matches!(error, GeneratorError::Config(_)));
}

use super::*;
use fs_err as fs;
use rstest::rstest;
use tempfile::TempDir;

fn string_value(value: &str) -> toml::Value {
    toml::Value::String(value.to_string())
}

fn table(
    entries: impl IntoIterator<Item = (&'static str, toml::Value)>,
) -> toml::map::Map<String, toml::Value> {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

fn write_toml(path: &Path, value: &toml::Value) {
    fs::write(
        path,
        toml::to_string(value).expect("serialize TOML fixture"),
    )
    .unwrap();
}

fn config_document(
    fallback_language: &str,
    assets_dir: &str,
    fluent_feature: Option<toml::Value>,
    namespaces: Option<Vec<&str>>,
) -> toml::Value {
    let mut config = table([
        ("fallback_language", string_value(fallback_language)),
        ("assets_dir", string_value(assets_dir)),
    ]);
    if let Some(fluent_feature) = fluent_feature {
        config.insert("fluent_feature".to_string(), fluent_feature);
    }
    if let Some(namespaces) = namespaces {
        config.insert(
            "namespaces".to_string(),
            toml::Value::Array(namespaces.into_iter().map(string_value).collect()),
        );
    }
    toml::Value::Table(config)
}

fn i18n_config(fallback_language: &str, assets_dir: &str) -> I18nConfig {
    I18nConfig::builder()
        .fallback_language(
            fallback_language
                .parse::<LanguageIdentifier>()
                .expect("test fallback language"),
        )
        .assets_dir(assets_dir)
        .build()
}

#[test]
fn test_read_from_path_success() {
    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("i18n.toml");

    write_toml(&config_path, &config_document("en", "i18n", None, None));

    let result = I18nConfig::read_from_path(&config_path);
    assert!(result.is_ok());

    let config = result.unwrap();
    assert_eq!(config.fallback_language_id(), "en");
    assert_eq!(config.assets_dir, PathBuf::from("i18n"));
}

#[test]
fn missing_message_policy_defaults_to_strict() {
    let config: RawI18nConfig =
        toml::from_str("fallback_language = \"en\"\nassets_dir = \"i18n\"\n").expect("config");

    assert_eq!(config.missing_message_policy, MissingMessagePolicy::Strict);
    assert_eq!(
        config.validate().expect("validated").missing_message_policy,
        MissingMessagePolicy::Strict
    );
}

#[rstest]
#[case("strict", MissingMessagePolicy::Strict)]
#[case("fallback-str", MissingMessagePolicy::FallbackStr)]
fn missing_message_policy_accepts_configured_values(
    #[case] value: &str,
    #[case] expected: MissingMessagePolicy,
) {
    let source = format!(
        "fallback_language = \"en\"\nassets_dir = \"i18n\"\nmissing_message_policy = \"{value}\"\n"
    );
    let config: RawI18nConfig = toml::from_str(&source).expect("config");

    assert_eq!(config.missing_message_policy, expected);
}

#[test]
fn missing_message_policy_rejects_unknown_value() {
    let error = toml::from_str::<RawI18nConfig>(
        "fallback_language = \"en\"\nassets_dir = \"i18n\"\nmissing_message_policy = \"permissive\"\n",
    )
    .expect_err("unknown policy should fail");

    assert!(error.to_string().contains("unknown variant `permissive`"));
}

#[rstest]
#[case(MissingMessagePolicy::Strict, "strict")]
#[case(MissingMessagePolicy::FallbackStr, "fallback-str")]
fn missing_message_policy_serialization_round_trips(
    #[case] policy: MissingMessagePolicy,
    #[case] serialized: &str,
) {
    let config = RawI18nConfig {
        fallback_language: "en".to_string(),
        assets_dir: PathBuf::from("i18n"),
        fluent_feature: None,
        namespaces: None,
        domains: Vec::new(),
        missing_message_policy: policy,
        check_fallback_copies: true,
    };

    let source = toml::to_string(&config).expect("serialize");
    assert!(source.contains(&format!("missing_message_policy = \"{serialized}\"")));
    let round_trip: RawI18nConfig = toml::from_str(&source).expect("deserialize");
    assert_eq!(round_trip.missing_message_policy, policy);
}

#[test]
fn test_read_from_path_validates_additional_domains() {
    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("i18n.toml");
    fs::write(
        &config_path,
        r#"
fallback_language = "en"
assets_dir = "i18n"
domains = ["ui", "emails"]
"#,
    )
    .unwrap();

    let config = I18nConfig::read_from_path(&config_path).expect("valid domains");
    assert_eq!(
        config
            .domains
            .iter()
            .map(FluentDomain::as_str)
            .collect::<Vec<_>>(),
        ["ui", "emails"]
    );

    fs::write(
        &config_path,
        r#"
fallback_language = "en"
assets_dir = "i18n"
domains = ["ui/forms"]
"#,
    )
    .unwrap();
    assert!(matches!(
        I18nConfig::read_from_path(&config_path),
        Err(I18nConfigError::InvalidDomain { domain, .. }) if domain == "ui/forms"
    ));

    fs::write(
        &config_path,
        r#"
fallback_language = "en"
assets_dir = "i18n"
domains = ["ui", "ui"]
"#,
    )
    .unwrap();
    assert!(matches!(
        I18nConfig::read_from_path(&config_path),
        Err(I18nConfigError::DuplicateDomain { domain }) if domain == "ui"
    ));
}

#[test]
fn test_read_from_path_file_not_found() {
    let non_existent_path = Path::new("/non/existent/path/i18n.toml");
    let result = I18nConfig::read_from_path(non_existent_path);
    assert!(matches!(result, Err(I18nConfigError::NotFound)));
}

#[test]
fn test_read_from_path_invalid_toml() {
    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("i18n.toml");

    let invalid_config = r#"
fallback_language = "en"
[invalid_section]
assets_dir = "i18n"
"#;

    fs::write(&config_path, invalid_config).unwrap();

    let result = I18nConfig::read_from_path(&config_path);
    assert!(matches!(result, Err(I18nConfigError::ParseError(_))));
}

#[test]
fn test_read_from_path_rejects_noncanonical_fallback_language() {
    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("i18n.toml");

    write_toml(&config_path, &config_document("en-us", "i18n", None, None));

    let result = I18nConfig::read_from_path(&config_path);
    assert!(matches!(
        result,
        Err(I18nConfigError::NonCanonicalFallbackLanguageIdentifier { name, canonical })
            if name == "en-us" && canonical == "en-US"
    ));
}

#[test]
fn test_assets_dir_path() {
    let config = i18n_config("en-US", "locales");

    assert_eq!(config.assets_dir_path(), PathBuf::from("locales"));
}

#[test]
fn test_read_from_path_normalizes_assets_dir_inside_crate() {
    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("i18n.toml");

    write_toml(
        &config_path,
        &config_document("en", "assets/../i18n", None, None),
    );

    let config = I18nConfig::read_from_path(&config_path).expect("config should parse");

    assert_eq!(config.assets_dir, PathBuf::from("i18n"));
}

#[test]
fn test_read_from_path_rejects_assets_dir_outside_crate() {
    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("i18n.toml");

    for assets_dir in ["../outside/i18n", "/tmp/es-fluent-i18n"] {
        write_toml(&config_path, &config_document("en", assets_dir, None, None));

        let err =
            I18nConfig::read_from_path(&config_path).expect_err("assets_dir should be rejected");

        assert!(
            matches!(err, I18nConfigError::InvalidAssetsDir { ref path, .. } if path == assets_dir),
            "unexpected error for {assets_dir}: {err:?}"
        );
    }
}

#[test]
fn test_assets_dir_stays_in_its_own_package() {
    let temp_dir = TempDir::new().expect("create outer package directory");
    let root = temp_dir.path();
    fs::create_dir(root.join("nested")).expect("create nested package directory");
    for (manifest, name) in [("Cargo.toml", "outer"), ("nested/Cargo.toml", "nested")] {
        fs::write(
            root.join(manifest),
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n"),
        )
        .expect("write package manifest");
    }

    i18n_config("en", ".")
        .assets_dir_from_base(Some(root))
        .expect("allow assets at the owning package root");
    let error = i18n_config("en", "nested/i18n")
        .assets_dir_from_base(Some(root))
        .expect_err("reject assets inside a nested package");
    assert!(matches!(
        error,
        I18nConfigError::InvalidAssetsDir { path, reason }
            if path == "nested/i18n" && reason.contains("nested Cargo package")
    ));
}

#[test]
fn test_assets_dir_from_base_rejects_programmatic_escape() {
    let temp_dir = TempDir::new().unwrap();
    let escaping = i18n_config("en", "../outside/i18n");

    let err = escaping
        .assets_dir_from_base(Some(temp_dir.path()))
        .expect_err("escaping assets_dir should be rejected");

    assert!(matches!(
        err,
        I18nConfigError::InvalidAssetsDir { reason, .. }
            if reason.contains("inside the crate root")
    ));
}

#[cfg(unix)]
#[test]
fn test_assets_dir_from_base_rejects_symlink_escape() {
    let temp_dir = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    std::os::unix::fs::symlink(outside.path(), temp_dir.path().join("i18n"))
        .expect("create assets symlink");
    let config = i18n_config("en", "i18n");

    let err = config
        .assets_dir_from_base(Some(temp_dir.path()))
        .expect_err("symlinked assets_dir should be rejected");

    assert!(matches!(
        err,
        I18nConfigError::InvalidAssetsDir { path, reason }
            if path == "i18n" && reason.contains("inside the crate root")
    ));
}

#[cfg(unix)]
#[test]
fn test_assets_dir_from_base_rejects_symlinked_parent_escape() {
    let temp_dir = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    std::os::unix::fs::symlink(outside.path(), temp_dir.path().join("linked"))
        .expect("create parent symlink");
    let config = i18n_config("en", "linked/i18n");

    let err = config
        .assets_dir_from_base(Some(temp_dir.path()))
        .expect_err("assets_dir under symlinked parent should be rejected");

    assert!(matches!(
        err,
        I18nConfigError::InvalidAssetsDir { path, reason }
            if path == "linked/i18n" && reason.contains("inside the crate root")
    ));
}

#[cfg(unix)]
#[test]
fn test_assets_dir_from_base_rejects_in_crate_symlinked_assets_dir() {
    let temp_dir = TempDir::new().unwrap();
    fs::create_dir_all(temp_dir.path().join("real-i18n")).unwrap();
    std::os::unix::fs::symlink(
        temp_dir.path().join("real-i18n"),
        temp_dir.path().join("i18n"),
    )
    .expect("create assets symlink");
    let config = i18n_config("en", "i18n");

    let err = config
        .assets_dir_from_base(Some(temp_dir.path()))
        .expect_err("symlinked assets_dir should be rejected");

    assert!(matches!(
        err,
        I18nConfigError::InvalidAssetsDir { path, reason }
            if path == "i18n" && reason.contains("not symlinks")
    ));
}

#[cfg(unix)]
#[test]
fn test_assets_dir_from_base_rejects_in_crate_symlinked_parent() {
    let temp_dir = TempDir::new().unwrap();
    fs::create_dir_all(temp_dir.path().join("real-parent/i18n")).unwrap();
    std::os::unix::fs::symlink(
        temp_dir.path().join("real-parent"),
        temp_dir.path().join("linked"),
    )
    .expect("create parent symlink");
    let config = i18n_config("en", "linked/i18n");

    let err = config
        .assets_dir_from_base(Some(temp_dir.path()))
        .expect_err("assets_dir under symlinked parent should be rejected");

    assert!(matches!(
        err,
        I18nConfigError::InvalidAssetsDir { path, reason }
            if path == "linked/i18n" && reason.contains("not symlinks")
    ));
}

#[test]
fn test_fallback_language_id() {
    let config = i18n_config("en-US", "i18n");

    assert_eq!(config.fallback_language_id(), "en-US");
}

#[test]
fn test_fallback_language_identifier_success() {
    let config = i18n_config("en-US", "i18n");

    let lang = config.fallback_language_identifier().unwrap();

    assert_eq!(lang.to_string(), "en-US");
}

#[test]
fn test_raw_config_rejects_invalid_fallback_language() {
    let result = RawI18nConfig {
        fallback_language: "invalid-lang!".to_string(),
        assets_dir: PathBuf::from("i18n"),
        fluent_feature: None,
        namespaces: None,
        domains: Vec::new(),
        missing_message_policy: MissingMessagePolicy::Strict,
        check_fallback_copies: true,
    }
    .validate();

    assert!(matches!(
        result,
        Err(I18nConfigError::InvalidFallbackLanguageIdentifier { name, .. })
            if name == "invalid-lang!"
    ));
}

#[test]
fn test_raw_config_rejects_invalid_namespace() {
    let result = RawI18nConfig {
        fallback_language: "en".to_string(),
        assets_dir: PathBuf::from("i18n"),
        fluent_feature: None,
        namespaces: Some(vec!["../ui".to_string()]),
        domains: Vec::new(),
        missing_message_policy: MissingMessagePolicy::Strict,
        check_fallback_copies: true,
    }
    .validate();

    assert!(matches!(
        result,
        Err(I18nConfigError::InvalidNamespace { namespace, source })
            if namespace == "../ui"
                && source == NamespacePathError::CurrentOrParentSegment
    ));
}

#[test]
fn test_available_languages_collects_directories() {
    let temp_dir = TempDir::new().unwrap();
    let manifest_dir = temp_dir.path();
    let assets = manifest_dir.join("i18n");
    fs::create_dir(&assets).unwrap();
    fs::create_dir(assets.join("en")).unwrap();
    fs::create_dir(assets.join("en-US")).unwrap();
    fs::create_dir(assets.join("fr")).unwrap();
    fs::create_dir(assets.join("zh-Hans")).unwrap();
    fs::write(assets.join("README.txt"), "ignored file").unwrap();

    let config = i18n_config("en", "i18n");

    let languages = config
        .available_languages_from_base(Some(manifest_dir))
        .unwrap();

    let mut codes: Vec<String> = languages.into_iter().map(|lang| lang.to_string()).collect();
    codes.sort();

    assert_eq!(codes, vec!["en", "en-US", "fr", "zh-Hans"]);
}

#[test]
fn test_available_languages_allows_language_only() {
    let temp_dir = TempDir::new().unwrap();
    let manifest_dir = temp_dir.path();
    let assets = manifest_dir.join("i18n");
    fs::create_dir(&assets).unwrap();
    fs::create_dir(assets.join("en")).unwrap();

    let config = i18n_config("en", "i18n");

    let languages = config
        .available_languages_from_base(Some(manifest_dir))
        .unwrap();
    let codes: Vec<String> = languages.into_iter().map(|lang| lang.to_string()).collect();

    assert_eq!(codes, vec!["en"]);
}

#[test]
fn test_available_locale_names_reject_noncanonical_directory_names() {
    let temp_dir = TempDir::new().unwrap();
    let manifest_dir = temp_dir.path();
    let assets = manifest_dir.join("i18n");
    fs::create_dir(&assets).unwrap();
    fs::create_dir(assets.join("en-us")).unwrap();
    fs::create_dir(assets.join("fr")).unwrap();

    let config = i18n_config("en-US", "i18n");

    let locale_err = config
        .available_locale_names_from_base(Some(manifest_dir))
        .expect_err("noncanonical locale directories should fail");
    assert!(matches!(
        locale_err,
        I18nConfigError::NonCanonicalLanguageIdentifier { name, canonical }
            if name == "en-us" && canonical == "en-US"
    ));

    let language_err = config
        .available_languages_from_base(Some(manifest_dir))
        .expect_err("noncanonical locale directories should fail");
    assert!(matches!(
        language_err,
        I18nConfigError::NonCanonicalLanguageIdentifier { name, canonical }
            if name == "en-us" && canonical == "en-US"
    ));
}

#[test]
fn test_root_assets_ignore_crate_directories_when_discovering_locales() {
    let temp_dir = TempDir::new().unwrap();
    let manifest_dir = temp_dir.path();
    fs::create_dir(manifest_dir.join("en")).unwrap();
    fs::create_dir(manifest_dir.join("fr-FR")).unwrap();
    fs::create_dir(manifest_dir.join("bin")).unwrap();
    fs::create_dir(manifest_dir.join("dev")).unwrap();
    fs::create_dir(manifest_dir.join("doc")).unwrap();
    fs::create_dir(manifest_dir.join("lib")).unwrap();
    fs::create_dir(manifest_dir.join("man")).unwrap();
    fs::create_dir(manifest_dir.join("src")).unwrap();
    fs::create_dir(manifest_dir.join("target")).unwrap();
    fs::create_dir(manifest_dir.join(".git")).unwrap();

    let config = i18n_config("en", ".");

    let locale_names = config
        .available_locale_names_from_base(Some(manifest_dir))
        .expect("crate-root assets should ignore non-locale project directories");
    assert_eq!(locale_names, vec!["en", "fr-FR"]);

    let languages = config
        .available_languages_from_base(Some(manifest_dir))
        .expect("crate-root assets should ignore non-locale project directories");
    let language_names = languages
        .into_iter()
        .map(|language| language.to_string())
        .collect::<Vec<_>>();
    assert_eq!(language_names, vec!["en", "fr-FR"]);
}

#[test]
fn test_root_assets_still_reject_noncanonical_locale_directories() {
    let temp_dir = TempDir::new().unwrap();
    let manifest_dir = temp_dir.path();
    fs::create_dir(manifest_dir.join("en")).unwrap();
    fs::create_dir(manifest_dir.join("en-us")).unwrap();
    fs::create_dir(manifest_dir.join("src")).unwrap();

    let config = i18n_config("en", ".");

    let err = config
        .available_locale_names_from_base(Some(manifest_dir))
        .expect_err("noncanonical locale directories should still fail");
    assert!(matches!(
        err,
        I18nConfigError::NonCanonicalLanguageIdentifier { name, canonical }
            if name == "en-us" && canonical == "en-US"
    ));
}

#[test]
fn test_resolved_layout_helpers_delegate_to_underlying_config() {
    let temp_dir = TempDir::new().unwrap();
    fs::create_dir_all(temp_dir.path().join("i18n/en-US")).unwrap();
    fs::create_dir_all(temp_dir.path().join("i18n/fr")).unwrap();
    write_toml(
        &temp_dir.path().join("i18n.toml"),
        &config_document(
            "en-US",
            "i18n",
            Some(toml::Value::Array(vec![
                string_value("fluent"),
                string_value("i18n"),
            ])),
            Some(vec!["ui", "errors"]),
        ),
    );

    let layout = ResolvedI18nLayout::from_manifest_dir(temp_dir.path()).unwrap();
    assert_eq!(layout.fallback_language(), "en-US");
    assert_eq!(layout.locale_dir("fr"), temp_dir.path().join("i18n/fr"));
    assert_eq!(layout.fluent_features(), vec!["fluent", "i18n"]);
    let allowed_namespaces = layout
        .allowed_namespaces()
        .unwrap()
        .iter()
        .map(ResolvedNamespace::as_str)
        .collect::<Vec<_>>();
    assert_eq!(allowed_namespaces, vec!["ui", "errors"]);

    let mut locales = layout.available_locale_names().unwrap();
    locales.sort();
    assert_eq!(locales, vec!["en-US", "fr"]);

    let mut languages: Vec<_> = layout
        .available_languages()
        .unwrap()
        .into_iter()
        .map(|lang| lang.to_string())
        .collect();
    languages.sort();
    assert_eq!(languages, vec!["en-US", "fr"]);
}

#[test]
fn test_available_languages_and_locale_names_use_manifest_env() {
    let temp_dir = TempDir::new().unwrap();
    let assets_dir = temp_dir.path().join("i18n");
    fs::create_dir_all(assets_dir.join("en")).unwrap();
    fs::create_dir_all(assets_dir.join("fr")).unwrap();

    let config = i18n_config("en", "i18n");

    crate::test_utils::with_manifest_env(Some(temp_dir.path()), || {
        let mut locale_names = config.available_locale_names().unwrap();
        locale_names.sort();
        assert_eq!(locale_names, vec!["en", "fr"]);

        let mut languages: Vec<_> = config
            .available_languages()
            .unwrap()
            .into_iter()
            .map(|lang| lang.to_string())
            .collect();
        languages.sort();
        assert_eq!(languages, vec!["en", "fr"]);
    });
}

#[rstest]
#[case(
    Some(toml::Value::Array(vec![
        string_value("fluent"),
        string_value("i18n"),
    ])),
    Some(vec!["fluent", "i18n"]),
)]
#[case(None, None)]
fn test_fluent_feature_parsing(
    #[case] fluent_feature: Option<toml::Value>,
    #[case] expected: Option<Vec<&str>>,
) {
    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("i18n.toml");

    write_toml(
        &config_path,
        &config_document("en", "i18n", fluent_feature, None),
    );

    let config = I18nConfig::read_from_path(&config_path).unwrap();
    let actual = config.fluent_feature;
    let expected =
        expected.map(|values| values.into_iter().map(str::to_string).collect::<Vec<_>>());
    assert_eq!(actual, expected);
}

#[test]
fn test_check_fallback_copies_defaults_to_true_and_parses_false() {
    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("i18n.toml");

    write_toml(&config_path, &config_document("en", "i18n", None, None));
    let config = I18nConfig::read_from_path(&config_path).unwrap();
    assert!(config.check_fallback_copies);

    let mut disabled = table([
        ("fallback_language", string_value("en")),
        ("assets_dir", string_value("i18n")),
    ]);
    disabled.insert(
        "check_fallback_copies".to_string(),
        toml::Value::Boolean(false),
    );
    write_toml(&config_path, &toml::Value::Table(disabled));

    let config = I18nConfig::read_from_path(&config_path).unwrap();
    assert!(!config.check_fallback_copies);
}

#[test]
fn test_fluent_feature_requires_array_shape() {
    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("i18n.toml");

    write_toml(
        &config_path,
        &config_document("en", "i18n", Some(string_value("fluent")), None),
    );

    let error =
        I18nConfig::read_from_path(&config_path).expect_err("string fluent_feature is invalid");

    assert!(error.to_string().contains("Failed to parse config"));
}

#[test]
#[serial_test::serial(manifest)]
fn test_available_languages_uses_manifest_env_when_base_not_provided() {
    let temp_dir = TempDir::new().unwrap();
    let assets = temp_dir.path().join("i18n");
    fs::create_dir(&assets).unwrap();
    fs::create_dir(assets.join("en")).unwrap();

    let config = i18n_config("en", "i18n");

    let languages = crate::test_utils::with_manifest_env(Some(temp_dir.path()), || {
        config.available_languages()
    })
    .expect("available languages");
    assert_eq!(
        languages
            .into_iter()
            .map(|lang| lang.to_string())
            .collect::<Vec<_>>(),
        vec!["en"]
    );
}

#[test]
#[serial_test::serial(manifest)]
fn test_validate_assets_dir_reports_missing_and_non_directory() {
    let temp_dir = TempDir::new().unwrap();
    let config = i18n_config("en", "i18n");

    let missing = crate::test_utils::with_manifest_env(Some(temp_dir.path()), || {
        config.validate_assets_dir()
    });
    assert!(matches!(
        missing,
        Err(I18nConfigError::ReadError(err)) if err.kind() == std::io::ErrorKind::NotFound
    ));

    fs::write(temp_dir.path().join("i18n"), "not a directory").unwrap();
    let not_directory = crate::test_utils::with_manifest_env(Some(temp_dir.path()), || {
        config.validate_assets_dir()
    });
    assert!(matches!(
        not_directory,
        Err(I18nConfigError::ReadError(err)) if err.kind() == std::io::ErrorKind::InvalidInput
    ));
}

#[test]
fn test_available_languages_reports_missing_assets_directory_consistently() {
    let temp_dir = TempDir::new().unwrap();
    let config = i18n_config("en", "i18n");

    let err = config
        .available_languages_from_base(Some(temp_dir.path()))
        .expect_err("missing assets directory should fail");

    match err {
        I18nConfigError::ReadError(inner) => {
            assert_eq!(inner.kind(), std::io::ErrorKind::NotFound);
            assert!(inner.to_string().contains("Assets directory"));
            assert!(inner.to_string().contains("does not exist"));
        },
        other => panic!("expected read error, got {other:?}"),
    }
}

#[test]
fn test_manifest_dir_helper_methods() {
    let temp_dir = TempDir::new().unwrap();
    write_toml(
        &temp_dir.path().join("i18n.toml"),
        &config_document("en-US", "locales", None, None),
    );

    let config = I18nConfig::from_manifest_dir(temp_dir.path()).expect("config");
    assert_eq!(config.fallback_language_id(), "en-US");
    assert_eq!(config.assets_dir, PathBuf::from("locales"));

    let assets = I18nConfig::assets_dir_from_manifest_dir(temp_dir.path()).expect("assets");
    assert_eq!(assets, temp_dir.path().join("locales"));

    let output = I18nConfig::output_dir_from_manifest_dir(temp_dir.path()).expect("output");
    assert_eq!(output, temp_dir.path().join("locales/en-US"));
}

#[test]
fn test_available_languages_rejects_invalid_language_directory() {
    let temp_dir = TempDir::new().unwrap();
    let assets = temp_dir.path().join("i18n");
    fs::create_dir(&assets).unwrap();
    fs::create_dir(assets.join("invalid-lang!")).unwrap();

    let config = i18n_config("en", "i18n");

    let err = config
        .available_languages_from_base(Some(temp_dir.path()))
        .expect_err("invalid language directory must fail");
    assert!(matches!(
        err,
        I18nConfigError::InvalidLanguageIdentifier { name, .. } if name == "invalid-lang!"
    ));
}

#[test]
fn test_available_languages_accepts_variant_language_directory() {
    let temp_dir = TempDir::new().unwrap();
    let assets = temp_dir.path().join("i18n");
    fs::create_dir(&assets).unwrap();
    fs::create_dir(assets.join("en-oxendict")).unwrap();

    let config = i18n_config("en", "i18n");

    let languages = config
        .available_languages_from_base(Some(temp_dir.path()))
        .expect("variant language directory should be accepted");
    assert_eq!(
        languages,
        vec![
            "en-oxendict"
                .parse::<unic_langid::LanguageIdentifier>()
                .expect("language")
        ]
    );
}

#[test]
fn test_collect_language_entries_propagates_directory_iteration_errors() {
    let err = collect_language_entries(
        [Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "boom",
        ))],
        LanguageEntryMode::Strict,
    )
    .expect_err("directory iteration errors should not be dropped");

    assert!(matches!(
        err,
        I18nConfigError::ReadError(inner) if inner.kind() == std::io::ErrorKind::PermissionDenied
    ));
}

#[test]
fn test_fallback_language_identifier_accepts_variants() {
    let config = i18n_config("en-oxendict", "i18n");

    let language = config
        .fallback_language_identifier()
        .expect("variant fallback language should parse");
    assert_eq!(
        language,
        "en-oxendict"
            .parse::<unic_langid::LanguageIdentifier>()
            .expect("language")
    );
}

use super::*;

#[test]
fn loaded_dioxus_asset_i18n_localizes_selected_language() {
    let i18n = DioxusAssetI18n::new_with_loaded_modules(
        vec![loaded_module()],
        langid!("en"),
        LanguageSelectionPolicy::BestEffort,
    )
    .expect("initial language should load");

    assert_eq!(
        i18n.localize(static_key("test-app", "hello"), None),
        Some("Hello".to_string())
    );
    assert_eq!(i18n.requested_language(), langid!("en"));
    assert_eq!(
        i18n.localize(static_key("test-app", "hello"), None),
        Some("Hello".to_string())
    );
    assert!(i18n == i18n.clone());
    i18n.select_language(langid!("en"))
        .expect("selecting the active language should be a no-op");
    let mut looked_up = None;
    i18n.with_lookup(&mut |lookup| {
        looked_up = lookup(static_key("test-app", "hello"), None);
    });
    assert_eq!(looked_up, Some("Hello".to_string()));
    assert_eq!(i18n.localize_message(&TestMessage), "Hello");
}

struct TestFollower;

static FOLLOWER_DATA: ModuleData = ModuleData {
    name: "test-follower",
    owner: es_fluent_manager_core::__macro::static_domain("test-follower"),
    supported_languages: &[langid!("en"), langid!("en-US"), langid!("fr")],
    domains: &[ModuleDomain {
        domain: es_fluent_manager_core::__macro::static_domain("test-follower"),
        namespaces: &[],
    }],
};

inventory::submit! { &TestFollower as &dyn es_fluent_manager_core::I18nModuleRegistration }

impl es_fluent_manager_core::I18nModuleDescriptor for TestFollower {
    fn data(&self) -> &'static ModuleData {
        &FOLLOWER_DATA
    }
}

impl es_fluent_manager_core::I18nModule for TestFollower {
    fn contributes_to_language_selection(&self) -> bool {
        false
    }

    fn create_localizer(
        &self,
        lang: &LanguageIdentifier,
    ) -> Result<Box<dyn es_fluent_manager_core::Localizer>, LocalizationError> {
        let localizer =
            es_fluent_manager_core::ModuleLocalizer::new(&FOLLOWER_DATA, lang, |candidate| {
                let source = if *candidate == langid!("en-US") {
                    "greeting = Howdy"
                } else if *candidate == langid!("fr") {
                    "greeting = Bonjour"
                } else {
                    "greeting = Hello\nparent-label = English label"
                };
                Ok(vec![(
                    ResourceKey::from_static_path("test-follower"),
                    resource(source),
                )])
            })?;
        Ok(Box::new(localizer))
    }
}

#[test]
fn loaded_dioxus_asset_i18n_localizes_runtime_follower_messages() {
    let i18n = DioxusAssetI18n::new_with_loaded_modules(
        vec![loaded_multilingual_module()],
        langid!("en-US"),
        LanguageSelectionPolicy::BestEffort,
    )
    .expect("initial language should load");

    for (tag, greeting, parent_label) in [
        (langid!("en-US"), "Howdy", Some("English label")),
        (langid!("fr"), "Bonjour", None),
    ] {
        i18n.select_language(tag.clone()).expect("select language");
        assert_eq!(i18n.requested_language(), tag);
        for (key, expected) in [
            ("greeting", Some(greeting)),
            ("parent-label", parent_label),
            ("missing-message", None),
        ] {
            let key = static_key("test-follower", key);
            assert_eq!(i18n.localize(key, None).as_deref(), expected);
            i18n.with_lookup(&mut |lookup| assert_eq!(lookup(key, None).as_deref(), expected));
        }
    }
}

#[test]
fn loaded_dioxus_asset_i18n_reports_initial_language_errors() {
    let error = match DioxusAssetI18n::new_with_loaded_modules(
        vec![loaded_module()],
        langid!("de"),
        LanguageSelectionPolicy::BestEffort,
    ) {
        Ok(_) => panic!("unsupported language should fail"),
        Err(error) => error,
    };

    assert!(matches!(
        error,
        DioxusAssetLoadError::LanguageSelection { .. }
    ));
    assert!(error.resource_errors().is_empty());
    assert!(
        error
            .to_string()
            .contains("failed to select the requested language")
    );
    assert!(error.source().is_some());
}

#[test]
fn dioxus_asset_load_error_reports_discovery_details() {
    let error = DioxusAssetLoadError::ModuleDiscovery(Arc::from([]));

    assert!(error.resource_errors().is_empty());
    assert!(
        error
            .to_string()
            .contains("failed strict i18n module discovery")
    );
    assert!(error.source().is_none());
}

#[test]
fn localizer_uses_language_fallbacks() {
    let i18n = DioxusAssetI18n::new_with_loaded_modules(
        vec![loaded_fallback_module()],
        langid!("en-US"),
        LanguageSelectionPolicy::BestEffort,
    )
    .expect("fallback language should load");

    assert_eq!(i18n.requested_language(), langid!("en-US"));
    assert_eq!(
        i18n.localize(static_key("fallback-app", "fallback"), None),
        Some("English fallback".to_string())
    );
}

#[test]
fn strict_selection_rejects_partial_module_failures() {
    let i18n = DioxusAssetI18n::new_with_loaded_modules(
        vec![
            loaded_module_for_language(langid!("en"), "hello = Hello"),
            loaded_module_for_language(langid!("fr"), "hello = Bonjour"),
        ],
        langid!("en"),
        LanguageSelectionPolicy::BestEffort,
    )
    .expect("best effort should accept one selected module");

    assert!(i18n.select_language_strict(langid!("en")).is_err());
    i18n.select_language(langid!("fr"))
        .expect("best effort should switch to fr");
    assert_eq!(i18n.requested_language(), langid!("fr"));
}

#[test]
fn bundle_assembly_errors_are_returned_for_initial_locale() {
    let error = es_fluent_manager_core::I18nModule::create_localizer(
        &duplicate_resource_module(),
        &langid!("en"),
    )
    .err()
    .expect("duplicate messages should fail the initial bundle");

    assert!(!matches!(error, LocalizationError::LanguageNotSupported(_)));
}

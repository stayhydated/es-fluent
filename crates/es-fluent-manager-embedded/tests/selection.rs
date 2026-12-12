use es_fluent::{
    FluentLocalizer as _, FluentLocalizerExt as _, FluentMessage, FluentMessageLookup,
    registry::StaticFluentMessageKey,
};
use es_fluent_manager_core::{
    __macro::{
        static_domain, static_entry_id, static_message_key, static_message_key_with_fallback,
    },
    EmbeddedI18nModule, EmbeddedLanguage, EmbeddedResource, I18nModuleRegistration, ModuleData,
    ModuleDomain,
};
use es_fluent_manager_embedded::{__inventory, EmbeddedI18n, EmbeddedModules, LocalizationError};
use unic_langid::langid;

static APP_EN: [EmbeddedResource; 1] = [EmbeddedResource::new(
    "app",
    "app.ftl",
    true,
    b"hello = Hello",
)];
static APP_FR: [EmbeddedResource; 1] = [EmbeddedResource::new(
    "app",
    "app.ftl",
    true,
    b"hello = Bonjour",
)];
static EXTRA_EN: [EmbeddedResource; 1] = [EmbeddedResource::new(
    "extra",
    "extra.ftl",
    true,
    b"hello = Hi",
)];
static APP_DATA: ModuleData = ModuleData {
    name: "app",
    owner: static_domain("app"),
    supported_languages: &[langid!("en"), langid!("fr")],
    domains: &[ModuleDomain {
        domain: static_domain("app"),
        namespaces: &[],
    }],
};
static APP_LANGUAGES: &[EmbeddedLanguage] = &[
    EmbeddedLanguage {
        language: langid!("en"),
        resources: &APP_EN,
    },
    EmbeddedLanguage {
        language: langid!("fr"),
        resources: &APP_FR,
    },
];
static APP: EmbeddedI18nModule = EmbeddedI18nModule::new(&APP_DATA, APP_LANGUAGES);
static EXTRA_DATA: ModuleData = ModuleData {
    name: "extra",
    owner: static_domain("extra"),
    supported_languages: &[langid!("en")],
    domains: &[ModuleDomain {
        domain: static_domain("extra"),
        namespaces: &[],
    }],
};
static EXTRA_LANGUAGES: &[EmbeddedLanguage] = &[EmbeddedLanguage {
    language: langid!("en"),
    resources: &EXTRA_EN,
}];
static EXTRA: EmbeddedI18nModule = EmbeddedI18nModule::new(&EXTRA_DATA, EXTRA_LANGUAGES);
__inventory::submit!(&APP as &dyn I18nModuleRegistration);
__inventory::submit!(&EXTRA as &dyn I18nModuleRegistration);

const APP_HELLO: StaticFluentMessageKey =
    static_message_key("app", static_domain("app"), static_entry_id("hello"));
const EXTRA_HELLO: StaticFluentMessageKey = static_message_key_with_fallback(
    "extra",
    static_domain("extra"),
    static_entry_id("hello"),
    "extra_hello",
);

struct Greetings;

impl FluentMessage for Greetings {
    fn to_fluent_string_with(&self, lookup: &mut FluentMessageLookup<'_>) -> String {
        format!(
            "{} / {}",
            lookup(APP_HELLO, None),
            lookup(EXTRA_HELLO, None)
        )
    }
}

#[test]
fn partial_support_and_retries_match_the_switchable_context() {
    let modules = EmbeddedModules::try_discover().unwrap();
    let shared = EmbeddedI18n::try_new_with_language_strict(langid!("en")).unwrap();
    let english = modules.for_language_strict(langid!("en")).unwrap();

    for _ in 0..2 {
        std::assert_matches!(
            modules.for_language_strict(langid!("fr")).err(),
            Some(LocalizationError::LanguageNotSupported(lang)) if lang == langid!("fr")
        );
        assert!(shared.select_language_strict(langid!("fr")).is_err());
        let french = modules.for_language(langid!("fr")).unwrap();
        shared.select_language(langid!("fr")).unwrap();
        assert_eq!(french.localize(APP_HELLO, None).as_deref(), Some("Bonjour"));
        assert_eq!(french.localize(EXTRA_HELLO, None), None);
        assert_eq!(french.localize_message(&Greetings), "Bonjour / extra_hello");
        assert_eq!(french.try_localize_message(&Greetings), None);
        assert_eq!(
            french.localize_message(&Greetings),
            shared.localize_message(&Greetings)
        );
        assert_eq!(english.localize_message(&Greetings), "Hello / Hi");
    }
}

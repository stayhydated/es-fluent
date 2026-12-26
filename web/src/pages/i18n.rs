use es_fluent::{
    EsFluent,
    unic_langid::{LanguageIdentifier, langid},
};
use es_fluent_manager_core::I18nModuleDescriptor as _;
use stayhydated_dioxus::{locale, select::SelectItem};

es_fluent_manager_dioxus::define_i18n_module!();

pub(crate) const INITIAL_LANGUAGE: LanguageIdentifier = langid!("en-US");

pub(crate) fn demo_languages() -> Vec<SelectItem<LanguageIdentifier>> {
    let languages = dioxus_i18n_asset_module().data().supported_languages;
    locale::items(languages.iter().cloned())
}

#[derive(Clone, Copy, Debug, EsFluent)]
pub(crate) enum EmberEchoCopy {
    RestaurantName,
    Kicker,
    Title,
    Manifesto,
    SignatureName,
    SignatureDescription,
    RivalryClaim,
    SelectLabel,
    ImageAlt,
    DoughTitle,
    DoughBody,
    FireTitle,
    FireBody,
    FinishTitle,
    FinishBody,
}

#[derive(Debug, EsFluent)]
pub(crate) struct CourtyardLocaleStatus<'a> {
    pub(crate) locale: &'a str,
}

#[derive(Debug, EsFluent)]
pub(crate) struct CourtyardWelcome<'a> {
    pub(crate) guest: &'a str,
}

#[derive(Debug, EsFluent)]
pub(crate) struct PiesAtDusk {
    pub(crate) count: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_fluent_manager_dioxus::{DioxusAssetI18n, LanguageSelectionPolicy};

    #[test]
    fn demo_picker_switches_the_courtyard_language_and_keeps_native_option_labels() {
        let i18n = futures::executor::block_on(DioxusAssetI18n::load_discovered_modules(
            INITIAL_LANGUAGE,
            LanguageSelectionPolicy::Strict,
        ))
        .unwrap();
        assert_eq!(i18n.requested_language(), langid!("en-US"));
        for (language, title) in [
            (
                langid!("en-US"),
                "The crust crackleth. The courtyard answereth.",
            ),
            (langid!("fr-FR"), "La croûte crépite. La cour répond."),
            (langid!("zh-CN"), "饼边噼啪作响，暮色小院轻声回应。"),
        ] {
            i18n.select_language_strict(language.clone()).unwrap();
            assert_eq!(i18n.requested_language(), language);
            assert_eq!(i18n.localize_message(&EmberEchoCopy::Title), title);
            assert_eq!(
                demo_languages()
                    .into_iter()
                    .map(|option| (option.value, option.label))
                    .collect::<Vec<_>>(),
                [
                    (langid!("en-US"), "English".to_owned()),
                    (langid!("fr-FR"), "Français".to_owned()),
                    (langid!("zh-CN"), "中文".to_owned()),
                ],
            );
        }
    }
}

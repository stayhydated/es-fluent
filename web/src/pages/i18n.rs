use es_fluent::EsFluent;
use iso_types::{IntoEnumIterator as _, iso_locale};
use stayhydated_dioxus::{locale, select::SelectItem};

es_fluent_manager_dioxus::define_i18n_module!();

#[iso_locale]
pub(crate) enum DemoLanguage {}

pub(crate) fn demo_languages() -> Vec<SelectItem<DemoLanguage>> {
    locale::items(DemoLanguage::iter())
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
    use es_fluent::unic_langid::langid;
    use es_fluent_manager_dioxus::{DioxusAssetI18n, LanguageSelectionPolicy};

    #[test]
    fn demo_picker_switches_the_courtyard_language_and_keeps_native_option_labels() {
        let i18n = futures::executor::block_on(DioxusAssetI18n::load_discovered_modules(
            DemoLanguage::default(),
            LanguageSelectionPolicy::Strict,
        ))
        .unwrap();
        assert_eq!(i18n.requested_language(), langid!("en-US"));
        for (tag, title) in [
            ("en-US", "The crust crackleth. The courtyard answereth."),
            ("fr-FR", "La croûte crépite. La cour répond."),
            ("zh-CN", "饼边噼啪作响，暮色小院轻声回应。"),
        ] {
            let language = tag.parse::<DemoLanguage>().unwrap();
            i18n.select_language(language).unwrap();
            assert_eq!(i18n.requested_language().to_string(), tag);
            assert_eq!(
                DemoLanguage::try_from(&i18n.requested_language()).unwrap(),
                language
            );
            assert_eq!(i18n.localize_message(&EmberEchoCopy::Title), title);
            assert_eq!(
                demo_languages()
                    .into_iter()
                    .map(|option| (option.value.code(), option.label))
                    .collect::<Vec<_>>(),
                [
                    ("en-US", "English".to_owned()),
                    ("fr-FR", "Français".to_owned()),
                    ("zh-CN", "中文".to_owned()),
                ],
            );
        }
    }
}

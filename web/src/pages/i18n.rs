use es_fluent::EsFluent;
use es_fluent::unic_langid::{LanguageIdentifier, langid};

es_fluent_manager_dioxus::define_i18n_module!();

#[derive(Clone, Copy, Debug, Default, Eq, EsFluent, PartialEq)]
pub(crate) enum DemoLanguage {
    #[default]
    EnUs,
    FrFr,
    ZhCn,
}

impl DemoLanguage {
    pub(crate) const ALL: [Self; 3] = [Self::EnUs, Self::FrFr, Self::ZhCn];

    pub(crate) fn for_language(id: &LanguageIdentifier) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| LanguageIdentifier::from(*language) == *id)
    }
}

impl From<DemoLanguage> for LanguageIdentifier {
    fn from(language: DemoLanguage) -> Self {
        match language {
            DemoLanguage::EnUs => langid!("en-US"),
            DemoLanguage::FrFr => langid!("fr-FR"),
            DemoLanguage::ZhCn => langid!("zh-CN"),
        }
    }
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
    fn demo_picker_switches_the_courtyard_language_and_keeps_english_option_labels() {
        let i18n = futures::executor::block_on(DioxusAssetI18n::load_discovered_modules(
            DemoLanguage::default(),
            LanguageSelectionPolicy::Strict,
        ))
        .unwrap();
        assert_eq!(i18n.requested_language(), langid!("en-US"));
        for (language, (tag, title)) in DemoLanguage::ALL.into_iter().zip([
            ("en-US", "The crust crackleth. The courtyard answereth."),
            ("fr-FR", "La croûte crépite. La cour répond."),
            ("zh-CN", "饼边噼啪作响，暮色小院轻声回应。"),
        ]) {
            i18n.select_language(language).unwrap();
            assert_eq!(i18n.requested_language().to_string(), tag);
            assert_eq!(
                DemoLanguage::for_language(&i18n.requested_language()),
                Some(language)
            );
            assert_eq!(i18n.localize_message(&EmberEchoCopy::Title), title);
            assert_eq!(
                DemoLanguage::ALL.map(|option| i18n.localize_message(&option)),
                ["American English", "French (France)", "Chinese (China)"],
            );
        }
    }
}

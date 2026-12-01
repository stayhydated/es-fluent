use es_fluent::{
    EsFluent,
    unic_langid::{LanguageIdentifier, langid},
};
use icu_locale::{LanguageIdentifier as IcuLanguageIdentifier, Locale, LocaleCanonicalizer};
use std::{fmt, str::FromStr};
use strum::{
    EnumCount, EnumIter, FromRepr, IntoEnumIterator as _, IntoStaticStr, ParseError, VariantArray,
};

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    EnumCount,
    EnumIter,
    Eq,
    EsFluent,
    FromRepr,
    Hash,
    IntoStaticStr,
    PartialEq,
    VariantArray,
)]
#[strum(const_into_str)]
pub enum Languages {
    #[default]
    #[strum(to_string = "en")]
    En,
    #[strum(to_string = "fr-FR")]
    FrFr,
    #[strum(to_string = "zh-CN")]
    ZhCn,
}

impl Languages {
    pub const fn code(self) -> &'static str {
        self.into_str()
    }

    pub const fn english_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::FrFr => "French (France)",
            Self::ZhCn => "Chinese (China)",
        }
    }

    pub fn next(self) -> Self {
        Self::from_repr((self as usize + 1) % Self::COUNT)
            .expect("wrapped ordinal is within the configured locales")
    }
}

impl fmt::Display for Languages {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.english_name())
    }
}

impl From<Languages> for LanguageIdentifier {
    fn from(language: Languages) -> Self {
        match language {
            Languages::En => langid!("en"),
            Languages::FrFr => langid!("fr-FR"),
            Languages::ZhCn => langid!("zh-CN"),
        }
    }
}

impl From<&Languages> for LanguageIdentifier {
    fn from(language: &Languages) -> Self {
        (*language).into()
    }
}

impl From<Languages> for IcuLanguageIdentifier {
    fn from(language: Languages) -> Self {
        language.code().parse().expect("valid demo locale")
    }
}

impl From<&Languages> for IcuLanguageIdentifier {
    fn from(language: &Languages) -> Self {
        (*language).into()
    }
}

impl TryFrom<IcuLanguageIdentifier> for Languages {
    type Error = ParseError;

    fn try_from(id: IcuLanguageIdentifier) -> Result<Self, Self::Error> {
        let mut locale = Locale::from(id);
        LocaleCanonicalizer::new_extended().canonicalize(&mut locale);
        let canonical = locale.id.to_string();
        Self::iter()
            .find(|language| language.code() == canonical)
            .ok_or(ParseError::VariantNotFound)
    }
}

impl TryFrom<&IcuLanguageIdentifier> for Languages {
    type Error = ParseError;

    fn try_from(id: &IcuLanguageIdentifier) -> Result<Self, Self::Error> {
        id.clone().try_into()
    }
}

impl FromStr for Languages {
    type Err = ParseError;

    fn from_str(tag: &str) -> Result<Self, Self::Err> {
        tag.parse::<IcuLanguageIdentifier>()
            .map_err(|_| ParseError::VariantNotFound)?
            .try_into()
    }
}

impl TryFrom<&LanguageIdentifier> for Languages {
    type Error = ParseError;

    fn try_from(id: &LanguageIdentifier) -> Result<Self, Self::Error> {
        id.to_string().parse()
    }
}

impl TryFrom<LanguageIdentifier> for Languages {
    type Error = ParseError;

    fn try_from(id: LanguageIdentifier) -> Result<Self, Self::Error> {
        Self::try_from(&id)
    }
}

#[cfg(all(test, feature = "embedded"))]
mod tests {
    use super::*;
    use es_fluent::FluentLocalizerExt as _;
    use es_fluent_manager_embedded::EmbeddedI18n;

    #[test]
    fn demo_cycles_through_the_registered_locales_and_labels() {
        let mut language = Languages::default();
        let i18n = EmbeddedI18n::try_new_with_language(language).unwrap();
        for (tag, label) in [
            ("en", "English"),
            ("fr-FR", "French (France)"),
            ("zh-CN", "Chinese (China)"),
        ] {
            let id: LanguageIdentifier = language.into();
            assert_eq!(id.to_string(), tag);
            assert_eq!(Languages::try_from(&id), Ok(language));
            i18n.select_language(language).unwrap();
            assert_eq!(i18n.localize_message(&language), label);
            assert_eq!(language.english_name(), label);
            language = language.next();
        }
        assert_eq!(language, Languages::default());
        assert!("en-US".parse::<Languages>().is_err());
    }
}

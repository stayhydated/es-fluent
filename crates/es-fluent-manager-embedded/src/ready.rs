use crate::{EmbeddedInitError, LocalizationError};
use es_fluent::{
    FluentArgs, FluentLocalizer, FluentLocalizerExt, FluentLocalizerLookup, FluentMessage,
    registry::StaticFluentMessageKey,
};
use es_fluent_manager_core::{
    DiscoveredRuntimeI18nModules, FluentManager, LanguageSelectionPolicy,
};
use std::sync::Arc;
use unic_langid::LanguageIdentifier;

/// Validated embedded modules that can be reused across requests or languages.
///
/// Discovery alone doesn't select a language, so these modules can't render messages.
///
/// ```compile_fail,E0277
/// use es_fluent::FluentLocalizer;
/// use es_fluent_manager_embedded::EmbeddedModules;
///
/// fn render(_: &impl FluentLocalizer) {}
/// let modules = EmbeddedModules::try_discover().unwrap();
/// render(&modules);
/// ```
#[derive(Clone)]
pub struct EmbeddedModules(DiscoveredRuntimeI18nModules);

impl EmbeddedModules {
    /// Discovers linked runtime modules using the same validation as
    /// [`EmbeddedI18n::try_new`](crate::EmbeddedI18n::try_new).
    pub fn try_discover() -> Result<Self, EmbeddedInitError> {
        FluentManager::try_discover_runtime_modules()
            .map(Self)
            .map_err(EmbeddedInitError::ModuleDiscovery)
    }

    /// Builds an independent handle using best-effort selection. At least one
    /// application module must support the language. Unsupported modules are
    /// skipped, and other errors propagate.
    ///
    /// Each call builds fresh localizers. You can retry after an error without
    /// affecting any previously returned handle.
    pub fn for_language(
        &self,
        lang: impl Into<LanguageIdentifier>,
    ) -> Result<ReadyEmbeddedI18n, LocalizationError> {
        self.select(lang.into(), LanguageSelectionPolicy::BestEffort)
    }

    /// Like [`Self::for_language`], but fails if any runtime module rejects the language.
    pub fn for_language_strict(
        &self,
        lang: impl Into<LanguageIdentifier>,
    ) -> Result<ReadyEmbeddedI18n, LocalizationError> {
        self.select(lang.into(), LanguageSelectionPolicy::Strict)
    }

    fn select(
        &self,
        lang: LanguageIdentifier,
        policy: LanguageSelectionPolicy,
    ) -> Result<ReadyEmbeddedI18n, LocalizationError> {
        let manager = FluentManager::from_discovered_modules(&self.0);
        manager.select_language_with_policy(&lang, policy)?;
        Ok(ReadyEmbeddedI18n(Arc::new(manager)))
    }
}

/// A fixed-language renderer returned after successful [`EmbeddedModules`] selection.
///
/// Clones keep the same language. Selection leaves each package's missing-message
/// policy in effect. Use [`EmbeddedI18n`](crate::EmbeddedI18n) for shared locale switching.
///
/// Require this type at a render boundary to catch an omitted selection.
///
/// ```compile_fail,E0308
/// use es_fluent_manager_embedded::{EmbeddedI18n, ReadyEmbeddedI18n};
///
/// fn render(_: &ReadyEmbeddedI18n) {}
/// let unselected = EmbeddedI18n::try_new().unwrap();
/// render(&unselected);
/// ```
#[derive(Clone)]
pub struct ReadyEmbeddedI18n(Arc<FluentManager>);

impl ReadyEmbeddedI18n {
    /// Renders a typed message in the selected language.
    pub fn localize_message<T: FluentMessage + ?Sized>(&self, message: &T) -> String {
        FluentLocalizerExt::localize_message(self, message)
    }
}

impl FluentLocalizer for ReadyEmbeddedI18n {
    fn localize<'a>(
        &self,
        key: StaticFluentMessageKey,
        args: Option<&FluentArgs<'a>>,
    ) -> Option<String> {
        self.0.localize(key, args)
    }

    fn with_lookup(&self, f: &mut dyn FnMut(&mut FluentLocalizerLookup<'_>)) {
        self.0.with_lookup(f);
    }
}

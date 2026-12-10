//! This module provides types for representing FTL variants and type information.

#[doc(hidden)]
pub use es_fluent_shared::registry::__macro;
pub use es_fluent_shared::registry::{
    FtlScope, FtlTypeInfo, FtlVariant, NamespaceRule, StaticFluentArgumentName, StaticFluentDomain,
    StaticFluentEntryId, StaticFluentMessageKey, StaticFluentVariantKey,
};
pub use es_fluent_shared::source::{SourceFile, SourceLine, SourceLocation};

/// Registration emitted by derives that also participate in CLI inventory export.
#[doc(hidden)]
#[derive(Debug)]
pub struct __FtlRegistrationV2(&'static FtlTypeInfo);

#[doc(hidden)]
pub const fn __register_ftl_v2(info: &'static FtlTypeInfo) -> __FtlRegistrationV2 {
    __FtlRegistrationV2(info)
}

inventory::collect!(__FtlRegistrationV2);

/// Returns an iterator over all registered FTL type infos.
pub fn get_all_ftl_type_infos() -> impl Iterator<Item = &'static FtlTypeInfo> {
    inventory::iter::<__FtlRegistrationV2>().map(|r| r.0)
}

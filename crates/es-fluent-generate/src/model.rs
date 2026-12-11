use crate::formatting;
use es_fluent_shared::fluent::{FluentArgumentName, FluentEntryId};
use es_fluent_shared::inventory::{InventoryType, InventoryVariant};
use es_fluent_shared::namer::FluentKey;
use es_fluent_shared::{EsFluentError, EsFluentResult};

/// Internal owned variant model used during merge and generation.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct OwnedVariant {
    pub(crate) name: String,
    pub(crate) ftl_key: FluentEntryId,
    pub(crate) args: Vec<FluentArgumentName>,
}

impl OwnedVariant {
    #[cfg(test)]
    pub(crate) fn new(
        name: impl Into<String>,
        ftl_key: impl Into<String>,
        args: impl IntoIterator<Item = impl Into<String>>,
    ) -> EsFluentResult<Self> {
        let ftl_key = ftl_key.into();
        let entry_id = FluentEntryId::try_new(ftl_key.clone()).map_err(|err| {
            EsFluentError::invalid_fluent_identifier(ftl_key.clone(), err.to_string())
        })?;
        let args = args
            .into_iter()
            .map(|arg| {
                let arg = arg.into();
                FluentArgumentName::try_new(arg.clone())
                    .map_err(|err| EsFluentError::invalid_fluent_identifier(arg, err.to_string()))
            })
            .collect::<EsFluentResult<Vec<_>>>()?;

        Ok(Self {
            name: name.into(),
            ftl_key: entry_id,
            args,
        })
    }

    fn from_inventory(variant: &InventoryVariant) -> Self {
        Self {
            name: variant.name.clone(),
            ftl_key: variant.key.clone(),
            args: variant.arguments.clone(),
        }
    }

    pub(crate) fn entry_id(&self) -> &FluentEntryId {
        &self.ftl_key
    }

    pub(crate) fn is_label(&self) -> bool {
        self.entry_id().as_str().ends_with(FluentKey::LABEL_SUFFIX)
    }
}

/// Internal owned type info model used during merge and generation.
#[derive(Clone, Debug)]
pub(crate) struct OwnedTypeInfo {
    pub(crate) type_name: String,
    pub(crate) variants: Vec<OwnedVariant>,
}

impl OwnedTypeInfo {
    pub(crate) fn from_inventory(info: &InventoryType) -> Self {
        Self {
            type_name: info.name.clone(),
            variants: info
                .variants
                .iter()
                .map(OwnedVariant::from_inventory)
                .collect(),
        }
    }
}

/// Compare two type infos, putting label entries first.
pub(crate) fn compare_type_infos(a: &OwnedTypeInfo, b: &OwnedTypeInfo) -> std::cmp::Ordering {
    let a_is_label = a.variants.iter().any(OwnedVariant::is_label);
    let b_is_label = b.variants.iter().any(OwnedVariant::is_label);

    formatting::compare_with_label_priority(a_is_label, &a.type_name, b_is_label, &b.type_name)
}

pub(crate) fn validate_no_duplicate_ftl_keys(items: &[&InventoryType]) -> EsFluentResult<()> {
    use std::collections::{BTreeMap, btree_map::Entry};

    let mut seen = BTreeMap::new();
    for &info in items {
        for variant in &info.variants {
            match seen.entry(&variant.key) {
                Entry::Vacant(entry) => {
                    entry.insert((info, variant));
                },
                Entry::Occupied(entry) => {
                    let (first_info, first_variant) = entry.get();
                    return Err(EsFluentError::duplicate_generated_ftl_key(
                        entry.key().as_str(),
                        first_info.source_description_for(first_variant),
                        info.source_description_for(variant),
                    ));
                },
            }
        }
    }

    Ok(())
}

pub(crate) fn validate_no_duplicate_ftl_keys_per_domain(
    crate_name: &str,
    items: &[&InventoryType],
) -> EsFluentResult<()> {
    use std::collections::BTreeMap;

    let mut domains: BTreeMap<&str, Vec<&InventoryType>> = BTreeMap::new();
    for item in items {
        domains
            .entry(
                item.domain
                    .as_ref()
                    .map_or(crate_name, |domain| domain.as_str()),
            )
            .or_default()
            .push(*item);
    }
    for domain_items in domains.values() {
        validate_no_duplicate_ftl_keys(domain_items)?;
    }
    Ok(())
}

/// Merge duplicate `InventoryType` entries into a stable owned representation.
pub(crate) fn merge_ftl_type_infos(items: &[&InventoryType]) -> EsFluentResult<Vec<OwnedTypeInfo>> {
    use std::collections::BTreeMap;

    validate_no_duplicate_ftl_keys(items)?;

    let mut grouped: BTreeMap<String, Vec<OwnedVariant>> = BTreeMap::new();

    for item in items {
        let owned = OwnedTypeInfo::from_inventory(item);
        grouped
            .entry(owned.type_name)
            .or_default()
            .extend(owned.variants);
    }

    Ok(grouped
        .into_iter()
        .map(|(type_name, mut variants)| {
            variants.sort_by(|a, b| {
                let a_is_label = a.is_label();
                let b_is_label = b.is_label();
                formatting::compare_with_label_priority(a_is_label, &a.name, b_is_label, &b.name)
            });

            OwnedTypeInfo {
                type_name,
                variants,
            }
        })
        .collect())
}

//! Owned derive inventory and the collection protocol shared with CLI tooling.

use crate::fluent::{FluentArgumentName, FluentDomain, FluentEntryId};
use crate::meta::TypeKind;
use crate::namespace::{NamespacePathError, NamespaceRule, ResolvedNamespace};
use crate::registry::FtlTypeInfo;
use crate::source::{SourceFile, SourceLine};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const COLLECTION_ENV: &str = "ES_FLUENT_INVENTORY_COLLECTION";
pub const EXPORT_DIR_ENV: &str = "ES_FLUENT_INVENTORY_EXPORT_DIR";
pub const EXPORT_ENV: &str = "ES_FLUENT_INVENTORY_EXPORT";
pub const EXPORT_FILE: &str = "es-fluent-inventory.jsonl";
pub const FORMAT: u32 = 2;

/// The build helper writes this before rustc expands any derives for the unit.
#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExportReceipt {
    pub format: u32,
    pub collection: String,
    pub package: String,
    pub manifest_dir: PathBuf,
}

/// An owned record for one type emitted by a derive macro.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct InventoryType {
    pub kind: TypeKind,
    pub name: String,
    pub domain: Option<FluentDomain>,
    pub namespace: Option<NamespaceRule>,
    pub file: Option<SourceFile>,
    pub variants: Vec<InventoryVariant>,
}

/// A generated Fluent entry and its arguments and source line.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct InventoryVariant {
    pub name: String,
    pub key: FluentEntryId,
    pub arguments: Vec<FluentArgumentName>,
    pub line: SourceLine,
}

impl InventoryType {
    /// Resolves the namespace within the package that produced this record.
    ///
    /// # Errors
    ///
    /// Returns an error when the rule produces an invalid resource path.
    pub fn try_resolved_namespace(
        &self,
        manifest_dir: &Path,
    ) -> Result<Option<ResolvedNamespace>, NamespacePathError> {
        let file = self.file.as_ref().map_or("", SourceFile::as_str);
        self.namespace
            .as_ref()
            .map(|rule| rule.try_resolve(file, Some(manifest_dir)))
            .transpose()
    }

    pub fn resolved_namespace(&self, manifest_dir: &Path) -> Option<String> {
        let file = self.file.as_ref().map_or("", SourceFile::as_str);
        self.namespace
            .as_ref()
            .map(|rule| rule.resolve(file, Some(manifest_dir)))
    }

    pub fn source_description_for(&self, variant: &InventoryVariant) -> String {
        let item = format!("type '{}' variant '{}'", self.name, variant.name);
        match self.file.as_ref() {
            Some(file) => format!("{item} at {file}:{}", variant.line),
            None => format!("{item} at line {}", variant.line),
        }
    }
}

impl From<&FtlTypeInfo> for InventoryType {
    fn from(info: &FtlTypeInfo) -> Self {
        Self {
            kind: *info.type_kind(),
            name: info.type_name().to_string(),
            domain: info.domain().map(|domain| domain.domain_name()),
            namespace: info.namespace().cloned(),
            file: info.source_file(),
            variants: info
                .variants()
                .iter()
                .map(|variant| InventoryVariant {
                    name: variant.name().to_string(),
                    key: variant.entry_id(),
                    arguments: variant.argument_names(),
                    line: variant.source_line(),
                })
                .collect(),
        }
    }
}

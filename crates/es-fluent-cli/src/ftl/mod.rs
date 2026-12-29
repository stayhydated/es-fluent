//! FTL file operations shared across CLI commands.
//!
//! This module consolidates common FTL parsing and extraction logic
//! used by the format, check, and sync commands.

mod files;
mod locale;
mod parse;

pub use files::{
    FtlFileInfo, LoadedFtlFile, discover_and_load_domain_ftl_files,
    discover_domain_ftl_files_in_locale_dir, discover_locale_ftl_files, main_ftl_path,
};
pub(crate) use files::{FtlLoadError, domain_from_locale_relative_path};
pub use locale::LocaleContext;
pub(crate) use locale::{is_real_locale_directory, locale_named_non_directory_paths};
#[cfg(test)]
pub use parse::extract_message_keys;
pub use parse::{
    extract_variable_references, extract_variables_from_message,
    extract_variables_from_value_and_attributes, parse_borrowed_ftl_file_content, parse_ftl_file,
};

/// Normalize line endings at EOF without trimming meaningful text such as a nonbreaking space.
pub(crate) fn with_final_newline(mut serialized: String) -> String {
    serialized.truncate(serialized.trim_end_matches(['\r', '\n']).len());
    serialized.push('\n');
    serialized
}

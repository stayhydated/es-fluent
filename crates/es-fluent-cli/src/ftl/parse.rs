#[cfg(test)]
pub use es_fluent_generate::ftl::extract_message_keys;
pub use es_fluent_generate::ftl::{
    extract_variable_references, extract_variables_from_message,
    extract_variables_from_value_and_attributes, parse_borrowed_ftl_file_content, parse_ftl_file,
};

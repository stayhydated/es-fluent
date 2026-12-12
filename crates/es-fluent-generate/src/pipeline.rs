use crate::FluentParseMode;
use crate::formatting;
use crate::merge::MergeBehavior;
use es_fluent_runner::FileTransaction;
use es_fluent_shared::EsFluentResult;
use es_fluent_shared::inventory::InventoryType;
use es_fluent_shared::namespace::ResolvedNamespace;
use es_fluent_shared::resource::ResourceRoute;
use fluent_syntax::{ast, serializer};
use indexmap::IndexMap;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

pub(crate) struct PlannedOutput<'a> {
    pub(crate) route: ResourceRoute,
    pub(crate) file_path: PathBuf,
    pub(crate) items: Vec<&'a InventoryType>,
}

pub(crate) enum OutputOperation {
    Generate(FluentParseMode),
    Clean,
}

impl OutputOperation {
    fn render_resource(
        &self,
        existing_resource: ast::Resource<String>,
        items: &[&InventoryType],
    ) -> EsFluentResult<ast::Resource<String>> {
        match self {
            Self::Generate(FluentParseMode::Aggressive) => {
                crate::ast_build::build_target_resource(items)
            },
            Self::Generate(FluentParseMode::Conservative) => {
                crate::merge::smart_merge(existing_resource, items, MergeBehavior::Append)
            },
            Self::Clean => {
                crate::merge::smart_merge(existing_resource, items, MergeBehavior::Clean)
            },
        }
    }

    fn formatter(&self) -> fn(&ast::Resource<String>) -> String {
        match self {
            Self::Generate(_) => formatting::sort_ftl_resource,
            Self::Clean => serializer::serialize,
        }
    }
}

pub(crate) fn plan_outputs<'a>(
    crate_name: &str,
    i18n_path: &Path,
    manifest_dir: &Path,
    items: &'a [InventoryType],
) -> EsFluentResult<Vec<PlannedOutput<'a>>> {
    let items_ref: Vec<&'a InventoryType> = items.iter().collect();
    crate::model::validate_no_duplicate_ftl_keys_per_domain(crate_name, &items_ref)?;

    let mut routed: IndexMap<(Option<&'a str>, Option<ResolvedNamespace>), Vec<&'a InventoryType>> =
        IndexMap::new();
    for item in &items_ref {
        let namespace = item
            .try_resolved_namespace(manifest_dir)
            .map_err(|reason| {
                let namespace = item
                    .resolved_namespace(manifest_dir)
                    .unwrap_or_else(|| "<none>".to_string());
                Error::new(
                    ErrorKind::InvalidInput,
                    format!(
                        "Invalid namespace '{namespace}' for type '{}': {reason}",
                        item.name
                    ),
                )
            })?;
        routed
            .entry((
                item.domain.as_ref().map(|domain| domain.as_str()),
                namespace,
            ))
            .or_default()
            .push(item);
    }

    Ok(routed
        .into_iter()
        .map(|((domain, namespace), items)| {
            let route = ResourceRoute::from_namespace(namespace);
            let resource = route.resource_spec(domain.unwrap_or(crate_name), true);
            let file_path = i18n_path.join(resource.locale_relative_path.as_str());

            PlannedOutput {
                route,
                file_path,
                items,
            }
        })
        .collect())
}

pub(crate) fn plan_output_operation(
    output: PlannedOutput<'_>,
    operation: &OutputOperation,
    transaction: &mut FileTransaction,
) -> EsFluentResult<bool> {
    crate::model::validate_no_duplicate_ftl_keys(&output.items)?;

    let (existing_resource, existing_content) =
        crate::io::read_existing_resource_and_content(&output.file_path)?;
    let final_resource = operation.render_resource(existing_resource, &output.items)?;

    crate::io::plan_updated_resource(
        transaction,
        &output.file_path,
        existing_content,
        &final_resource,
        operation.formatter(),
    )
}

use crate::FluentParseMode;
use crate::formatting;
use crate::merge::MergeBehavior;
use es_fluent_runner::FileTransaction;
use es_fluent_shared::fluent::FluentDomain;
use es_fluent_shared::inventory::InventoryType;
use es_fluent_shared::namespace::ResolvedNamespace;
use es_fluent_shared::resource::{FallbackCatalog, ResourceRoute};
use es_fluent_shared::{EsFluentError, EsFluentResult};
use fluent_syntax::{ast, serializer};
use indexmap::IndexMap;
use std::collections::{BTreeSet, HashSet};
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

pub(crate) struct PlannedOutput<'a> {
    pub(crate) domain: FluentDomain,
    pub(crate) route: ResourceRoute,
    pub(crate) file_path: PathBuf,
    pub(crate) items: Vec<&'a InventoryType>,
}

pub(crate) enum OutputOperation {
    Generate(FluentParseMode, FallbackCatalog),
    Clean(FallbackCatalog),
}

impl OutputOperation {
    pub(crate) fn generate(
        mode: FluentParseMode,
        locale: &Path,
        outputs: &[PlannedOutput<'_>],
    ) -> EsFluentResult<Self> {
        // Files without inventory are still loaded alongside the generated ones.
        let mut catalog = FallbackCatalog::default();
        let planned: HashSet<_> = outputs.iter().map(|output| &output.file_path).collect();
        let domains: BTreeSet<_> = outputs.iter().map(|output| &output.domain).collect();
        for domain in domains {
            let base = locale.join(format!("{domain}.ftl"));
            let mut paths = crate::io::namespace_files(&locale.join(domain.as_str()))?;
            match base.symlink_metadata() {
                Ok(metadata) if metadata.is_file() => paths.push(base),
                Ok(_) => {
                    return Err(Error::new(
                        ErrorKind::InvalidInput,
                        format!("Expected a regular FTL file: {}", base.display()),
                    )
                    .into());
                },
                Err(error) if error.kind() == ErrorKind::NotFound => {},
                Err(error) => return Err(error.into()),
            }
            for path in paths {
                if !planned.contains(&path) {
                    let resource = crate::ftl::parse_ftl_file(&path)?;
                    catalog_resource(&mut catalog, domain, &path, &resource)?;
                }
            }
        }
        Ok(Self::Generate(mode, catalog))
    }

    fn render_resource(
        &self,
        existing_resource: ast::Resource<String>,
        items: &[&InventoryType],
    ) -> EsFluentResult<ast::Resource<String>> {
        match self {
            Self::Generate(FluentParseMode::Aggressive, _) => {
                crate::ast_build::build_target_resource(items)
            },
            Self::Generate(FluentParseMode::Conservative, _) => {
                crate::merge::smart_merge(existing_resource, items, MergeBehavior::Append)
            },
            Self::Clean(_) => {
                crate::merge::smart_merge(existing_resource, items, MergeBehavior::Clean)
            },
        }
    }

    fn formatter(&self) -> fn(&ast::Resource<String>) -> String {
        match self {
            Self::Generate(..) => formatting::sort_ftl_resource,
            Self::Clean(_) => serializer::serialize,
        }
    }
}

fn catalog_resource(
    catalog: &mut FallbackCatalog,
    domain: &FluentDomain,
    path: &Path,
    resource: &ast::Resource<String>,
) -> EsFluentResult<()> {
    catalog.insert_resource(domain, resource).map_err(|error| {
        Error::new(
            ErrorKind::InvalidData,
            format!("{}: {error}", path.display()),
        )
        .into()
    })
}

pub(crate) fn plan_outputs<'a>(
    crate_name: &str,
    i18n_path: &Path,
    manifest_dir: &Path,
    items: &'a [InventoryType],
) -> EsFluentResult<Vec<PlannedOutput<'a>>> {
    let items_ref: Vec<&'a InventoryType> = items.iter().collect();
    crate::model::validate_no_duplicate_ftl_keys_per_domain(crate_name, &items_ref)?;

    let default_domain = FluentDomain::try_new(crate_name)
        .map_err(|error| EsFluentError::invalid_fluent_identifier(crate_name, error.to_string()))?;
    let mut routed: IndexMap<(&FluentDomain, Option<ResolvedNamespace>), Vec<&InventoryType>> =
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
            .entry((item.domain.as_ref().unwrap_or(&default_domain), namespace))
            .or_default()
            .push(item);
    }

    Ok(routed
        .into_iter()
        .map(|((domain, namespace), items)| {
            let route = ResourceRoute::from_namespace(namespace);
            let resource = route.resource_spec(domain.as_str(), true);
            let file_path = i18n_path.join(resource.locale_relative_path.as_str());

            PlannedOutput {
                domain: domain.clone(),
                route,
                file_path,
                items,
            }
        })
        .collect())
}

pub(crate) fn plan_output_operation(
    output: PlannedOutput<'_>,
    operation: &mut OutputOperation,
    transaction: &mut FileTransaction,
) -> EsFluentResult<bool> {
    crate::model::validate_no_duplicate_ftl_keys(&output.items)?;

    let (existing_resource, existing_content) =
        crate::io::read_existing_resource_and_content(&output.file_path)?;
    let validate_input = |catalog: &mut FallbackCatalog| {
        catalog_resource(
            catalog,
            &output.domain,
            &output.file_path,
            &existing_resource,
        )
    };
    match operation {
        // Cleanup can remove a conflicting translation from another namespace
        // before an output catalog would see it. Check all inputs in this locale.
        OutputOperation::Clean(catalog) => validate_input(catalog)?,
        OutputOperation::Generate(FluentParseMode::Conservative, _) => {
            // The merge keeps only the first occurrence within each file.
            validate_input(&mut FallbackCatalog::default())?;
        },
        OutputOperation::Generate(FluentParseMode::Aggressive, _) => {},
    }
    let final_resource = operation.render_resource(existing_resource, &output.items)?;
    if let OutputOperation::Generate(_, catalog) = operation {
        catalog_resource(catalog, &output.domain, &output.file_path, &final_resource)?;
    }

    crate::io::plan_updated_resource(
        transaction,
        &output.file_path,
        existing_content,
        &final_resource,
        operation.formatter(),
    )
}

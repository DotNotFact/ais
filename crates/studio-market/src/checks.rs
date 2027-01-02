//! Cold-cache review of one kit. Never opens URLs or authorizes execution.
use std::{collections::HashMap, sync::LazyLock};

use regex::Regex;
use serde::Serialize;
use studio_core::license::license_ok;
use thiserror::Error;

use crate::{
    Catalog, CatalogError, ComponentKind, KitComponent, UNKNOWN, catalog::is_semver,
    selection::requirements, validate_catalog,
};

#[derive(Debug, Error)]
pub enum PlanError {
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error("Комплект {0} не найден. Проверьте id и версию каталога.")]
    Missing(String),
    #[error("{0}")]
    Graph(String),
    #[error("Один SHA-256 у {0} и {1}, размеры различаются. Сверьте оба источника.")]
    ConflictingSize(String, String),
    #[error("Разные SHA-256 у одного файла в {0} и {1}. Сверьте ревизию и путь.")]
    ConflictingSource(String, String),
    #[error("Сумма размеров превышает u64. Проверьте размер {0}.")]
    Overflow(String),
}

/// Ordered metadata for review only. One entry per distinct component id.
#[derive(Debug, Serialize)]
pub struct ReviewPlan<'a> {
    pub updated: &'a str,
    pub kits: Vec<KitPin<'a>>,
    pub steps: Vec<Step<'a>>,
    pub missing_evidence: Vec<EvidenceLocation<'a>>,
    /// None means an exact total is unavailable, including for a missing digest.
    pub cold_bytes: Option<u64>,
}

impl ReviewPlan<'_> {
    #[must_use]
    pub fn has_blockers(&self) -> bool {
        !self.missing_evidence.is_empty() || self.steps.iter().any(|step| !step.blockers.is_empty())
    }
}

#[derive(Debug, Serialize)]
pub struct EvidenceLocation<'a> {
    pub kit_id: &'a str,
    /// None identifies the kit's own evidence field.
    pub component_id: Option<&'a str>,
}

#[derive(Debug, Serialize)]
pub struct KitPin<'a> {
    pub id: &'a str,
    pub version: &'a str,
    pub requires: &'a [String],
}

#[derive(Debug, Serialize)]
pub struct Step<'a> {
    pub component: &'a KitComponent,
    /// Reuse bytes only. Each declaration still needs its own license review.
    pub same_content_as: Option<&'a str>,
    pub blockers: Vec<Blocker>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocker {
    Version,
    Source,
    SizeBytes,
    Sha256,
    License,
    ManualInstall,
}

fn pinned_weight(source: &str) -> bool {
    // Match the explicit public artifact form understood by tools/stage_weight.py.
    static PIN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^https://huggingface\.co/[A-Za-z0-9][A-Za-z0-9_.-]*/",
            r"[A-Za-z0-9][A-Za-z0-9_.-]*/resolve/[a-f0-9]{40}/",
            r"(?:[a-zA-Z0-9_][a-zA-Z0-9_.-]*/)*[a-zA-Z0-9_][a-zA-Z0-9_.+-]*\.safetensors$"
        ))
        // Static regex literal, tested by the plan integration suite.
        .unwrap_or_else(|_| unreachable!("invalid pinned weight expression"))
    });
    !source.contains("..") && PIN.is_match(source)
}

fn pinned_source(component: &KitComponent, source: &str) -> bool {
    match component.kind {
        ComponentKind::Model => pinned_weight(source),
        ComponentKind::Engine if component.id == "engine.comfyui" => {
            let Some((tag, filename)) = source
                .strip_prefix("https://github.com/Comfy-Org/ComfyUI/releases/download/v")
                .and_then(|path| path.split_once('/'))
            else {
                return false;
            };
            is_semver(tag)
                && component
                    .version
                    .get()
                    .is_some_and(|version| version == tag)
                && filename == "ComfyUI_windows_portable_nvidia.7z"
        }
        _ => false,
    }
}

fn check(component: &KitComponent, source: Option<&str>) -> Vec<Blocker> {
    let mut blockers = Vec::new();
    if component.version.get().is_none_or(|v| {
        v.trim().is_empty()
            || matches!(
                v.trim().to_ascii_lowercase().as_str(),
                UNKNOWN | "main" | "latest" | "master"
            )
    }) {
        blockers.push(Blocker::Version);
    }
    if component.kind != ComponentKind::Model {
        blockers.push(Blocker::ManualInstall);
    }
    if source.is_none() {
        blockers.push(Blocker::Source);
    }
    if component.size_bytes.get().is_none_or(|n| *n == 0) {
        blockers.push(Blocker::SizeBytes);
    }
    if !component.sha256.is_known() {
        blockers.push(Blocker::Sha256);
    }
    if !license_ok(&component.license) {
        blockers.push(Blocker::License);
    }
    blockers
}

fn evidence_unknown(evidence: &str) -> bool {
    evidence.trim().eq_ignore_ascii_case(UNKNOWN)
}

/// Inspect the transitive requirements of a kit before any staging.
/// The plan does not establish source trust, hardware fit or user consent.
///
/// # Errors
/// Invalid or contradictory metadata, missing kit, broken graph or size overflow.
pub fn review_plan<'a>(catalog: &'a Catalog, id: &str) -> Result<ReviewPlan<'a>, PlanError> {
    validate_catalog(catalog)?;
    let root = catalog
        .kits
        .iter()
        .find(|k| k.id == id)
        .ok_or_else(|| PlanError::Missing(id.to_owned()))?;
    let graph = requirements(root, catalog).map_err(PlanError::Graph)?;
    let mut files = HashMap::<String, (&str, u64)>::new();
    let mut sources = HashMap::<&str, (&str, &str)>::new();
    let mut total = 0_u64;
    let mut complete = true;
    let mut steps = Vec::new();
    for component in graph.components {
        let source = component
            .source
            .get()
            .map(String::as_str)
            .filter(|source| pinned_source(component, source));
        if let (Some(source), Some(digest)) = (source, component.sha256.get()) {
            if let Some((first, _)) = sources
                .insert(source, (&component.id, digest))
                .filter(|(_, hash)| !hash.eq_ignore_ascii_case(digest))
            {
                return Err(PlanError::ConflictingSource(
                    first.to_owned(),
                    component.id.clone(),
                ));
            }
        }
        let mut same_content_as = None;
        match (component.sha256.get(), component.size_bytes.get()) {
            (Some(digest), Some(&size)) if size > 0 => {
                let key = digest.to_ascii_lowercase();
                if let Some(&(first, bytes)) = files.get(&key) {
                    if size != bytes {
                        return Err(PlanError::ConflictingSize(
                            first.to_owned(),
                            component.id.clone(),
                        ));
                    }
                    same_content_as = Some(first);
                } else {
                    total = total
                        .checked_add(size)
                        .ok_or_else(|| PlanError::Overflow(component.id.clone()))?;
                    files.insert(key, (&component.id, size));
                }
            }
            _ => complete = false,
        }
        steps.push(Step {
            component,
            same_content_as,
            blockers: check(component, source),
        });
    }
    let mut missing_evidence = Vec::new();
    for kit in &graph.kits {
        if evidence_unknown(&kit.evidence) {
            missing_evidence.push(EvidenceLocation {
                kit_id: &kit.id,
                component_id: None,
            });
        }
        missing_evidence.extend(kit.components.iter().filter_map(|component| {
            evidence_unknown(&component.evidence).then_some(EvidenceLocation {
                kit_id: &kit.id,
                component_id: Some(&component.id),
            })
        }));
    }
    Ok(ReviewPlan {
        updated: &catalog.updated,
        kits: graph
            .kits
            .iter()
            .map(|kit| KitPin {
                id: &kit.id,
                version: &kit.version,
                requires: &kit.requires,
            })
            .collect(),
        steps,
        missing_evidence,
        cold_bytes: complete.then_some(total),
    })
}

//! Read-only projection of the bundled market. Goal membership is editorial,
//! never inferred from the media container (music is not a voice engine).
use crate::{Catalog, HardwareProfile, KitVerdict, select_kits};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    pub goal: String,
    pub kits: Vec<String>,
}

#[derive(Debug)]
pub struct Candidate<'a> {
    pub id: &'a str,
    pub hardware: Option<KitVerdict>,
    /// Missing metadata on the kit itself. An empty list is NOT permission
    /// to install: dependencies, license and trust still require validation.
    pub incomplete: Vec<&'a str>,
}

#[derive(Debug)]
pub struct GoalCard<'a> {
    pub name: &'a str,
    pub candidates: Vec<Candidate<'a>>,
}

/// The six built-in destinations, in display order. No network or disk access.
///
/// # Errors
/// Returns the parser error if the embedded goal definitions are malformed.
pub fn goals() -> Result<Vec<Goal>, serde_json::Error> {
    serde_json::from_str(include_str!("../data/goals.json"))
}

#[must_use]
pub fn cards<'a>(
    goals: &'a [Goal],
    catalog: &'a Catalog,
    profile: &HardwareProfile,
) -> Vec<GoalCard<'a>> {
    let verdicts = select_kits(catalog, profile);
    goals
        .iter()
        .map(|goal| GoalCard {
            name: &goal.goal,
            candidates: goal
                .kits
                .iter()
                .map(|id| {
                    let kit = catalog.kits.iter().find(|k| k.id == *id);
                    let incomplete = kit
                        .into_iter()
                        .flat_map(|k| &k.components)
                        .filter(|c| {
                            c.source.get().is_none()
                                || c.sha256.get().is_none()
                                || c.size_bytes.get().is_none()
                        })
                        .map(|c| c.id.as_str())
                        .collect();
                    Candidate {
                        id,
                        hardware: verdicts.iter().find(|v| v.kit_id == *id).cloned(),
                        incomplete,
                    }
                })
                .collect(),
        })
        .collect()
}

use crate::{
    check,
    preview::{Analysis, Winners},
    priority, read_rows, Failure, Policy, Result, Row, Store, Target,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub rows: Vec<Row>,
    pub policy: Policy,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inspect {
    pub target: Target,
    pub draft: Option<Draft>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub order: Vec<Row>,
    pub cycle: Vec<String>,
    pub analysis: Option<Analysis>,
    pub folder: Option<String>,
    pub revision: i64,
}

impl Store {
    /// Only a native picker can provide a folder. Never accept paths over IPC.
    /// A draft can resolve winners but cannot be used for a disk comparison.
    pub fn inspect(&mut self, request: Inspect, folder: Option<&Path>) -> Result<Report> {
        let tx = self.0.transaction()?;
        check(&tx, &request.target)?;
        let Draft { rows, policy } = match request.draft {
            Some(_) if folder.is_some() => {
                return Err(Failure::new(
                    "UNSAVED",
                    "Save your changes before comparing a folder.",
                ))
            }
            Some(draft) => draft,
            None => Draft {
                rows: read_rows(&tx, &request.target.id)?,
                policy: priority::read(&tx, &request.target.id)?,
            },
        };
        let resolution = priority::resolve(&tx, &rows, &policy.rules)?;
        let winners = if resolution.cycle.is_empty() {
            Some(Winners::read(&tx, &resolution.order, &policy.overrides)?)
        } else {
            None
        };
        // Comparing can take minutes. Another window could not finish a deployment while this
        // one was still reading the catalogue.
        tx.commit()?;
        Ok(Report {
            order: resolution.order,
            cycle: resolution.cycle,
            analysis: winners
                .map(|winners| winners.compare(&self.1, folder, &mut |_| true))
                .transpose()?,
            folder: folder.map(|dir| dir.to_string_lossy().into_owned()),
            revision: request.target.revision,
        })
    }
}

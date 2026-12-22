use crate::{
    check,
    preview::{analyze, Analysis},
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
        let analysis = if resolution.cycle.is_empty() {
            Some(analyze(
                &tx,
                &self.1,
                &resolution.order,
                &policy.overrides,
                folder,
            )?)
        } else {
            None
        };
        tx.commit()?;
        Ok(Report {
            order: resolution.order,
            cycle: resolution.cycle,
            analysis,
            folder: folder.map(|dir| dir.to_string_lossy().into_owned()),
            revision: request.target.revision,
        })
    }
}

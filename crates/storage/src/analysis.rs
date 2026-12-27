use crate::{
    check,
    preview::{Analysis, Summary, Winners},
    priority, read_rows, Failure, Policy, Result, Row, Store, Target,
};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc};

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
pub struct Report<A = Analysis> {
    pub order: Vec<Row>,
    pub cycle: Vec<String>,
    pub analysis: Option<A>,
    pub folder: Option<String>,
    pub revision: i64,
}

/// The last result, kept because the page reads its file list in parts.
#[derive(Default)]
pub struct LastResult {
    id: u64,
    analysis: Option<Arc<Analysis>>,
}
impl LastResult {
    /// Returns the part that the page gets right away.
    pub fn replace(&mut self, report: Report) -> Report<Summary> {
        self.id += 1;
        self.analysis = report.analysis.map(Arc::new);
        Report {
            order: report.order,
            cycle: report.cycle,
            analysis: self.analysis.as_ref().map(|all| all.summary(self.id)),
            folder: report.folder,
            revision: report.revision,
        }
    }

    /// Fails once a newer result has taken the place of this one.
    pub fn get(&self, id: u64) -> Result<Arc<Analysis>> {
        let analysis = self.analysis.clone().filter(|_| id == self.id);
        analysis.ok_or(Failure::new(
            "STALE_PREVIEW",
            "This file list is out of date. Retry to load it again.",
        ))
    }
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

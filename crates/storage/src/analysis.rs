use crate::{
    check, library,
    preview::{self, Analysis, Summary, Winners},
    priority, read_rows, unpack, Failure, Policy, Result, Row, Store, Target,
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
    archives: Option<Arc<Analysis>>,
}
impl LastResult {
    /// Returns the part that the page gets right away.
    pub fn replace(&mut self, report: Report) -> Report<Summary> {
        self.id += 1;
        self.analysis = report.analysis.map(Arc::new);
        self.archives = None;
        Report {
            order: report.order,
            cycle: report.cycle,
            analysis: self.analysis.as_ref().map(|all| all.summary(self.id)),
            folder: report.folder,
            revision: report.revision,
        }
    }

    /// Keeps what `Store::archive_files` made of a result, next to it.
    pub fn add_archives(&mut self, id: u64, archives: Analysis) -> Result<Summary> {
        self.get(id, false)?;
        let summary = archives.summary(id);
        self.archives = Some(Arc::new(archives));
        Ok(summary)
    }

    /// Fails once a newer result has taken the place of this one.
    pub fn get(&self, id: u64, archives: bool) -> Result<Arc<Analysis>> {
        let kept = if archives {
            &self.archives
        } else {
            &self.analysis
        };
        kept.clone().filter(|_| id == self.id).ok_or(Failure::new(
            "STALE_PREVIEW",
            "This file list is out of date. Retry to load it again.",
        ))
    }
}

impl Store {
    /// Only a native picker can provide a folder. Never accept paths over IPC.
    /// A draft can resolve winners but cannot be used for a disk comparison.
    pub fn inspect(&mut self, request: Inspect, folder: Option<&Path>) -> Result<Report> {
        let _guard = folder.map(|_| library::lock(&self.1)).transpose()?;
        self.inspect_locked(request, folder, &mut |_| true)
    }
    /// For callers that hold the library lock, if there is a folder.
    pub(crate) fn inspect_locked(
        &mut self,
        request: Inspect,
        folder: Option<&Path>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Report> {
        let target = request.target.clone();
        let report = self.resolve(request, folder, progress)?;
        let suspects = report.analysis.as_ref().map(Analysis::suspects);
        // A tool that writes to a deployed file changes the library too.
        if self.heal(&suspects.unwrap_or_default(), progress)? {
            let draft = None;
            return self.resolve(Inspect { target, draft }, folder, progress);
        }
        Ok(report)
    }
    fn resolve(
        &mut self,
        request: Inspect,
        folder: Option<&Path>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Report> {
        let tx = self.0.transaction()?;
        check(&tx, &request.target)?;
        let Draft { rows, policy } = match request.draft {
            Some(_) if folder.is_some() => {
                return Err(Failure::new(
                    "UNSAVED",
                    "Save your changes before comparing a folder.",
                ))
            }
            Some(draft) => Draft {
                policy: priority::complete(&tx, &request.target.id, Some(draft.policy))?,
                ..draft
            },
            None => Draft {
                rows: read_rows(&tx, &request.target.id)?,
                policy: priority::read(&tx, &request.target.id)?,
            },
        };
        let resolution = priority::resolve(&tx, &rows, &policy.rules)?;
        let winners = if resolution.cycle.is_empty() {
            Some(Winners::read(&tx, &self.1, &resolution.order, &policy)?)
        } else {
            None
        };
        // Comparing can take minutes. Another window could not finish a deployment while this
        // one was still reading the catalogue.
        tx.commit()?;
        if folder.is_some() {
            preview::recall(&self.2);
        }
        let analysis = winners.map(|winners| winners.compare(&self.1, folder, progress));
        preview::remember(&self.2);
        Ok(Report {
            order: resolution.order,
            cycle: resolution.cycle,
            analysis: analysis.transpose()?,
            folder: folder.map(|dir| dir.to_string_lossy().into_owned()),
            revision: request.target.revision,
        })
    }
}

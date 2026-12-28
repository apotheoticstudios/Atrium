//! An installer in the form that the import dialog of the page shows.
use super::{Choice, Package};
use crate::{Failure, Result, Store};
use serde_json::{json, Value};

impl Store {
    /// The pages that apply after these choices, and what they come to. None without an installer.
    pub fn wizard(
        &self,
        package: &Package,
        profile: Option<&str>,
        choices: &[Choice],
    ) -> Result<Option<Value>> {
        if let Some(failure) = &package.refused {
            return Err(failure.clone());
        }
        if package.kind == "plain" {
            return Ok(None);
        }
        let plan = self.plan(package, profile, choices)?;
        let steps = plan.steps.iter().enumerate();
        let pages = steps.filter(|(_, step)| step.visible).map(|(at, step)| {
            let groups = step.groups.iter().map(|group| {
                let options = group.options.iter().map(|option| {
                    json!({
                        "name": option.name,
                        "description": option.description,
                        "image": option.image,
                        "kind": option.kind,
                        "on": option.selected,
                        "locked": option.locked,
                        "fits": option.fits,
                        "lacks": option.lacks,
                    })
                });
                json!({
                    "name": group.name,
                    "kind": group.rule,
                    "complete": group.complete,
                    "options": options.collect::<Vec<_>>(),
                })
            });
            json!({ "step": at, "name": step.name, "groups": groups.collect::<Vec<_>>() })
        });
        let files = plan.files.values();
        let bytes: u64 = files.map(|(_, at)| package.files.list[*at].bytes).sum();
        Ok(Some(json!({
            "name": package.config.name.as_deref().unwrap_or_default(),
            "image": package.config.image,
            "unmet": Some(&plan.unmet).filter(|unmet| !unmet.is_empty()),
            "pages": pages.collect::<Vec<_>>(),
            "ready": !plan.problems.iter().any(|problem| problem.blocking),
            "files": plan.files.len(),
            "bytes": bytes,
            "missing": plan.missing,
        })))
    }
}

pub(super) const SCRIPTED: Failure = Failure::new(
    "SCRIPTED_INSTALLER",
    "The installer of this mod is a script, which Atrium never runs. You can still import its files.",
);
pub(super) const UNREADABLE: Failure = Failure::new(
    "BAD_INSTALLER",
    "Atrium cannot read the installer of this mod. You can still import its files.",
);

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Write, path::PathBuf};
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn zip(dir: &tempfile::TempDir, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let path = dir.path().join(name);
        let mut zip = ZipWriter::new(File::create_new(&path).unwrap());
        for (name, text) in files {
            let options = SimpleFileOptions::default();
            zip.start_file(*name, options).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn the_page_gets_the_steps_that_apply_with_their_numbers() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("library.db")).unwrap();
        let option = |name: &str, more: &str| {
            format!("<plugin name=\"{name}\"><description/>{more}<typeDescriptor><type name=\"Optional\"/></typeDescriptor></plugin>")
        };
        let step = |visible: &str, options: &str| {
            format!("<installStep name=\"S\">{visible}<optionalFileGroups><group name=\"G\" type=\"SelectExactlyOne\"><plugins order=\"Explicit\">{options}</plugins></group></optionalFileGroups></installStep>")
        };
        let hidden = "<visible><flagDependency flag=\"never\" value=\"on\"/></visible>";
        let file = |name: &str| format!("<files><file source=\"{name}\"/></files>");
        let xml = format!(
            "<config><moduleName>Pines</moduleName><moduleDependencies><fileDependency file=\"Oak.esp\" state=\"Active\"/></moduleDependencies><installSteps order=\"Explicit\">{}{}</installSteps></config>",
            step(hidden, &option("A", "")),
            step("", &(option("B", &file("b.dds")) + &option("C", &file("lost.dds")))),
        );
        let files = [("fomod/ModuleConfig.xml", &*xml), ("b.dds", "pine")];
        let package = Package::open(&zip(&dir, "a.zip", &files), |_| true).unwrap();
        let wizard = store.wizard(&package, None, &[]).unwrap().unwrap();
        assert_eq!(wizard["unmet"], "Oak.esp turned on");
        assert_eq!(wizard["pages"].as_array().unwrap().len(), 1);
        assert_eq!(wizard["pages"][0]["step"], 1);
        let group = &wizard["pages"][0]["groups"][0];
        assert_eq!(
            (&group["kind"], &group["complete"]),
            (&json!("exactlyOne"), &json!(true))
        );
        assert_eq!(group["options"][0]["on"], true);
        assert_eq!(
            (&wizard["ready"], &wizard["files"], &wizard["bytes"]),
            (&json!(true), &json!(1), &json!(4))
        );

        let other = Choice {
            step: 1,
            group: 0,
            options: vec![1],
            names: Vec::new(),
        };
        let wizard = store.wizard(&package, None, &[other]).unwrap().unwrap();
        assert_eq!(
            (&wizard["ready"], &wizard["missing"]),
            (&json!(false), &json!(["lost.dds"]))
        );
    }

    #[test]
    fn mods_without_a_usable_installer_say_so() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("library.db")).unwrap();
        let open = |name: &str, extra: Option<(&str, &str)>| {
            let files: Vec<_> = [("Data/a.esp", "x")].into_iter().chain(extra).collect();
            let package = Package::open(&zip(&dir, name, &files), |_| true).unwrap();
            store
                .wizard(&package, None, &[])
                .map_err(|failure| failure.code)
        };
        assert_eq!(open("plain.zip", None), Ok(None));
        let script = Some(("fomod/script.cs", "class Script {}"));
        assert_eq!(open("script.zip", script), Err("SCRIPTED_INSTALLER"));
        let broken = Some(("fomod/ModuleConfig.xml", "<config"));
        assert_eq!(open("broken.zip", broken), Err("BAD_INSTALLER"));
    }
}

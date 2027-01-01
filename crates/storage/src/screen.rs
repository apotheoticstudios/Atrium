//! The size in which Skyrim runs, if the user does not leave it to Skyrim's own files.
use crate::{
    ini,
    logs::{self, Level, Source},
    plugins,
    preview::Winners,
    priority, read_rows, Result, Store,
};
use serde::Deserialize;
use std::fs;

/// What the user chose in Settings of Atrium. It belongs to the computer and not to a profile.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Screen {
    /// As large as the main monitor is at that moment.
    Monitor,
    /// Width and height.
    Own([u32; 2]),
}
/// The smallest that the page takes, and the largest that DirectX 11 can draw.
const LEAST: [u32; 2] = [640, 480];
const MOST: u32 = 16384;

impl Screen {
    /// Width and height in real pixels. Without a size that fits, Skyrim starts with the one it has.
    pub fn size(self, monitor: impl FnOnce() -> Option<[u32; 2]>) -> Option<[u32; 2]> {
        let size = match self {
            Self::Monitor => monitor(),
            Self::Own(size) => Some(size),
        };
        let fits =
            size.filter(|[w, h]| (LEAST[0]..=MOST).contains(w) && (LEAST[1]..=MOST).contains(h));
        if fits.is_none() {
            tell(match size {
                Some([w, h]) => format!("{w} × {h} is no size for Skyrim"),
                None => "no monitor was found".into(),
            });
        }
        fits
    }
}
/// Says why Skyrim keeps the size that it has.
pub(crate) fn tell(why: impl std::fmt::Display) {
    let text = format!("The resolution of Skyrim stays as it is: {why}");
    logs::write(Level::Warning, Source::Atrium, text);
}

/// The file with these settings. Skyrim takes them from there even if another one has them too.
pub(crate) const PREFS: &str = "SkyrimPrefs.ini";
const KEYS: [&str; 2] = ["iSize W", "iSize H"];
pub(crate) fn is_size(section: &str, key: &str) -> bool {
    section.eq_ignore_ascii_case("Display") && KEYS.iter().any(|own| own.eq_ignore_ascii_case(key))
}
pub(crate) fn set(text: &mut Vec<u8>, size: [u32; 2]) {
    for (key, value) in KEYS.into_iter().zip(size) {
        ini::set(text, "Display", key, Some(value.to_string().as_bytes()));
    }
}
pub(crate) fn get(text: &[u8]) -> Vec<Option<String>> {
    let all = ini::read(&plugins::decode(text)).into_iter();
    let size = all.filter(|one| is_size(&one.section, &one.key));
    size.map(|one| one.value).collect()
}
/// Whether two files only differ in the size, if at all.
pub(crate) fn is_only_size(one: &[u8], other: &[u8]) -> bool {
    ini::difference(one, other)
        .is_some_and(|all| all.iter().all(|(section, key, _)| is_size(section, key)))
}

impl Store {
    /// Whether SSE Display Tweaks has a size of its own in this profile. Its source says that this
    /// one wins in a window and borderless, and that the custom file wins over the other one.
    pub(crate) fn tweaks_size(&self, profile: &str) -> Result<bool> {
        const PLUGIN: &str = "skse/plugins/ssedisplaytweaks";
        // Most profiles do not have it, and to work out what wins takes a moment.
        let sql = "SELECT 1 FROM profile_mods p JOIN variant_files f USING(variant_id)
             WHERE p.profile_id=?1 AND p.enabled AND f.path_key=?2";
        let dll = format!("{PLUGIN}.dll");
        if !self.0.prepare(sql)?.exists([profile, &dll])? {
            return Ok(false);
        }
        let policy = priority::read(&self.0, profile)?;
        let order = priority::resolve(&self.0, &read_rows(&self.0, profile)?, &policy.rules)?;
        let winners = Winners::read(&self.0, &self.1, &order.order, &policy)?;
        let settings = ["_custom.ini", ".ini"].into_iter().flat_map(|end| {
            let key = format!("{PLUGIN}{end}");
            let file = winners.files().find(|(path, _)| *path == key);
            let blob = file.map(|(_, file)| self.1.join("blobs").join(&file.digest));
            let text = blob.and_then(|path| fs::read(path).ok());
            ini::read(&plugins::decode(&text.unwrap_or_default()))
        });
        let settings: Vec<_> = settings.collect();
        let value = |key: &str| {
            let mut own = settings.iter().filter(|one| {
                one.section.eq_ignore_ascii_case("Render") && one.key.eq_ignore_ascii_case(key)
            });
            let value = own.next()?.value.as_deref()?;
            Some(value.split(';').next().unwrap_or_default().trim())
        };
        let size = value("Resolution").and_then(|size| size.split_once('x'));
        let above = |number: &str| {
            number
                .trim()
                .parse::<f32>()
                .is_ok_and(|number| number > 0.0)
        };
        Ok(size.is_some_and(|(w, h)| above(w) && above(h))
            || value("ResolutionScale").is_some_and(above))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::tests::World;

    #[test]
    fn a_size_is_that_of_the_monitor_or_an_own_one() {
        let read = |text: &str| serde_json::from_str::<Screen>(text);
        let none = || None;
        let monitor = read("\"monitor\"").unwrap();
        assert_eq!(monitor.size(|| Some([2560, 1440])), Some([2560, 1440]));
        // None, or one that Windows could not ask about.
        assert_eq!(monitor.size(none), None);
        assert_eq!(monitor.size(|| Some([0, 0])), None);
        for (size, fits) in [
            ([640, 480], true),
            ([1280, 800], true),
            ([16384, 16384], true),
            ([639, 480], false),
            ([640, 479], false),
            ([16385, 1080], false),
            ([1920, 16385], false),
        ] {
            let own = read(&format!("{{\"own\":{}}}", serde_json::json!(size))).unwrap();
            assert_eq!(own.size(none), fits.then_some(size));
        }
        for bad in [
            "\"own\"",
            "{\"own\":[-1,5]}",
            "{\"own\":[1.5,5]}",
            "{\"own\":[1]}",
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn display_tweaks_can_have_a_size_of_its_own() {
        let plugin = |end: &str| format!("SKSE/Plugins/SSEDisplayTweaks{end}");
        let has = |main: &str, custom: Option<&str>| {
            let mut world = World::new();
            let (dll, ini, own) = (plugin(".dll"), plugin(".ini"), plugin("_Custom.ini"));
            world.add("Tweaks", &[(&dll, b"made up"), (&ini, main.as_bytes())]);
            if let Some(custom) = custom {
                world.add("Mine", &[(&own, custom.as_bytes())]);
            }
            let size = world.store.tweaks_size("default").unwrap();
            for row in &mut world.rows {
                row.enabled = false;
            }
            world.save();
            assert!(!world.store.tweaks_size("default").unwrap());
            size
        };
        let shipped =
            "[Main]\nResolution=1x1\n[Render]\n#Resolution=1920x1080\n#ResolutionScale=0.75\n";
        assert!(!has(shipped, None));
        assert!(has(&shipped.replace('#', ""), None));
        assert!(has("[Render]\nResolution=1920x1080 ; mine\n", None));
        assert!(has("[render]\nresolutionscale=0.75\n", None));
        assert!(!has(
            "[Render]\nResolution=-1x-1\nResolutionScale=-1\n",
            None
        ));
        assert!(has(shipped, Some("[Render]\nResolution=1280x720\n")));
        assert!(!has(
            "[Render]\nResolution=1280x720\n",
            Some("[Render]\nResolution=\n")
        ));
    }
}

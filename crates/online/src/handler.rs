//! Which program Windows opens nxm links with. Vortex and Mod Organizer write the same place.
use crate::Result;

/// Text values below HKEY_CURRENT_USER.
trait Registry {
    fn get(&self, key: &str, name: &str) -> Option<String>;
    fn set(&mut self, key: &str, name: &str, value: &str) -> Result<()>;
    fn remove(&mut self, key: &str) -> Result<()>;
}

const CLASS: &str = r"Software\Classes\nxm";
const COMMAND: &str = r"Software\Classes\nxm\shell\open\command";
/// Remembers what Atrium wrote into `COMMAND`, and what was there before.
const OURS: &str = r"Software\Atrium\nxm";

/// The command by which Atrium handles the links now, if it still does. After an update or a move
/// of Atrium it can differ from the one that would be written today.
fn active(registry: &impl Registry) -> Option<String> {
    let written = registry.get(OURS, "Command")?;
    (registry.get(COMMAND, "")? == written).then_some(written)
}

fn take(registry: &mut impl Registry, command: &str) -> Result<()> {
    if active(registry).is_none() {
        let before = registry.get(COMMAND, "").unwrap_or_default();
        registry.set(OURS, "Before", &before)?;
    }
    registry.set(OURS, "Command", command)?;
    registry.set(CLASS, "", "URL:Nexus Mods download")?;
    registry.set(CLASS, "URL Protocol", "")?;
    registry.set(COMMAND, "", command)
}

fn give_back(registry: &mut impl Registry) -> Result<()> {
    // Another program may have taken the links over since, and it keeps them.
    if active(registry).is_some() {
        match registry.get(OURS, "Before").filter(|b| !b.is_empty()) {
            Some(before) => registry.set(COMMAND, "", &before)?,
            None => registry.remove(CLASS)?,
        }
    }
    registry.remove(OURS)
}

#[cfg(windows)]
fn command() -> Result<String> {
    let exe = std::env::current_exe()?;
    Ok(format!("\"{}\" \"%1\"", exe.display()))
}
#[cfg(windows)]
pub(crate) fn is_on() -> bool {
    active(&windows::User).is_some_and(|now| command().is_ok_and(|own| own == now))
}
#[cfg(windows)]
pub(crate) fn set(on: bool) -> Result<()> {
    if on {
        take(&mut windows::User, &command()?)
    } else {
        give_back(&mut windows::User)
    }
}

#[cfg(windows)]
mod windows {
    use crate::{Failure, Result};
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Registry::{
            RegDeleteTreeW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
        },
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }
    fn check(code: u32) -> Result<()> {
        if code == 0 {
            return Ok(());
        }
        Err(Failure::new(
            "REGISTRY",
            "Windows did not let Atrium change which program opens download links. Try again.",
        ))
    }

    pub struct User;
    impl super::Registry for User {
        fn get(&self, key: &str, name: &str) -> Option<String> {
            let (key, name) = (wide(key), wide(name));
            let mut value = vec![0u16; 4096];
            let mut bytes = (value.len() * 2) as u32;
            // SAFETY: both names end in NUL, and Windows writes at most `bytes` bytes.
            let code = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    value.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            // The size includes the NUL at the end, which is always there.
            value.truncate((bytes as usize / 2).saturating_sub(1));
            (code == 0).then(|| String::from_utf16(&value).ok())?
        }
        fn set(&mut self, key: &str, name: &str, value: &str) -> Result<()> {
            let (key, name, value) = (wide(key), wide(name), wide(value));
            // SAFETY: all texts end in NUL and outlive the call, and the size is that of `value`.
            check(unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    value.as_ptr().cast(),
                    (value.len() * 2) as u32,
                )
            })
        }
        fn remove(&mut self, key: &str) -> Result<()> {
            let key = wide(key);
            // SAFETY: the name ends in NUL and outlives the call.
            match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) } {
                ERROR_FILE_NOT_FOUND => Ok(()),
                code => check(code),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake(HashMap<(String, String), String>);
    impl Registry for Fake {
        fn get(&self, key: &str, name: &str) -> Option<String> {
            self.0.get(&(key.into(), name.into())).cloned()
        }
        fn set(&mut self, key: &str, name: &str, value: &str) -> Result<()> {
            self.0.insert((key.into(), name.into()), value.into());
            Ok(())
        }
        fn remove(&mut self, key: &str) -> Result<()> {
            let below = format!("{key}\\");
            self.0
                .retain(|(at, _), _| at != key && !at.starts_with(&below));
            Ok(())
        }
    }

    #[test]
    fn links_go_back_to_the_program_that_had_them() {
        let mut registry = Fake::default();
        take(&mut registry, "atrium").unwrap();
        assert_eq!(registry.get(COMMAND, "").as_deref(), Some("atrium"));
        assert_eq!(registry.get(CLASS, "URL Protocol").as_deref(), Some(""));
        give_back(&mut registry).unwrap();
        assert!(registry.0.is_empty());

        registry.set(COMMAND, "", "vortex").unwrap();
        take(&mut registry, "atrium").unwrap();
        // Atrium moved, which must not make its old place the program to go back to.
        take(&mut registry, "atrium 2").unwrap();
        assert_eq!(active(&registry).as_deref(), Some("atrium 2"));
        give_back(&mut registry).unwrap();
        assert_eq!(registry.get(COMMAND, "").as_deref(), Some("vortex"));
        assert!(active(&registry).is_none());

        take(&mut registry, "atrium").unwrap();
        registry.set(COMMAND, "", "organizer").unwrap();
        assert!(active(&registry).is_none());
        give_back(&mut registry).unwrap();
        assert_eq!(registry.get(COMMAND, "").as_deref(), Some("organizer"));
        // Taking them over once more goes back to the newest owner.
        take(&mut registry, "atrium").unwrap();
        give_back(&mut registry).unwrap();
        assert_eq!(registry.get(COMMAND, "").as_deref(), Some("organizer"));
    }
}

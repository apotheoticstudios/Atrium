/// The personal key of the user. It has no `Debug`, so that it cannot end up in a log.
#[derive(Clone)]
pub(crate) struct Key {
    pub key: String,
    /// Empty until Nexus Mods said whose key this is.
    pub name: String,
    pub premium: bool,
}

/// The key that the user signed in with. The desktop keeps it in the password store of the system.
#[cfg(not(test))]
pub(crate) fn load() -> Option<Key> {
    let store = keyring::Entry::new("studio.apotheotic.atrium", "Nexus Mods").ok()?;
    Some(Key {
        key: store.get_password().ok()?,
        name: String::new(),
        premium: false,
    })
}
/// Tests never touch the key of whoever runs them.
#[cfg(test)]
pub(crate) fn load() -> Option<Key> {
    None
}

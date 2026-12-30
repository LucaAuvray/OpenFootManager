//! Where the games and the rules are.

use std::path::PathBuf;

/// Where the games of this computer's user are.
pub(crate) fn saves() -> PathBuf {
    let set = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        set("APPDATA").unwrap_or_default().join("OpenFootManager")
    } else {
        let home = || set("HOME").unwrap_or_default().join(".local/share");
        set("XDG_DATA_HOME")
            .unwrap_or_else(home)
            .join("openfootmanager")
    }
}

/// The rules shipped beside the program, or those of the folder it is started from.
pub(crate) fn data() -> PathBuf {
    let beside = std::env::current_exe().ok();
    let beside = beside.and_then(|p| Some(p.parent()?.join("data")));
    beside
        .filter(|p| p.join("defaults.toml").is_file())
        .unwrap_or("data".into())
}

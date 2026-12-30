//! The files beside a game: who plays in a shared one, and how to find again the one of somebody else. They hold keys: a
//! saved game never does.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::wire::{Invite, Key};

/// Of the file that leads to a game played elsewhere.
pub const LINK: &str = "lien";
const PLACES: &str = "places";

/// Those who play in a shared game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Places {
    /// Of the game, in the invitations.
    pub key: Key,
    pub port: u16,
    pub managers: Vec<Place>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Place {
    pub name: String,
    /// None when he plays on the machine of the host, or when his place was freed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<Key>,
    pub going: bool,
    pub away: bool,
}

/// A game played on another machine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    pub address: String,
    pub key: Key,
    /// Of his seat, once he has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat: Option<Key>,
}

impl Link {
    pub fn new(invite: Invite, name: String) -> Link {
        Link {
            name,
            address: invite.address,
            key: invite.key,
            seat: None,
        }
    }

    pub(crate) fn read(path: &Path) -> Result<Link, String> {
        read(path)?.ok_or_else(|| format!("{} : fichier absent", path.display()))
    }

    pub(crate) fn write(&self, path: &Path) -> io::Result<()> {
        write(path, self)
    }
}

impl Places {
    fn path(game: &Path) -> PathBuf {
        game.with_extension(PLACES)
    }

    /// None when the game is not shared.
    pub fn read(game: &Path) -> Result<Option<Places>, String> {
        read(&Places::path(game))
    }

    pub fn write(&self, game: &Path) -> io::Result<()> {
        write(&Places::path(game), self)
    }

    pub fn remove(game: &Path) -> io::Result<()> {
        match fs::remove_file(Places::path(game)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    let wrong = |e: &dyn std::fmt::Display| format!("{} : {e}", path.display());
    match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map(Some).map_err(|e| wrong(&e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(wrong(&e)),
    }
}

/// Written aside first, as a game is. Nobody else on the machine should read the keys.
fn write(path: &Path, what: &impl Serialize) -> io::Result<()> {
    let text = toml::to_string(what).map_err(io::Error::other)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?; // before the first game
    }
    let mut aside = path.as_os_str().to_owned();
    aside.push(".tmp");
    let aside = PathBuf::from(aside);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&aside).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    (written.and_then(|()| fs::rename(&aside, path))).inspect_err(|_| {
        let _ = fs::remove_file(&aside); // the error is told
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_plays_is_found_again() {
        let folder = std::env::temp_dir().join(format!("ofm-places-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let game = folder.join("Une partie.ofm");
        assert_eq!(Places::read(&game), Ok(None));
        Places::remove(&game).unwrap();
        let place = |name: &str, key| Place {
            name: name.into(),
            key,
            going: key.is_some(),
            away: false,
        };
        let key = || Key::random().unwrap();
        let places = Places {
            key: key(),
            port: 7707,
            managers: vec![place("Ada \"L'\" Lune", None), place("Bob", Some(key()))],
        };
        places.write(&game).unwrap();
        assert_eq!(Places::read(&game), Ok(Some(places)));
        let file = folder.join("Une partie.places");
        // as an editor of Windows leaves it
        let text = fs::read_to_string(&file).unwrap();
        fs::write(&file, text.replace('\n', "\r\n")).unwrap();
        assert!(Places::read(&game).unwrap().is_some());
        fs::write(&file, "key = \"abc\"").unwrap();
        assert!(
            Places::read(&game)
                .unwrap_err()
                .contains("Une partie.places")
        );
        Places::remove(&game).unwrap();
        let link = Link::new(
            Invite {
                address: "a:1".into(),
                key: key(),
            },
            "Bob".into(),
        );
        let file = folder.join("x.lien");
        assert!(Link::read(&file).is_err());
        link.write(&file).unwrap();
        assert_eq!(Link::read(&file), Ok(link));
        fs::remove_file(&file).unwrap();
        fs::remove_dir(&folder).unwrap(); // nothing left aside
    }
}

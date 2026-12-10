//! Sectioned, versioned, compressed and checksummed save file. Layout: docs/SAVE-FORMAT.md.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

#[cfg(test)]
use crate::ids::*;
use crate::names::Names;
use crate::world::{IntegrityError, World};

pub const MAGIC: [u8; 8] = *b"OFMSAVE\0";
pub const FORMAT_VERSION: u32 = 1;
/// Largest uncompressed section accepted on load: a forged size never triggers a huge allocation.
pub const MAX_SECTION_BYTES: usize = 1 << 30;

const HEADER_BYTES: usize = 16;
const SECTION_HEADER_BYTES: usize = 12;
const TAGS: [[u8; 4]; 10] = [
    *b"META", *b"NAME", *b"NATN", *b"CITY", *b"STAD", *b"CLUB", *b"TEAM", *b"COMP", *b"PERS",
    *b"CONT",
];

#[derive(Debug)]
pub enum SaveError {
    Io(io::Error),
    NotASave,
    UnsupportedVersion { found: u32, supported: u32 },
    Truncated,
    Checksum { section: [u8; 4] },
    TooLarge { section: [u8; 4] },
    Decode { section: [u8; 4] },
    MissingSection { section: [u8; 4] },
    Integrity(IntegrityError),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tag = |t: &[u8; 4]| String::from_utf8_lossy(t).into_owned();
        match self {
            SaveError::Io(e) => write!(f, "accès au fichier impossible : {e}"),
            SaveError::NotASave => write!(f, "ce fichier n'est pas une sauvegarde OpenFootManager"),
            SaveError::UnsupportedVersion { found, supported } => write!(
                f,
                "version de sauvegarde {found} non prise en charge (version attendue : {supported})"
            ),
            SaveError::Truncated => write!(f, "sauvegarde tronquée"),
            SaveError::Checksum { section } => {
                write!(
                    f,
                    "section {} corrompue (somme de contrôle fausse)",
                    tag(section)
                )
            }
            SaveError::TooLarge { section } => {
                write!(f, "section {} trop volumineuse", tag(section))
            }
            SaveError::Decode { section } => write!(f, "section {} illisible", tag(section)),
            SaveError::MissingSection { section } => write!(f, "section {} absente", tag(section)),
            SaveError::Integrity(e) => write!(f, "sauvegarde incohérente : {e}"),
        }
    }
}

impl std::error::Error for SaveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SaveError::Io(e) => Some(e),
            SaveError::Integrity(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for SaveError {
    fn from(e: io::Error) -> SaveError {
        SaveError::Io(e)
    }
}

pub fn to_bytes(world: &World) -> Vec<u8> {
    write_container(&encode_sections(world))
}

fn encode<T: Serialize + ?Sized>(value: &T) -> Vec<u8> {
    let raw = postcard::to_allocvec(value).expect("serializing to memory cannot fail");
    lz4_flex::block::compress_prepend_size(&raw)
}

/// Stored bytes of each section, in the order of `TAGS`.
pub(crate) fn encode_sections(world: &World) -> Vec<([u8; 4], Vec<u8>)> {
    let stored = [
        encode(&world.meta),
        encode(world.names.as_slice()),
        encode(&world.nations),
        encode(&world.cities),
        encode(&world.stadiums),
        encode(&world.clubs),
        encode(&world.teams),
        encode(&world.competitions),
        encode(&world.persons),
        encode(&world.contracts),
    ];
    TAGS.into_iter().zip(stored).collect()
}

pub(crate) fn write_container(sections: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let u32_of = |n: usize| u32::try_from(n).expect("section larger than 4 GiB");
    let mut out = Vec::with_capacity(
        HEADER_BYTES
            + sections
                .iter()
                .map(|(_, b)| SECTION_HEADER_BYTES + b.len())
                .sum::<usize>(),
    );
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&u32_of(sections.len()).to_le_bytes());
    for (tag, stored) in sections {
        out.extend_from_slice(tag);
        out.extend_from_slice(&u32_of(stored.len()).to_le_bytes());
        out.extend_from_slice(&crc32fast::hash(stored).to_le_bytes());
        out.extend_from_slice(stored);
    }
    out
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

fn decode<T: DeserializeOwned>(section: [u8; 4], stored: &[u8]) -> Result<T, SaveError> {
    let (size, compressed) =
        lz4_flex::block::uncompressed_size(stored).map_err(|_| SaveError::Decode { section })?;
    if size > MAX_SECTION_BYTES {
        return Err(SaveError::TooLarge { section });
    }
    let raw =
        lz4_flex::block::decompress(compressed, size).map_err(|_| SaveError::Decode { section })?;
    postcard::from_bytes(&raw).map_err(|_| SaveError::Decode { section })
}

/// Reads and checks a save; never panics on bad input.
pub fn from_bytes(bytes: &[u8]) -> Result<World, SaveError> {
    if bytes.len() < MAGIC.len() || bytes[..MAGIC.len()] != MAGIC {
        return Err(SaveError::NotASave);
    }
    if bytes.len() < HEADER_BYTES {
        return Err(SaveError::Truncated);
    }
    let found = read_u32(bytes, 8);
    if found != FORMAT_VERSION {
        return Err(SaveError::UnsupportedVersion {
            found,
            supported: FORMAT_VERSION,
        });
    }
    let count = read_u32(bytes, 12);
    let mut w = World::default();
    let mut seen = [false; TAGS.len()];
    let mut at = HEADER_BYTES;
    for _ in 0..count {
        if bytes.len() - at < SECTION_HEADER_BYTES {
            return Err(SaveError::Truncated);
        }
        let section: [u8; 4] = bytes[at..at + 4].try_into().expect("4 bytes");
        let len = read_u32(bytes, at + 4) as usize;
        let crc = read_u32(bytes, at + 8);
        at += SECTION_HEADER_BYTES;
        if bytes.len() - at < len {
            return Err(SaveError::Truncated);
        }
        let stored = &bytes[at..at + len];
        at += len;
        if crc32fast::hash(stored) != crc {
            return Err(SaveError::Checksum { section });
        }
        let Some(k) = TAGS.iter().position(|t| *t == section) else {
            continue; // unknown section: written by a newer version or a mod, ignored
        };
        if std::mem::replace(&mut seen[k], true) {
            return Err(SaveError::Decode { section });
        }
        match k {
            0 => w.meta = decode(section, stored)?,
            1 => w.names = Names::from_strings(decode(section, stored)?),
            2 => w.nations = decode(section, stored)?,
            3 => w.cities = decode(section, stored)?,
            4 => w.stadiums = decode(section, stored)?,
            5 => w.clubs = decode(section, stored)?,
            6 => w.teams = decode(section, stored)?,
            7 => w.competitions = decode(section, stored)?,
            8 => w.persons = decode(section, stored)?,
            _ => w.contracts = decode(section, stored)?,
        }
    }
    if let Some(k) = seen.iter().position(|s| !s) {
        return Err(SaveError::MissingSection { section: TAGS[k] });
    }
    w.validate().map_err(SaveError::Integrity)?;
    w.rebuild_indexes();
    Ok(w)
}

/// Writes `<path>.tmp`, syncs it, then renames it over `path`: a failed save keeps the previous file.
pub fn save(world: &World, path: &Path) -> Result<(), SaveError> {
    let bytes = to_bytes(world);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let written = write_then_rename(&bytes, &tmp, path);
    if written.is_err() {
        let _ = fs::remove_file(&tmp); // may not exist, or not be a file
    }
    Ok(written?)
}

fn write_then_rename(bytes: &[u8], tmp: &Path, path: &Path) -> io::Result<()> {
    let mut file = File::create(tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)
}

pub fn load(path: &Path) -> Result<World, SaveError> {
    from_bytes(&fs::read(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> World {
        crate::generate(&crate::GenParams::preset(crate::WorldSize::Demo), 7)
    }

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("ofm-test-{}-{name}.ofm", std::process::id()))
    }

    fn section_payload_offset(bytes: &[u8], tag: [u8; 4]) -> usize {
        let mut at = 16;
        loop {
            let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            if bytes[at..at + 4] == tag {
                return at + 12;
            }
            at += 12 + len;
        }
    }

    #[test]
    fn roundtrip_preserves_world() {
        let w = demo();
        assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
    }

    #[test]
    fn bytes_are_deterministic() {
        assert_eq!(to_bytes(&demo()), to_bytes(&demo()));
    }

    #[test]
    fn rejects_foreign_file() {
        for bytes in [&b""[..], b"OFMSA", b"PK\x03\x04 not a save at all"] {
            assert!(matches!(from_bytes(bytes), Err(SaveError::NotASave)));
        }
    }

    #[test]
    fn rejects_newer_version() {
        let mut b = to_bytes(&demo());
        b[8..12].copy_from_slice(&2u32.to_le_bytes());
        assert!(matches!(
            from_bytes(&b),
            Err(SaveError::UnsupportedVersion {
                found: 2,
                supported: 1
            })
        ));
    }

    #[test]
    fn detects_flipped_byte() {
        let mut b = to_bytes(&demo());
        let at = section_payload_offset(&b, *b"PERS") + 10;
        b[at] ^= 0xFF;
        assert!(
            matches!(from_bytes(&b), Err(SaveError::Checksum { section }) if section == *b"PERS")
        );
    }

    #[test]
    fn rejects_truncated_input_without_panicking() {
        let b = to_bytes(&demo());
        let lengths = (0..64).chain((1..=200).map(|i| i * (b.len() - 1) / 200));
        for len in lengths {
            assert!(from_bytes(&b[..len]).is_err(), "longueur {len}");
        }
    }

    #[test]
    fn rejects_dangling_reference() {
        let mut w = crate::world::tiny_world();
        w.contracts[0].team = TeamId(999);
        assert!(
            matches!(from_bytes(&to_bytes(&w)), Err(SaveError::Integrity(e)) if e.table == "contracts")
        );
    }

    #[test]
    fn rejects_oversized_section() {
        let mut sections = encode_sections(&demo());
        sections[2].1 = vec![0xFF, 0xFF, 0xFF, 0x7F, 0, 0, 0, 0];
        let tag = sections[2].0;
        assert!(matches!(
            from_bytes(&write_container(&sections)),
            Err(SaveError::TooLarge { section }) if section == tag
        ));
    }

    #[test]
    fn missing_section_is_reported() {
        let sections: Vec<_> = encode_sections(&demo())
            .into_iter()
            .filter(|(t, _)| t != b"CLUB")
            .collect();
        assert!(matches!(
            from_bytes(&write_container(&sections)),
            Err(SaveError::MissingSection { section }) if section == *b"CLUB"
        ));
    }

    #[test]
    fn unknown_section_is_ignored() {
        let w = demo();
        let mut sections = encode_sections(&w);
        sections.push((
            *b"XTRA",
            lz4_flex::block::compress_prepend_size(b"plus tard"),
        ));
        assert_eq!(from_bytes(&write_container(&sections)).unwrap(), w);
    }

    #[test]
    fn save_replaces_previous_file() {
        let path = temp_path("replace");
        let a = crate::world::tiny_world();
        let b = demo();
        save(&a, &path).unwrap();
        save(&b, &path).unwrap();
        assert_eq!(load(&path).unwrap(), b);
        assert!(!path.with_extension("ofm.tmp").exists());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn failed_save_keeps_previous_file() {
        let path = temp_path("keep");
        let a = crate::world::tiny_world();
        save(&a, &path).unwrap();
        let tmp = path.with_extension("ofm.tmp");
        std::fs::create_dir_all(&tmp).unwrap(); // un dossier à la place du .tmp fait échouer l'écriture
        assert!(matches!(save(&demo(), &path), Err(SaveError::Io(_))));
        assert_eq!(load(&path).unwrap(), a);
        std::fs::remove_dir(&tmp).unwrap();
        std::fs::remove_file(&path).unwrap();
    }
}

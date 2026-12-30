//! Sectioned, versioned, compressed and checksummed save file. Layout: docs/SAVE-FORMAT.md.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::columns::Columnar;
use crate::ids::NameId;
#[cfg(test)]
use crate::ids::*;
use crate::names::Names;
use crate::world::{IntegrityError, World};

pub const MAGIC: [u8; 8] = *b"OFMSAVE\0";
pub const FORMAT_VERSION: u32 = 16;
/// Largest uncompressed section accepted on load: a forged size never triggers a huge allocation.
pub const MAX_SECTION_BYTES: usize = 1 << 30;
/// Largest uncompressed `RULE`, `CEDT` or `PACK` section: they hold `Vec` and `String` inside their rows,
/// whose memory cost is not bounded by the table budget, so their size is capped instead.
const MAX_NESTED_BYTES: usize = 1 << 20;
/// Largest world accepted on load, counted as table rows times their in-memory size before
/// decoding: the SPEC memory target for a full world (< 3 Go). Name text is bounded by the
/// section limit instead.
const MAX_WORLD_BYTES: u64 = 3 << 30;
/// Each name is also a key of the lookup map; twice the entry size covers the hash table slack.
const NAME_LOOKUP_BYTES: usize = 2 * size_of::<(String, NameId)>();

/// Of zstd: higher levels take several times longer to save a few percent.
const COMPRESSION: i32 = 3;

const HEADER_BYTES: usize = 16;
const SECTION_HEADER_BYTES: usize = 12;
const TAGS: [[u8; 4]; 37] = [
    *b"META", *b"NAME", *b"NATN", *b"CITY", *b"STAD", *b"CLUB", *b"TEAM", *b"COMP", *b"PERS",
    *b"CONT", *b"RULE", *b"SEAS", *b"EDIT", *b"ENTR", *b"FIXT", *b"OUTC", *b"QUAL", *b"CEDT",
    *b"NCOE", *b"CCOE", *b"SHEE", *b"PSEA", *b"BANS", *b"CLAU", *b"PAYM", *b"ACCT", *b"SANC",
    *b"TALK", *b"CHNG", *b"SEAT", *b"EPIS", *b"PROM", *b"DEPA", *b"MNGR", *b"DECI", *b"PACK",
    *b"CALL",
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
    Refused(IntegrityError), // the world to save fails `World::validate`: nothing is written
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
            SaveError::Refused(e) => write!(
                f,
                "monde incohérent, rien n'est écrit (le fichier existant est conservé) : {e}"
            ),
        }
    }
}

impl std::error::Error for SaveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SaveError::Io(e) => Some(e),
            SaveError::Integrity(e) | SaveError::Refused(e) => Some(e),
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
    compress(&postcard::to_allocvec(value).expect("serializing to memory cannot fail"))
}

/// The number of rows, then their columns.
fn encode_columns<T: Columnar>(rows: &[T]) -> Vec<u8> {
    let count = postcard::to_allocvec(&rows.len()).expect("serializing to memory cannot fail");
    compress(&T::write(rows, count))
}

/// The size of the raw bytes, then the bytes compressed.
fn compress(raw: &[u8]) -> Vec<u8> {
    let size = u32::try_from(raw.len()).expect("section larger than 4 GiB");
    let mut stored = size.to_le_bytes().to_vec();
    stored
        .extend(zstd::bulk::compress(raw, COMPRESSION).expect("compressing to memory cannot fail"));
    stored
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
        encode_columns(&world.persons),
        encode_columns(&world.contracts),
        encode(&world.rules),
        encode(&world.seasons),
        encode(&world.editions),
        encode(&world.entries),
        encode_columns(&world.fixtures),
        encode(&world.outcomes),
        encode(&world.qualifications),
        encode(&world.continental_editions),
        encode(&world.nation_coefficients),
        encode(&world.club_coefficients),
        encode(&world.sheets),
        encode_columns(&world.player_seasons),
        encode(&world.bans),
        encode(&world.clauses),
        encode(&world.payments),
        encode_columns(&world.accounts),
        encode(&world.sanctions),
        encode(&world.talks),
        encode_columns(&world.changes),
        encode(&world.seats),
        encode(&world.episodes),
        encode(&world.promises),
        encode(&world.departures),
        encode(&world.managers),
        encode(&world.decisions),
        encode(&world.packs),
        encode(&world.call_ups),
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

fn decompress(section: [u8; 4], stored: &[u8], max: usize) -> Result<Vec<u8>, SaveError> {
    let (size, compressed) = (stored.split_first_chunk()).ok_or(SaveError::Decode { section })?;
    let size = u32::from_le_bytes(*size) as usize;
    if size > max {
        return Err(SaveError::TooLarge { section });
    }
    match zstd::bulk::decompress(compressed, size) {
        Ok(raw) if raw.len() == size => Ok(raw),
        _ => Err(SaveError::Decode { section }),
    }
}

fn decode<T: DeserializeOwned>(
    section: [u8; 4],
    stored: &[u8],
    max: usize,
) -> Result<T, SaveError> {
    postcard::from_bytes(&decompress(section, stored, max)?)
        .map_err(|_| SaveError::Decode { section })
}

/// The rows a table announces, charged to `budget`, and the bytes after their number: an empty name
/// is one byte on disk but a few dozen in memory, so the section size alone does not bound the
/// allocation.
fn take_count<'a>(
    section: [u8; 4],
    raw: &'a [u8],
    row_bytes: usize,
    budget: &mut u64,
) -> Result<(usize, &'a [u8]), SaveError> {
    // postcard writes a sequence length as the same varint as a u64
    let (rows, rest): (u64, _) =
        postcard::take_from_bytes(raw).map_err(|_| SaveError::Decode { section })?;
    *budget = rows
        .checked_mul(row_bytes as u64)
        .and_then(|cost| budget.checked_sub(cost))
        .ok_or(SaveError::TooLarge { section })?;
    Ok((rows as usize, rest))
}

fn decode_table<T: DeserializeOwned>(
    section: [u8; 4],
    stored: &[u8],
    extra_row_bytes: usize,
    budget: &mut u64,
) -> Result<Vec<T>, SaveError> {
    let raw = decompress(section, stored, MAX_SECTION_BYTES)?;
    take_count(section, &raw, size_of::<T>() + extra_row_bytes, budget)?;
    postcard::from_bytes(&raw).map_err(|_| SaveError::Decode { section })
}

fn decode_columns<T: Columnar>(
    section: [u8; 4],
    stored: &[u8],
    budget: &mut u64,
) -> Result<Vec<T>, SaveError> {
    let raw = decompress(section, stored, MAX_SECTION_BYTES)?;
    let (count, columns) = take_count(section, &raw, size_of::<T>(), budget)?;
    T::read(count, columns).map_err(|_| SaveError::Decode { section })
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
    let mut budget = MAX_WORLD_BYTES;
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
        let b = &mut budget;
        match k {
            0 => w.meta = decode(section, stored, MAX_SECTION_BYTES)?,
            1 => {
                w.names = Names::from_strings(decode_table(section, stored, NAME_LOOKUP_BYTES, b)?)
            }
            2 => w.nations = decode_table(section, stored, 0, b)?,
            3 => w.cities = decode_table(section, stored, 0, b)?,
            4 => w.stadiums = decode_table(section, stored, 0, b)?,
            5 => w.clubs = decode_table(section, stored, 0, b)?,
            6 => w.teams = decode_table(section, stored, 0, b)?,
            7 => w.competitions = decode_table(section, stored, 0, b)?,
            8 => w.persons = decode_columns(section, stored, b)?,
            9 => w.contracts = decode_columns(section, stored, b)?,
            10 => w.rules = decode(section, stored, MAX_NESTED_BYTES)?,
            11 => w.seasons = decode_table(section, stored, 0, b)?,
            12 => w.editions = decode_table(section, stored, 0, b)?,
            13 => w.entries = decode_table(section, stored, 0, b)?,
            14 => w.fixtures = decode_columns(section, stored, b)?,
            15 => w.outcomes = decode_table(section, stored, 0, b)?,
            16 => w.qualifications = decode_table(section, stored, 0, b)?,
            17 => w.continental_editions = decode(section, stored, MAX_NESTED_BYTES)?,
            18 => w.nation_coefficients = decode_table(section, stored, 0, b)?,
            19 => w.club_coefficients = decode_table(section, stored, 0, b)?,
            20 => w.sheets = decode_table(section, stored, 0, b)?,
            21 => w.player_seasons = decode_columns(section, stored, b)?,
            22 => w.bans = decode_table(section, stored, 0, b)?,
            23 => w.clauses = decode_table(section, stored, 0, b)?,
            24 => w.payments = decode_table(section, stored, 0, b)?,
            25 => w.accounts = decode_columns(section, stored, b)?,
            26 => w.sanctions = decode_table(section, stored, 0, b)?,
            27 => w.talks = decode_table(section, stored, 0, b)?,
            28 => w.changes = decode_columns(section, stored, b)?,
            29 => w.seats = decode_table(section, stored, 0, b)?,
            30 => w.episodes = decode_table(section, stored, 0, b)?,
            31 => w.promises = decode_table(section, stored, 0, b)?,
            32 => w.departures = decode_table(section, stored, 0, b)?,
            33 => w.managers = decode_table(section, stored, 0, b)?,
            34 => w.decisions = decode_table(section, stored, 0, b)?,
            35 => w.packs = decode(section, stored, MAX_NESTED_BYTES)?,
            _ => w.call_ups = decode_table(section, stored, 0, b)?,
        }
    }
    if let Some(k) = seen.iter().position(|s| !s) {
        return Err(SaveError::MissingSection { section: TAGS[k] });
    }
    w.validate().map_err(SaveError::Integrity)?;
    w.rebuild_indexes();
    Ok(w)
}

/// Refuses a world that `load` would refuse, then writes `<path>.tmp`, syncs it and renames it
/// over `path`: a refused or failed save keeps the previous file.
pub fn save(world: &World, path: &Path) -> Result<(), SaveError> {
    world.validate().map_err(SaveError::Refused)?;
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
        crate::generate(
            &crate::GenParams::preset(crate::WorldSize::Demo),
            &crate::world::test_rules(),
            7,
        )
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
        let newer = FORMAT_VERSION + 1;
        b[8..12].copy_from_slice(&newer.to_le_bytes());
        assert!(matches!(
            from_bytes(&b),
            Err(SaveError::UnsupportedVersion { found, supported: FORMAT_VERSION }) if found == newer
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
    fn rejects_table_too_large_for_memory() {
        // Une section NAME de quelques octets qui annonce un milliard de noms (vides : 1 octet chacun).
        let mut sections = encode_sections(&demo());
        let rows = postcard::to_allocvec(&1_000_000_000u64).unwrap();
        sections[1].1 = compress(&rows);
        assert!(matches!(
            from_bytes(&write_container(&sections)),
            Err(SaveError::TooLarge { section }) if section == *b"NAME"
        ));
    }

    #[test]
    fn rejects_columns_that_do_not_match_their_row_count() {
        let persons = |rows: usize, data: &[u8]| {
            let mut sections = encode_sections(&demo());
            let mut raw = postcard::to_allocvec(&rows).unwrap();
            raw.extend_from_slice(data);
            sections[8].1 = compress(&raw);
            from_bytes(&write_container(&sections)).unwrap_err()
        };
        // more memory than a world may take, then rows without their data
        for rows in [usize::MAX, 1 << 30] {
            let e = persons(rows, &[]);
            assert!(matches!(e, SaveError::TooLarge { section } if section == *b"PERS"));
        }
        for data in [&[][..], &[0; 40]] {
            let e = persons(1_000_000, data);
            assert!(matches!(e, SaveError::Decode { section } if section == *b"PERS"));
        }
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
    fn rejects_oversized_rules_section() {
        // 4 MiB announced, far under MAX_SECTION_BYTES but over the cap for rules: refused before decompressing.
        let mut sections = encode_sections(&demo());
        let k = sections.iter().position(|(t, _)| t == b"RULE").unwrap();
        sections[k].1 = compress(&vec![0u8; 4 << 20]);
        assert!(matches!(
            from_bytes(&write_container(&sections)),
            Err(SaveError::TooLarge { section }) if section == *b"RULE"
        ));
    }

    #[test]
    fn shipped_rules_stay_far_under_the_rule_cap() {
        let raw = postcard::to_allocvec(&crate::world::test_rules()).unwrap();
        assert!(raw.len() < 64 << 10, "{} octets", raw.len());
        const { assert!(64 << 10 < MAX_NESTED_BYTES) };
    }

    #[test]
    fn missing_rules_section_is_reported() {
        let sections: Vec<_> = encode_sections(&demo())
            .into_iter()
            .filter(|(t, _)| t != b"RULE")
            .collect();
        assert!(matches!(
            from_bytes(&write_container(&sections)),
            Err(SaveError::MissingSection { section }) if section == *b"RULE"
        ));
    }

    #[test]
    fn roundtrip_preserves_competition_tables() {
        use crate::model::*;
        use ofm_core::Date;
        let d = |m, day| Date::from_ymd(2026, m, day).unwrap();
        let mut w = crate::world::tiny_world();
        w.teams.push(Team {
            owner: Owner::Club(ClubId(0)),
            kind: TeamKind::Under19,
        });
        w.rebuild_indexes();
        let s = w.add_season(Season {
            nation: Some(NationId(0)),
            start: d(7, 1),
            end: Date::from_ymd(2027, 6, 30).unwrap(),
            closed: false,
            international: false,
            synthetic: false,
        });
        let e = w.add_edition(Edition {
            competition: CompetitionId(0),
            season: s,
        });
        for team in [TeamId(0), TeamId(1)] {
            w.add_entry(Entry {
                team,
                edition: e,
                round: 1,
                seed: 1,
                cards: 0,
            });
            if team == TeamId(0) {
                w.open_accounts(s); // both teams are of the same club
            }
        }
        w.meta.today = d(8, 1);
        let f = w.add_fixture(Fixture {
            edition: e,
            round: 1,
            leg: 1,
            date: d(7, 20),
            home: TeamId(0),
            away: TeamId(1),
            venue: StadiumId(0),
            score: Some(Score {
                home: 1,
                away: 1,
                extra: Some((1, 0)),
                penalties: Some((4, 3)),
            }),
            moved_from: None,
        });
        w.add_outcome(Outcome {
            team: TeamId(0),
            edition: e,
            position: 1,
            reason: Reason::Won { fixture: Some(f) },
        });
        assert_eq!(w.validate(), Ok(()));
        assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
    }

    #[test]
    fn unknown_section_is_ignored() {
        let w = demo();
        let mut sections = encode_sections(&w);
        sections.push((*b"XTRA", compress(b"plus tard")));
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
    fn an_invalid_world_is_never_written() {
        let path = temp_path("invalid");
        save(&crate::world::tiny_world(), &path).unwrap();
        let before = std::fs::read(&path).unwrap();
        let mut w = crate::world::tiny_world();
        w.contracts[0].team = TeamId(999);
        let e = save(&w, &path).unwrap_err();
        assert!(
            matches!(&e, SaveError::Refused(i) if i.table == "contracts"),
            "{e}"
        );
        assert!(
            e.to_string()
                .starts_with("monde incohérent, rien n'est écrit"),
            "{e}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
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

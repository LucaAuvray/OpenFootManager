//! The texts of a content, from a folder or from one compressed file, and back.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::Problem;

/// The texts of a content by path, with '/' between folders.
pub type Files = BTreeMap<String, String>;

const MAGIC: [u8; 8] = *b"OFMPACK\0";
/// Of the container, not of what the texts say.
const VERSION: u32 = 1;
const HEADER: usize = 20;
/// All the texts of a content, uncompressed: a forged size never triggers a huge allocation.
const MAX_BYTES: usize = 256 << 20;
/// The kinds of files a content is made of; the others in its folder are left alone.
const KINDS: [&str; 3] = [".toml", ".csv", ".rhai"];
/// `rules/nations/x.toml` is the deepest.
const MAX_DEPTH: usize = 3;
/// Of zstd: texts pack once and load many times.
const COMPRESSION: i32 = 19;

/// The folders and the file name are plain words: nothing leads out of the content.
pub(crate) fn is_plain(path: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let parts: Vec<&str> = path.split('/').collect();
    let (name, folders) = parts.split_last().expect("a split has a part");
    let stem = KINDS.iter().find_map(|kind| name.strip_suffix(kind));
    parts.len() <= MAX_DEPTH
        && (folders.iter().copied().chain(stem)).all(|w| !w.is_empty() && w.chars().all(plain))
        && stem.is_some()
}

fn failed(path: &Path, e: &io::Error) -> Problem {
    Problem::new(path.display().to_string(), e.to_string())
}

/// A folder or a `.ofmpack` file.
pub fn read(path: &Path) -> Result<Files, Problem> {
    if path.is_dir() {
        let mut files = Files::new();
        read_folder(path, "", 1, &mut 0, &mut files)?;
        return Ok(files);
    }
    let size = fs::metadata(path).map_err(|e| failed(path, &e))?.len();
    if size > MAX_BYTES as u64 {
        return Err(Problem::new(path.display().to_string(), "trop volumineux"));
    }
    let bytes = fs::read(path).map_err(|e| failed(path, &e))?;
    read_archive(&bytes).map_err(|p| Problem::new(path.display().to_string(), p.text))
}

fn read_folder(
    folder: &Path,
    under: &str,
    depth: usize,
    total: &mut u64,
    files: &mut Files,
) -> Result<(), Problem> {
    let fail = |e: io::Error| failed(folder, &e);
    for entry in fs::read_dir(folder).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type().map_err(fail)?; // links are not followed
        let path = format!("{under}{name}");
        if kind.is_dir() && depth < MAX_DEPTH && !name.starts_with('.') {
            read_folder(&entry.path(), &format!("{path}/"), depth + 1, total, files)?;
        } else if kind.is_file() && KINDS.iter().any(|k| name.to_lowercase().ends_with(k)) {
            *total += entry.metadata().map_err(fail)?.len();
            if *total > MAX_BYTES as u64 {
                return Err(Problem::new(path, "contenu trop volumineux"));
            }
            let bytes = fs::read(entry.path()).map_err(|e| failed(&entry.path(), &e))?;
            let text = String::from_utf8(bytes).map_err(|_| {
                let say =
                    "ce texte n'est pas en UTF-8 : dans un tableur, enregistrer en « CSV UTF-8 »";
                Problem::new(&path, say)
            })?;
            files.insert(path, text);
        }
    }
    Ok(())
}

/// One file with all the texts: compressed, checksummed, the same bytes for the same texts.
pub fn archive(files: &Files) -> Vec<u8> {
    let mut raw = Vec::new();
    for (path, text) in files {
        for part in [path, text] {
            let len = u32::try_from(part.len()).expect("a text of a content is under 4 GiB");
            raw.extend_from_slice(&len.to_le_bytes());
            raw.extend_from_slice(part.as_bytes());
        }
    }
    let packed =
        zstd::bulk::compress(&raw, COMPRESSION).expect("compressing to memory cannot fail");
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&VERSION.to_le_bytes());
    let size = u32::try_from(raw.len()).expect("a content is under 4 GiB");
    let mut body = size.to_le_bytes().to_vec();
    body.extend_from_slice(&packed);
    out.extend_from_slice(&crc32fast::hash(&body).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// Reads what `archive` wrote; never panics on bad input.
pub fn read_archive(bytes: &[u8]) -> Result<Files, Problem> {
    let refuse = |why: &str| Problem::new("", why);
    if !bytes.starts_with(&MAGIC) {
        return Err(refuse(
            "ce n'est ni un dossier ni un contenu OpenFootManager",
        ));
    }
    if bytes.len() < HEADER {
        return Err(refuse("fichier tronqué"));
    }
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
    if word(8) != VERSION {
        let say = format!(
            "version {} inconnue de ce jeu ({VERSION} attendue)",
            word(8)
        );
        return Err(refuse(&say));
    }
    if crc32fast::hash(&bytes[16..]) != word(12) {
        return Err(refuse(
            "fichier abîmé ou tronqué (somme de contrôle fausse)",
        ));
    }
    let size = word(16) as usize;
    if size > MAX_BYTES {
        return Err(refuse("contenu trop volumineux"));
    }
    let raw = zstd::bulk::decompress(&bytes[HEADER..], size).map_err(|_| refuse("illisible"))?;
    let mut rest = raw.as_slice();
    let mut next = || -> Option<String> {
        let (len, after) = rest.split_first_chunk()?;
        let (part, after) = after.split_at_checked(u32::from_le_bytes(*len) as usize)?;
        rest = after;
        String::from_utf8(part.to_vec()).ok()
    };
    let mut files = Files::new();
    let mut read = 0;
    while read < size {
        let (path, text) = (next()).zip(next()).ok_or_else(|| refuse("illisible"))?;
        read += 8 + path.len() + text.len();
        files.insert(path, text);
    }
    Ok(files)
}

/// Brings the folder from the texts it was read with to new ones. Refuses, before it writes anything, a path that is not
/// one of a content and a file changed meanwhile by something else.
pub fn write_dir(folder: &Path, before: &Files, after: &Files) -> Result<(), Problem> {
    for path in before.keys().chain(after.keys()) {
        if !is_plain(path) {
            return Err(Problem::new(path, "ce n'est pas un fichier de contenu"));
        }
        let now = match fs::read(folder.join(path)) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(failed(&folder.join(path), &e)),
        };
        // already as wanted: a writing cut short is taken up again
        let is = |texts: &Files| now.as_deref() == texts.get(path).map(String::as_bytes);
        if !is(before) && !is(after) {
            let say = "ce fichier a changé depuis sa lecture : rien n'est écrit";
            return Err(Problem::new(path, say));
        }
    }
    for (path, text) in after.iter().filter(|(p, t)| before.get(*p) != Some(t)) {
        let to = folder.join(path);
        let write = || {
            fs::create_dir_all(to.parent().unwrap_or(folder))?;
            let temporary = to.with_extension("tmp");
            let mut file = fs::File::create(&temporary)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            fs::rename(&temporary, &to)
        };
        write().map_err(|e| failed(&to, &e))?;
    }
    for path in before.keys().filter(|p| !after.contains_key(*p)) {
        let gone = folder.join(path);
        match fs::remove_file(&gone) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(failed(&gone, &e)),
            _ => {}
        }
    }
    Ok(())
}

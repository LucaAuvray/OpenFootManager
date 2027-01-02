//! Pages and files of the sources, each asked once: what was read stays in a folder.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

use serde_json::Value;

/// Pages asked in one request.
const TOGETHER: usize = 40;
/// Between two requests: the sources are free and shared.
const PAUSE: Duration = Duration::from_secs(2);
const AGENT: &str = "ofm-content-import/0.1";

pub struct Library<'a> {
    /// Address of the wiki's `api.php`.
    pub wiki: &'a str,
    pub dir: PathBuf,
    pub tell: &'a dyn Fn(&str),
}

/// What is read of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Whole,
    /// Its introduction.
    Lead,
    /// The title of the same page on the wiki in French.
    French,
    /// And on the one in Spanish.
    Spanish,
    German,
    /// From another wiki, that of the one in English.
    English,
}

pub struct Page {
    /// Its own, when another one led to it.
    pub title: String,
    pub text: String,
}

/// Letters and digits as they are, the rest by its bytes: good in an address, and as the name of a file.
fn encoded(text: &str) -> String {
    let one = |b: u8| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => char::from(b).to_string(),
        _ => format!("%{b:02X}"),
    };
    text.bytes().map(one).collect()
}

impl Library<'_> {
    fn ask(&self, address: &str) -> Result<String, String> {
        // curl waits as long as the server asks before it tries again
        let options = [
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--compressed",
        ];
        let limits = ["--proto", "=https", "--retry", "6", "--max-time", "120"];
        let run = Command::new("curl")
            .args(options)
            .args(limits)
            .args(["--user-agent", AGENT, address])
            .output()
            .map_err(|e| format!("curl ne se lance pas : {e}"))?;
        sleep(PAUSE);
        if !run.status.success() {
            let why = String::from_utf8_lossy(&run.stderr);
            return Err(format!("{address} : {}", why.trim()));
        }
        String::from_utf8(run.stdout).map_err(|_| format!("{address} : ce n'est pas du texte"))
    }

    fn keep(&self, name: &str, text: &str) -> Result<(), String> {
        let path = self.dir.join(name);
        // written aside first: a page cut short would pass for the whole one
        let aside = self.dir.join("page.part");
        fs::create_dir_all(&self.dir)
            .and_then(|()| fs::write(&aside, text))
            .and_then(|()| fs::rename(&aside, &path))
            .map_err(|e| format!("{} : {e}", path.display()))
    }

    /// A text file at an address.
    pub fn file(&self, address: &str) -> Result<String, String> {
        let name = format!("{}.txt", encoded(address));
        if let Ok(text) = fs::read_to_string(self.dir.join(&name)) {
            return Ok(text);
        }
        (self.tell)(&format!("lecture de {address}"));
        let text = self.ask(address)?;
        self.keep(&name, &text)?;
        Ok(text)
    }

    /// Reads the parts of pages not read yet.
    pub fn fetch(&self, titles: &[String], part: Part) -> Result<(), String> {
        let kept = |t: &&String| self.dir.join(name_of(t, part)).exists();
        let mut missing: Vec<&String> = titles.iter().filter(|t| !kept(t)).collect();
        missing.sort_unstable();
        missing.dedup();
        let mut read = 0;
        for titles in missing.chunks(TOGETHER) {
            read += titles.len();
            (self.tell)(&format!("pages : {read} sur {}", missing.len()));
            self.fetch_together(titles, part)?;
        }
        Ok(())
    }

    fn fetch_together(&self, titles: &[&String], part: Part) -> Result<(), String> {
        let asked: Vec<String> = titles.iter().map(|t| encoded(t)).collect();
        let base = format!(
            "{}?action=query&format=json&formatversion=2&redirects=1&prop={}&titles={}",
            self.wiki,
            match part {
                Part::Whole => "revisions&rvprop=content&rvslots=main",
                Part::Lead => "revisions&rvprop=content&rvslots=main&rvsection=0",
                Part::French => "langlinks&lllang=fr&lllimit=max",
                Part::Spanish => "langlinks&lllang=es&lllimit=max",
                Part::German => "langlinks&lllang=de&lllimit=max",
                Part::English => "langlinks&lllang=en&lllimit=max",
            },
            asked.join("%7C"),
        );
        let (mut texts, mut leads) = (Vec::new(), Vec::new());
        let mut more = String::new();
        loop {
            let answer = self.ask(&format!("{base}{more}"))?;
            let answer: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
            if let Some(why) = answer.pointer("/error/info").and_then(Value::as_str) {
                return Err(format!("{} : {why}", self.wiki));
            }
            texts.extend(texts_of(&answer));
            leads.extend(leads_of(&answer));
            let Some(next) = answer.get("continue").and_then(Value::as_object) else {
                break;
            };
            let one = |(key, value): (&String, &Value)| {
                format!("&{key}={}", encoded(value.as_str().unwrap_or_default()))
            };
            more = next.iter().map(one).collect();
        }
        for asked in titles {
            let mut title = asked.as_str();
            // a page may lead to another one, that leads to a third
            for _ in 0..4 {
                let next = leads.iter().find(|(from, _)| from == title);
                title = next.map_or(title, |(_, to)| to);
            }
            let text = texts.iter().find(|(t, _)| t == title);
            let text = text.map_or("", |(_, text)| text);
            // an empty page is one that does not exist: it is not asked again
            self.keep(&name_of(asked, part), &format!("{title}\n{text}"))?;
        }
        Ok(())
    }

    /// A page read before; `None` when there is none.
    pub fn page(&self, title: &str, part: Part) -> Option<Page> {
        let text = fs::read_to_string(self.dir.join(name_of(title, part))).ok()?;
        let (title, text) = text.split_once('\n')?;
        (!text.is_empty()).then(|| Page {
            title: title.to_owned(),
            text: text.to_owned(),
        })
    }
}

// shortcut: two titles that differ by capitals only share a file on Windows, until two such pages are both needed
fn name_of(title: &str, part: Part) -> String {
    let kind = match part {
        Part::Whole => "page",
        Part::Lead => "intro",
        Part::French => "fr",
        Part::Spanish => "es",
        Part::German => "de",
        Part::English => "en",
    };
    format!("{kind}-{}.txt", encoded(title))
}

fn texts_of(answer: &Value) -> Vec<(String, String)> {
    let pages = answer.pointer("/query/pages").and_then(Value::as_array);
    let one = |page: &Value| {
        let text = page.pointer("/revisions/0/slots/main/content");
        let text = text.or(page.pointer("/langlinks/0/title"))?.as_str()?;
        Some((page["title"].as_str()?.to_owned(), text.to_owned()))
    };
    pages.into_iter().flatten().filter_map(one).collect()
}

/// Which title leads to which.
fn leads_of(answer: &Value) -> Vec<(String, String)> {
    let lists = ["/query/normalized", "/query/redirects"].map(|at| answer.pointer(at));
    let one = |lead: &Value| {
        let end = |key: &str| lead[key].as_str().map(str::to_owned);
        Some((end("from")?, end("to")?))
    };
    let lists = lists.into_iter().flatten().filter_map(Value::as_array);
    lists.flatten().filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_gives_texts_and_where_titles_lead() {
        let answer: Value = serde_json::from_str(
            r#"{"query":{"normalized":[{"from":"stade x","to":"Stade x"}],"redirects":[{"from":"Stade x","to":"Stade X"}],
            "pages":[{"title":"Stade X","revisions":[{"slots":{"main":{"content":"Bonjour"}}}]},{"title":"Rien","missing":true},{"title":"Y","langlinks":[{"lang":"fr","title":"Le Y"}]}]}}"#,
        )
        .unwrap();
        let texts = [("Stade X", "Bonjour"), ("Y", "Le Y")];
        assert_eq!(texts_of(&answer), texts.map(|(a, b)| (a.into(), b.into())));
        let leads = [("stade x", "Stade x"), ("Stade x", "Stade X")];
        assert_eq!(leads_of(&answer), leads.map(|(a, b)| (a.into(), b.into())));
        assert_eq!(encoded("Évian–T (B)"), "%C3%89vian%E2%80%93T%20%28B%29");
    }
}

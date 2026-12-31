//! Reading the text of a wiki page: templates, links and tables. Only what the pages of clubs and players need.

/// `{{name|1|key=value}}`: positional parameters are named "1", "2"…
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub params: Vec<(String, String)>,
}

impl Template {
    /// Empty when it is absent.
    pub fn get(&self, key: &str) -> &str {
        let found = self.params.iter().find(|(k, _)| k == key);
        found.map_or("", |(_, value)| value.as_str())
    }

    /// The positional ones, in order.
    pub fn listed(&self) -> impl Iterator<Item = &str> {
        let own = |(k, _): &&(String, String)| k.bytes().all(|b| b.is_ascii_digit());
        self.params.iter().filter(own).map(|(_, v)| v.as_str())
    }
}

/// The text without its comments and its references.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tag = &rest[at..];
        let end = if tag.starts_with("<!--") {
            tag.find("-->").map(|e| e + 3)
        } else if tag.starts_with("<ref") && !tag.starts_with("<references") {
            let open = tag.find('>').unwrap_or(tag.len() - 1);
            if tag[..open].ends_with('/') {
                Some(open + 1)
            } else {
                tag.find("</ref>").map(|e| e + 6)
            }
        } else {
            out.push('<');
            Some(1)
        };
        rest = &tag[end.unwrap_or(tag.len())..];
    }
    out + rest
}

/// Where the template or the link opened at the start of `text` ends.
fn closed(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut depth, mut i) = (0usize, 0);
    while i + 1 < bytes.len() {
        match &bytes[i..i + 2] {
            b"{{" | b"[[" => depth += 1,
            b"}}" | b"]]" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i + 2);
                }
            }
            _ => {
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    None
}

/// Cuts at the `mark`s that are in no template and no link.
fn split<'a>(text: &'a str, mark: &str) -> Vec<&'a str> {
    let bytes = text.as_bytes();
    let (mut parts, mut from, mut i) = (Vec::new(), 0, 0);
    while i < bytes.len() {
        let opens = bytes[i..].starts_with(b"{{") || bytes[i..].starts_with(b"[[");
        if opens && let Some(end) = closed(&text[i..]) {
            i += end;
        } else if bytes[i..].starts_with(mark.as_bytes()) {
            parts.push(&text[from..i]);
            i += mark.len();
            from = i;
        } else {
            i += 1;
        }
    }
    parts.push(&text[from..]);
    parts
}

fn template(inner: &str) -> Template {
    let mut parts = split(inner, "|").into_iter();
    let name = parts.next().unwrap_or_default().trim().to_lowercase();
    let mut count = 0;
    let params = parts.map(|part| {
        let key = part.split_once('=').map(|(key, value)| (key.trim(), value));
        match key.filter(|(key, _)| !key.contains(['[', '{', '<', '"'])) {
            Some((key, value)) => (key.to_owned(), value.trim().to_owned()),
            None => {
                count += 1;
                (count.to_string(), part.trim().to_owned())
            }
        }
    });
    Template {
        params: params.collect(),
        name,
    }
}

/// The templates whose name, in small letters, is `wanted`, wherever they are, with their places.
pub fn templates(text: &str, wanted: impl Fn(&str) -> bool) -> Vec<(usize, Template)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("{{") {
        let at = from + at;
        from = at + 2;
        let name = text[from..]
            .split(['|', '}', '\n'])
            .next()
            .unwrap_or_default();
        if wanted(&name.trim().to_lowercase())
            && let Some(end) = closed(&text[at..])
        {
            found.push((at, template(&text[from..at + end - 2])));
        }
    }
    found
}

/// The page and the words of the first link.
pub fn link(text: &str) -> Option<(String, String)> {
    let at = text.find("[[")?;
    let end = closed(&text[at..])?;
    let inner = &text[at + 2..at + end - 2];
    let (page, words) = inner.split_once('|').unwrap_or((inner, inner));
    let page = page.split('#').next().unwrap_or_default();
    Some((title(page), plain(words)))
}

/// As the site writes it: a capital first, no underscores.
fn title(page: &str) -> String {
    let page = page.trim().replace('_', " ");
    let mut letters = page.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => page,
    }
}

/// Templates that only dress the last thing they are given.
const DRESS: [&str; 7] = [
    "nowrap", "nobreak", "small", "sort", "sortname", "nobold", "abbr",
];

/// The words a reader sees.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['[', '{', '<', '\'', '&']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let taken = if rest.starts_with("[[") {
            closed(rest).inspect(|end| {
                let inner = &rest[2..end - 2];
                out.push_str(&plain(inner.rsplit('|').next().unwrap_or(inner)));
            })
        } else if rest.starts_with("{{") {
            closed(rest).inspect(|end| {
                let t = template(&rest[2..end - 2]);
                if t.name == "sortname" {
                    out.push_str(&t.listed().take(2).collect::<Vec<_>>().join(" "));
                } else if DRESS.contains(&t.name.as_str()) {
                    out.push_str(&plain(t.listed().last().unwrap_or_default()));
                }
            })
        } else if rest.starts_with('<') {
            out.push(' ');
            rest.find('>').map(|end| end + 1)
        } else if rest.starts_with("''") {
            rest.find(|c| c != '\'').or(Some(rest.len())) // bold and italics
        } else {
            let signs = [("&nbsp;", " "), ("&ndash;", "–"), ("&amp;", "&")];
            let sign = signs.into_iter().find(|s| rest.starts_with(s.0));
            sign.map(|(sign, letter)| {
                out.push_str(letter);
                sign.len()
            })
        };
        let taken = taken.unwrap_or_else(|| {
            out.push_str(&rest[..1]);
            1
        });
        rest = &rest[taken..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Titles of sections and where each one starts.
pub fn headings(text: &str) -> Vec<(usize, String)> {
    let mut at = 0;
    let mut found = Vec::new();
    for line in text.split_inclusive('\n') {
        let bare = line.trim();
        if bare.len() > 4 && bare.starts_with("==") && bare.ends_with("==") {
            found.push((at, plain(bare.trim_matches('='))));
        }
        at += line.len();
    }
    found
}

/// The first table of a text, cell by cell; a cell over several rows or columns is in each of them.
pub fn table(text: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<(usize, usize, String)>> = Vec::new(); // columns and rows it covers
    let Some(at) = text.find("{|") else {
        return Vec::new();
    };
    let mut inner = 0;
    for line in text[at..].lines().skip(1) {
        let line = line.trim();
        if line.starts_with("{|") {
            inner += 1; // a table in a cell
        }
        if inner > 0 {
            inner -= usize::from(line.starts_with("|}"));
            continue;
        }
        if line.starts_with("|}") {
            break;
        } else if line.starts_with("|-") {
            rows.push(Vec::new());
        } else if line.starts_with("|+") {
            continue;
        } else if let Some(cells) = line.strip_prefix(['|', '!']) {
            if rows.is_empty() {
                rows.push(Vec::new());
            }
            let row = rows.last_mut().expect("just added");
            let by_bars = split(cells, "||").into_iter();
            let by_marks = |part| match line.starts_with('!') {
                true => split(part, "!!"),
                false => vec![part],
            };
            row.extend(by_bars.flat_map(by_marks).map(cell));
        } else if let Some(cell) = rows.last_mut().and_then(|row| row.last_mut()) {
            cell.2 += " ";
            cell.2 += line;
        }
    }
    rows.retain(|row| !row.is_empty());
    let mut grid: Vec<Vec<String>> = Vec::new();
    let mut above: Vec<(usize, String)> = Vec::new(); // rows still to cover, by column
    for row in rows {
        let mut out = Vec::new();
        let mut cells = row.into_iter();
        loop {
            let column = out.len();
            if let Some((left, text)) = above.get_mut(column).filter(|a| a.0 > 0) {
                *left -= 1;
                out.push(text.clone());
                continue;
            }
            let Some((columns, rows, text)) = cells.next() else {
                break;
            };
            for _ in 0..columns {
                let column = out.len();
                if above.len() <= column {
                    above.resize(column + 1, (0, String::new()));
                }
                above[column] = (rows - 1, text.clone());
                out.push(text.clone());
            }
        }
        grid.push(out);
    }
    grid
}

/// What a cell covers, and its text.
fn cell(text: &str) -> (usize, usize, String) {
    let parts = split(text, "|");
    let (dress, text) = match parts[..] {
        [dress, text, ..] => (dress, text),
        _ => ("", text),
    };
    let covers = |key: &str| {
        let value = dress.split(key).nth(1).unwrap_or_default();
        let value = value.trim_start_matches([' ', '=', '"']);
        let digits = value.split(|c: char| !c.is_ascii_digit()).next();
        let count = digits.and_then(|d| d.parse().ok()).unwrap_or(1);
        usize::clamp(count, 1, 100)
    };
    (covers("colspan"), covers("rowspan"), text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_read_with_what_they_hold() {
        let text = "a {{Infobox x\n| name = Ilo\n| club = [[FC A|A]] {{small|(loan)}}\n| y1=2020 }} {{fs player|no=1|name=[[B|C]]}}";
        let found = templates(text, |n| n == "infobox x" || n == "fs player");
        assert_eq!(found.len(), 2);
        let first = &found[0].1;
        assert_eq!(first.get("name"), "Ilo");
        assert_eq!(first.get("club"), "[[FC A|A]] {{small|(loan)}}");
        assert_eq!((first.get("y1"), first.get("z")), ("2020", ""));
        assert_eq!(link(found[1].1.get("name")), Some(("B".into(), "C".into())));
        // cut short: nothing is read
        assert!(templates("{{infobox x|a=1", |_| true).is_empty());
    }

    #[test]
    fn what_is_left_is_what_a_reader_sees() {
        let text = "'''Ilo'''<ref name=\"a\">{{x}}</ref> [[stade x|Le Stade]]<!-- no --><ref name=a/> &amp; {{nowrap|[[Y]]}}{{flag|z}}<br/>fin";
        assert_eq!(plain(&clean(text)), "Ilo Le Stade & Y fin");
        assert_eq!(
            link("[[stade x#a|b]]"),
            Some(("Stade x".into(), "b".into()))
        );
        assert_eq!(link("[[stade"), None);
        assert_eq!(plain("l'été [ouvert"), "l'été [ouvert");
    }

    #[test]
    fn a_table_is_a_grid_whatever_its_cells_cover() {
        let text = "{| class=\"x\"\n|+ titre\n|-\n!rowspan=\"2\"|Club\n!rowspan=2|Season\n!colspan=\"3\"|League\n|-\n!Division!!Apps!!Goals\n|-\n|rowspan=\"2\"|[[A]]\n|2020–21\n|[[L]]||12||3\n|-\n|2021–22||[[L2|Ligue]]||{{x|a||b}}4\n|1\n|}\n| dehors";
        let grid = table(text);
        let expected = [
            ["Club", "Season", "League", "League", "League"],
            ["Club", "Season", "Division", "Apps", "Goals"],
            ["[[A]]", "2020–21", "[[L]]", "12", "3"],
            ["[[A]]", "2021–22", "[[L2|Ligue]]", "{{x|a||b}}4", "1"],
        ];
        assert_eq!(grid, expected);
    }

    #[test]
    fn sections_are_found() {
        let text = "x\n== Joueurs ==\ny\n=== [[Current]] squad ===\n== a";
        assert_eq!(
            headings(text),
            [(2, "Joueurs".into()), (18, "Current squad".into())]
        );
    }
}

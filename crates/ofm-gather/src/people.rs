//! What the pages of clubs and players say of someone: facts only, never their words.

use ofm_content::plain as simple;
use ofm_core::Date;
use ofm_rules::Position;
use ofm_world::Foot;

use crate::results::month;
use crate::wiki::{self, Template, clean, link, plain};

/// A line of the squad on the page of a club.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// Of his own page, when he has one.
    pub page: Option<String>,
    pub name: String,
    /// Three letters.
    pub nation: String,
    /// "GK", "DF", "MF" or "FW".
    pub line: String,
    pub captain: Captain,
    /// He goes back to another club at the end of the season.
    pub loan: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Captain {
    No,
    Vice,
    First,
}

/// Fewer players make a section on loans or on an academy.
const SQUAD: usize = 11;

/// The players of the first section that lists a squad, save those it says are lent to another club.
pub fn squad(text: &str) -> Vec<Member> {
    let lines = first_squad(&clean(text), is_player);
    let lent = |line: &&Template| {
        let other = plain(line.get("other")).to_lowercase();
        other.contains("on loan to") || other.starts_with("at ") && other.contains(" until ")
    };
    lines.iter().filter(|l| !lent(l)).map(member).collect()
}

fn is_player(template: &str) -> bool {
    (template.starts_with("fs") || template.contains("squad")) && template.ends_with("player")
}

/// The lines of the first section with enough of them.
fn first_squad(text: &str, wanted: impl Fn(&str) -> bool) -> Vec<Template> {
    let lines = wiki::templates(text, wanted);
    let mut starts: Vec<usize> = wiki::headings(text).into_iter().map(|h| h.0).collect();
    starts.push(text.len());
    let within = |from: usize, to: usize| {
        let from = lines.partition_point(|l| l.0 < from);
        &lines[from..lines.partition_point(|l| l.0 < to)]
    };
    let sections = starts.windows(2).map(|w| within(w[0], w[1]));
    let first = sections.into_iter().find(|s| s.len() >= SQUAD);
    let lines = first.unwrap_or_default().iter();
    lines.map(|(_, line)| line.clone()).collect()
}

fn member(line: &Template) -> Member {
    let name = line.get("name");
    let own = link(name);
    let other = plain(line.get("other")).to_lowercase();
    let captain = match other.contains("captain") {
        true if other.contains("vice") || other.contains("3rd") || other.contains("third") => {
            Captain::Vice
        }
        true => Captain::First,
        false => Captain::No,
    };
    Member {
        name: plain(name),
        page: own.map(|(page, _)| page),
        nation: line.get("nat").trim().to_uppercase(),
        line: line.get("pos").trim().to_uppercase(),
        captain,
        loan: other.contains("on loan from"),
    }
}

/// A line of the squad on the page of a club in another language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SquadLine {
    pub first_name: String,
    pub last_name: String,
    pub birth: Option<Date>,
    /// The year his contract ends in.
    pub until: Option<u16>,
    /// The title of his page in that language, when it is read too.
    pub page: Option<String>,
}

pub fn french_squad(text: &str) -> Vec<SquadLine> {
    let text = clean(text);
    let lines = wiki::templates(&text, |n| n == "feff joueur");
    let one = |(_, line): &(usize, Template)| {
        let part = |key: &str| line.get(key).parse::<u16>().ok();
        let birth = (|| {
            let (month, day) = (
                part("mois")?.try_into().ok()?,
                part("jour")?.try_into().ok()?,
            );
            Date::from_ymd(part("an")?.into(), month, day)
        })();
        SquadLine {
            first_name: plain(line.get("prénom")),
            last_name: plain(line.get("nom")),
            birth,
            until: last_year(line.get("contrat")),
            page: None,
        }
    };
    lines.iter().map(one).collect()
}

fn last_year(text: &str) -> Option<u16> {
    let text = plain(text);
    let mut numbers = text.rsplit(|c: char| !c.is_ascii_digit());
    numbers.find(|y| y.len() == 4)?.parse().ok()
}

/// The squad of a page in Spanish; those it lends out are not in it.
pub fn spanish_squad(text: &str) -> Vec<SquadLine> {
    let own =
        |n: &str| n == "jugador de fútbol" || n == "jugador de fútbol con esquema" || is_player(n);
    let one = |line: &Template| {
        let given = |keys: [&str; 2]| plain(keys.map(|k| line.get(k)).join(" ").trim());
        let name = given(["nombre", "name"]).replace(['"', '«', '»'], "");
        let (first, last) = name.split_once(' ').unwrap_or(("", &name));
        let age = wiki::templates(line.get("edad"), |n| n == "edad");
        let birth = age.first().and_then(|(_, age)| {
            let mut parts = age.listed().map(|p| p.trim().parse::<u16>().ok());
            let (day, month, year) = (parts.next()??, parts.next()??, parts.next()??);
            Date::from_ymd(year.into(), month.try_into().ok()?, day.try_into().ok()?)
        });
        SquadLine {
            first_name: first.to_owned(),
            last_name: last.trim().to_owned(),
            birth,
            until: plain(line.get("contrato")).trim().parse().ok(),
            page: None,
        }
    };
    first_squad(&clean(text), own).iter().map(one).collect()
}

/// The squads of a page in German, that of the second team too: their tables, or else the pages they lead to.
pub fn german_squad(text: &str) -> Vec<SquadLine> {
    let text = clean(text);
    let heads = wiki::headings(&text);
    let mut found = Vec::new();
    for (i, (at, title)) in heads.iter().enumerate() {
        let title = title.to_lowercase();
        if !title.contains("kader") && title != "spieler" {
            continue;
        }
        let section = &text[*at..heads.get(i + 1).map_or(text.len(), |h| h.0)];
        let lines = german_table(&wiki::table(section));
        if lines.is_empty() {
            let links = section.match_indices("[[");
            found.extend(links.filter_map(|(at, _)| german_name(&section[at..])));
        } else {
            found.extend(lines);
        }
    }
    found
}

fn german_table(grid: &[Vec<String>]) -> Vec<SquadLine> {
    let column = |row: &[String], wanted: fn(&str) -> bool| {
        (row.iter()).position(|cell| wanted(&plain(cell).to_lowercase()))
    };
    let named = |row: &Vec<String>| column(row, |c| c == "spieler" || c == "name");
    let Some((top, name)) = (grid.iter().enumerate()).find_map(|(i, r)| Some((i, named(r)?)))
    else {
        return Vec::new();
    };
    let birth = column(&grid[top], |c| c.starts_with("geb"));
    let until = column(&grid[top], |c| c.starts_with("vertrag bis"));
    let line = |row: &Vec<String>| {
        let cell = |at: Option<usize>| row.get(at?).map(String::as_str);
        Some(SquadLine {
            birth: cell(birth).and_then(german_day),
            until: cell(until).and_then(last_year),
            ..german_name(cell(Some(name))?)?
        })
    };
    // a title over the whole table names nobody
    let apart = |row: &&Vec<String>| row.iter().any(|cell| *cell != row[0]);
    (grid[top + 1..].iter().filter(apart).filter_map(line)).collect()
}

/// A name and the page it leads to, at the start of a text.
fn german_name(text: &str) -> Option<SquadLine> {
    let told = wiki::templates(text, |n| n == "personzelle");
    let (first, last, page) = if let Some((_, told)) = told.first() {
        let mut parts = told.listed().map(plain);
        let (first, last) = (parts.next()?, parts.next().unwrap_or_default());
        let page = parts.next().unwrap_or_else(|| match told.get("k") {
            "" => format!("{first} {last}"),
            more => format!("{first} {last} ({more})"),
        });
        (first, last, told.get("nl").is_empty().then_some(page))
    } else {
        let to = link(text);
        let name = to
            .as_ref()
            .map_or_else(|| plain(text), |(_, name)| name.clone());
        let (first, last) = name.split_once(' ').unwrap_or(("", &name));
        (first.to_owned(), last.to_owned(), to.map(|(page, _)| page))
    };
    (!last.is_empty()).then_some(SquadLine {
        first_name: first,
        last_name: last,
        birth: None,
        until: None,
        page,
    })
}

/// "2004-01-07", "7. Januar 2004" or "07.01.2004", in a template or not.
fn german_day(text: &str) -> Option<Date> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mär", "apr", "mai", "jun", "jul", "aug", "sep", "okt", "nov", "dez",
    ];
    let own = wiki::templates(text, |n| n == "datumzelle");
    let own = own.first().and_then(|(_, own)| own.listed().next());
    let text = plain(own.unwrap_or(text)).to_lowercase();
    let mut parts = text.split([' ', '.', '-', '(']).filter(|p| !p.is_empty());
    let (a, month, c) = (parts.next()?, parts.next()?, parts.next()?);
    let word = || MONTHS.iter().position(|m| month.starts_with(m));
    let month = (month.parse().ok()).or_else(|| Some(word()? as u8 + 1))?;
    let (year, day) = if a.len() == 4 { (a, c) } else { (c, a) };
    Date::from_ymd(year.parse().ok()?, month, day.parse().ok()?)
}

/// What the page of a player in German says on a day, its clubs by their titles there. His national team is left out.
pub fn german_career(text: &str, today: Date) -> Career {
    let text = clean(text);
    let boxes = wiki::templates(&text, |n| n == "infobox fußballspieler");
    let Some((_, own)) = boxes.first() else {
        return Career::default();
    };
    let updated = german_day(own.get("lgupdate")).filter(|d| *d <= today);
    let now = season_of(updated.unwrap_or(today));
    let stations = wiki::templates(own.get("vereine_tabelle"), |n| n == "team-station");
    let spells = stations.iter().filter_map(|(_, station)| {
        let mut parts = station.listed();
        let (years, club, played) = (parts.next()?, parts.next()?, parts.next()?);
        let goals = played.split_once('(').and_then(|(_, goals)| number(goals));
        Some(spell(
            plain(years).as_str(),
            club,
            (number(played)?, goals),
            now,
        ))
    });
    let place = plain(own.get("position")).to_lowercase();
    let (positions, exact) = exact_positions(&place, &text.to_lowercase(), &GERMAN_POSITIONS);
    Career {
        birth: german_day(own.get("geburtstag")),
        height: height(&own.get("größe").replace(',', ".")),
        left: place.contains("link"),
        positions,
        exact,
        seasons: spells.flatten().collect(),
        updated,
        ..Career::default()
    }
}

/// The line of someone: the one with his names, or the only one that has all those of the shorter name.
pub fn same_name<'a>(name: &str, lines: &'a [SquadLine]) -> Option<&'a SquadLine> {
    let words =
        |name: &str| -> Vec<String> { simple(name).split('-').map(str::to_owned).collect() };
    let own = words(name);
    let whole = |l: &SquadLine| words(&format!("{} {}", l.first_name, l.last_name));
    let within = |a: &[String], b: &[String]| a.iter().all(|w| b.contains(w));
    lines.iter().find(|l| whole(l) == own).or_else(|| {
        let close = |l: &&SquadLine| {
            let other = whole(l);
            within(&own, &other) || within(&other, &own)
        };
        let mut found = lines.iter().filter(close);
        found.next().filter(|_| found.next().is_none())
    })
}

/// The foot his page in French names.
pub fn french_foot(text: &str) -> Option<Foot> {
    let text = clean(text);
    let boxes = wiki::templates(&text, |n| n.starts_with("infobox"));
    let foot = plain(boxes.first()?.1.get("pied")).to_lowercase();
    match foot {
        f if f.contains("ambi") || f.contains("deux") => Some(Foot::Both),
        f if f.contains("gauch") => Some(Foot::Left),
        f if f.contains("droit") => Some(Foot::Right),
        _ => None,
    }
}

/// Some matches of a player for a club, in one season.
#[derive(Clone, Debug, PartialEq)]
pub struct Season {
    /// The year it starts in.
    pub year: i32,
    pub club: Club,
    /// The page of the league, without the year; `None` when only the club is known.
    pub league: Option<String>,
    pub matches: f64,
    pub goals: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Club {
    pub page: String,
    /// Its second team, or one of its academy.
    pub reserve: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Career {
    pub birth: Option<Date>,
    pub height: Option<u8>,
    /// His own first.
    pub positions: Vec<Position>,
    /// Those his own may be, when his box only says "defender".
    pub vague: Option<&'static [Position]>,
    /// The title of the page of his club.
    pub club: Option<String>,
    /// His page tells his own, one way or another.
    pub exact: bool,
    /// He plays on the left: "left-back".
    pub left: bool,
    pub seasons: Vec<Season>,
    /// Matches with his national team, and the year of the last ones.
    pub caps: u32,
    pub last_cap: i32,
    /// Day of the last matches counted.
    pub updated: Option<Date>,
}

/// What the page of a player says on a day.
pub fn career(text: &str, today: Date) -> Career {
    let text = clean(text);
    let of_player = |n: &str| {
        ["football", "soccer"]
            .map(|s| format!("infobox {s} bio"))
            .iter()
            .any(|s| n.starts_with(s))
    };
    let boxes = wiki::templates(&text, of_player);
    let Some((_, own)) = boxes.first() else {
        return Career::default();
    };
    let first = |keys: &[&str]| {
        let known = keys.iter().map(|k| own.get(k));
        known
            .into_iter()
            .find(|v| !v.is_empty())
            .unwrap_or_default()
            .to_owned()
    };
    let place = plain(&first(&["position"])).to_lowercase();
    let updated = day(&plain(&first(&["club_update", "club-update", "pcupdate"])));
    let updated = updated.filter(|d| *d <= today);
    let now = season_of(updated.unwrap_or(today));

    let mut seasons = by_season(&text);
    let last = seasons.iter().map(|s| s.year).max();
    let spells = (1..=40).filter_map(|n| {
        let count = |key: &str| number(own.get(&format!("{key}{n}")));
        let years = plain(own.get(&format!("years{n}")));
        let club = own.get(&format!("clubs{n}"));
        Some(spell(&years, club, (count("caps")?, count("goals")), now))
    });
    let spells = spells.flatten();
    seasons.extend(spells.filter(|s| last.is_none_or(|last| s.year > last)));

    let (positions, exact) = exact_positions(&place, &text.to_lowercase(), &POSITIONS);
    let mut found = Career {
        birth: birth(&first(&["birth_date", "dateofbirth"])),
        height: height(&first(&["height"])),
        left: on_the_left(&place, &text.to_lowercase()),
        positions,
        exact,
        vague: named(&place, &POSITIONS).first().and_then(|w| family(w.0)),
        club: link(&first(&["currentclub", "current_club"])).map(|(page, _)| page),
        seasons,
        updated,
        ..Career::default()
    };
    for n in 1..=12 {
        let team = plain(own.get(&format!("nationalteam{n}")));
        let young = team.contains("U-") || team.contains(" U") || team.contains("nder-");
        let special = ["Olympic", " B", "XI", "amateur"];
        if team.is_empty() || young || special.iter().any(|s| team.contains(s)) {
            continue;
        }
        let caps = number(own.get(&format!("nationalcaps{n}"))).unwrap_or(0.0) as u32;
        let years = plain(own.get(&format!("nationalyears{n}")));
        if caps > 0 {
            found.caps = caps;
            found.last_cap = span(&years, now).map_or(now, |(_, last)| last);
        }
    }
    found
}

/// The first year of the season a day is in.
fn season_of(day: Date) -> i32 {
    let (year, month, _) = day.ymd();
    year - i32::from(month < 7)
}

/// The seasons one spell of the summary covers, its matches and its goals shared between them.
fn spell(years: &str, club: &str, (matches, goals): (f64, Option<f64>), now: i32) -> Vec<Season> {
    let (Some(club), Some((first, last))) = (team(club), span(years, now)) else {
        return Vec::new();
    };
    let goals = goals.unwrap_or(0.0);
    let seasons = f64::from(last - first + 1);
    let one = |year| Season {
        year,
        club: club.clone(),
        league: None,
        matches: matches / seasons,
        goals: goals / seasons,
    };
    (first..=last).map(one).collect()
}

/// First and last season of "2019–2022", "2021" or "2024–": a spell ends in the summer.
fn span(years: &str, now: i32) -> Option<(i32, i32)> {
    let mut parts = years.split(['–', '-', '−']).map(str::trim);
    let year = |text: &str| text.get(..4)?.parse::<i32>().ok();
    let first = year(parts.next()?)?;
    let last = match parts.next() {
        None => first,
        Some(end) => year(end).map_or(now, |end| end - 1),
    };
    Some((first, last.max(first)))
}

fn team(text: &str) -> Option<Club> {
    let (page, _) = link(text)?;
    let words = plain(text);
    let words = words.trim_start_matches('→').replace("(loan)", "");
    let reserve = is_reserve(&words);
    Some(Club { page, reserve })
}

/// Whether the name of a team is that of a second one, or of an academy.
pub fn is_reserve(name: &str) -> bool {
    let last = name.split_whitespace().last().unwrap_or_default();
    let marks = [
        "B", "II", "2", "C", "III", "U19", "U21", "U23", "U20", "U18",
    ];
    let named = ["Reserves", "Jong ", "Academy", " Youth"];
    marks.contains(&last) || named.iter().any(|n| name.contains(n))
}

/// The table of his career, season by season.
fn by_season(text: &str) -> Vec<Season> {
    let sections = wiki::headings(text);
    let is_stats = |h: &str| {
        let h = h.to_lowercase();
        h.contains("statistics") || h == "club"
    };
    let starts = sections.iter().filter(|h| is_stats(&h.1)).map(|h| h.0);
    let read = |from: usize| Some(rows(&wiki::table(&text[from..]))).filter(|r| !r.is_empty());
    starts.into_iter().find_map(read).unwrap_or_default()
}

fn rows(grid: &[Vec<String>]) -> Vec<Season> {
    let [head, under, body @ ..] = grid else {
        return Vec::new();
    };
    let find = |row: &[String], from: usize, words: &[&str]| {
        let named = |cell: &String| {
            let cell = plain(cell).to_lowercase();
            words.iter().any(|w| cell.starts_with(w))
        };
        Some(from + row.get(from..)?.iter().position(named)?)
    };
    let columns = || {
        let club = find(head, 0, &["club", "team"])?;
        let season = find(head, 0, &["season", "year"])?;
        let league = find(under, 0, &["division", "league", "level"])?;
        let matches = find(under, league + 1, &["app", "cap", "match"])?;
        Some((
            club,
            season,
            league,
            matches,
            find(under, matches + 1, &["goal"]),
        ))
    };
    let Some((club, season, league, matches, goals)) = columns() else {
        return Vec::new();
    };
    // a page is linked the first time only
    let mut linked: Vec<(String, String)> = Vec::new();
    let mut found = Vec::new();
    for row in body {
        let cell = |at: usize| row.get(at).map_or("", String::as_str);
        let year = plain(cell(season));
        let Some(year) = year.get(..4).and_then(|y| y.parse().ok()) else {
            continue; // a total
        };
        let words = plain(cell(league));
        if let Some((page, _)) = link(cell(league)) {
            linked.retain(|l| l.0 != words);
            linked.push((words.clone(), page));
        }
        let page = linked.iter().find(|l| l.0 == words).map(|l| &l.1);
        let (Some(club), Some(matches)) = (team(cell(club)), number(cell(matches))) else {
            continue;
        };
        found.push(Season {
            year,
            club,
            league: Some(without_year(page.unwrap_or(&words)).to_owned())
                .filter(|l| l.chars().any(char::is_alphabetic)),
            matches,
            goals: goals.and_then(|g| number(cell(g))).unwrap_or(0.0),
        });
    }
    found
}

/// "2019–20 First League" is a season of "First League".
pub fn without_year(page: &str) -> &str {
    let digits = |c: char| c.is_ascii_digit() || "–-/ ".contains(c);
    let rest = page.trim_start_matches(digits);
    // "2. Liga" and the like keep their number
    match page.get(..4).is_some_and(|y| y.parse::<u16>().is_ok()) {
        true => rest.trim(),
        false => page.trim(),
    }
}

/// The first number of a cell; `None` for a dash.
fn number(text: &str) -> Option<f64> {
    let text = plain(text);
    let digits = text.trim_start_matches(['(', '\u{200e}', ' ']);
    let end = digits.find(|c: char| !c.is_ascii_digit());
    digits[..end.unwrap_or(digits.len())].parse().ok()
}

fn birth(text: &str) -> Option<Date> {
    let of_birth = |n: &str| n.starts_with("birth") || n.starts_with("bda");
    let found = wiki::templates(text, of_birth);
    let Some((_, own)) = found.first() else {
        return day(&plain(text));
    };
    let parts: Vec<&str> = own.listed().filter(|p| !p.is_empty()).collect();
    if let [year, m, d, ..] = parts[..]
        && let Ok(year) = year.parse()
    {
        return Date::from_ymd(year, m.parse().ok().or_else(|| month(m))?, d.parse().ok()?);
    }
    day(parts.first()?)
}

/// "10 May 2025" or "May 10, 2025", among other words.
fn day(text: &str) -> Option<Date> {
    let words: Vec<&str> = text
        .split([' ', ',', '(', ')'])
        .filter(|w| !w.is_empty())
        .collect();
    words.windows(3).find_map(|w| {
        let (m, d) = match (month(w[0]), month(w[1])) {
            (_, Some(m)) if w[0].parse::<u8>().is_ok() => (m, w[0]),
            (Some(m), _) => (m, w[1]),
            _ => return None,
        };
        Date::from_ymd(w[2].parse().ok()?, m, d.parse().ok()?)
    })
}

/// In centimetres, from metres, centimetres, or feet and inches.
fn height(text: &str) -> Option<u8> {
    let numbers: Vec<f64> = text
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter_map(|n| n.parse().ok())
        .collect();
    let sound = |cm: f64| {
        (140.0..=220.0)
            .contains(&cm)
            .then_some(cm.round().max(0.0) as u8)
    };
    // "1.84", not the 2 of "6 ft 2 in"
    let metres = |n: f64| sound(n * 100.0).filter(|_| n.fract() > 0.0);
    let metric = numbers.iter().find_map(|&n| sound(n).or(metres(n)));
    metric.or_else(|| match numbers[..] {
        [feet, inches, ..] => sound((feet * 12.0 + inches) * 2.54),
        _ => None,
    })
}

/// Words for a position; the longest one counts where several start.
const POSITIONS: [(&str, Position); 38] = {
    use Position::*;
    [
        ("goalkeeper", Goalkeeper),
        ("centre-back", CentreBack),
        ("center-back", CentreBack),
        ("centre back", CentreBack),
        ("center back", CentreBack),
        ("central defender", CentreBack),
        ("sweeper", CentreBack),
        ("defender", CentreBack),
        ("left-back", FullBack),
        ("right-back", FullBack),
        ("left back", FullBack),
        ("right back", FullBack),
        ("full-back", FullBack),
        ("full back", FullBack),
        ("fullback", FullBack),
        ("left wing-back", FullBack),
        ("right wing-back", FullBack),
        ("left wing back", FullBack),
        ("right wing back", FullBack),
        ("wing-back", FullBack),
        ("wing back", FullBack),
        ("wingback", FullBack),
        ("defensive midfielder", DefensiveMid),
        ("holding midfielder", DefensiveMid),
        ("central midfielder", CentralMid),
        ("midfielder", CentralMid),
        ("attacking midfielder", AttackingMid),
        ("left midfielder", WideMid),
        ("right midfielder", WideMid),
        ("wide midfielder", WideMid),
        ("left wing", Winger),
        ("right wing", Winger),
        ("winger", Winger),
        ("striker", Striker),
        ("second striker", Striker),
        ("centre-forward", Striker),
        ("center-forward", Striker),
        ("forward", Striker),
    ]
};

/// What a page says for want of better, and the positions it may mean.
const FAMILIES: [(&[&str], &[Position]); 3] = {
    use Position::*;
    [
        (
            &["defender", "abwehr", "verteidiger"],
            &[CentreBack, FullBack],
        ),
        (
            &["midfielder", "mittelfeld"],
            &[DefensiveMid, CentralMid, AttackingMid, WideMid, Winger],
        ),
        (
            &["forward", "sturm", "stürmer", "angriff"],
            &[Striker, Winger],
        ),
    ]
};

fn family(word: &str) -> Option<&'static [Position]> {
    FAMILIES.iter().find(|f| f.0.contains(&word)).map(|f| f.1)
}

/// The positions a box gives. One that only tells a family is the one of it that the page, `text`, names the most, or else
/// the usual one: whether the first is better than that.
fn exact_positions(
    place: &str,
    text: &str,
    words: &[(&'static str, Position)],
) -> (Vec<Position>, bool) {
    let (mut found, mut exact) = (Vec::new(), false);
    for (word, usual) in named(place, words) {
        let position = family(word).and_then(|may| {
            let mut said = named(text, words);
            said.retain(|w| family(w.0).is_none());
            let times = |p: &Position| said.iter().filter(|w| w.1 == *p).count();
            let most = may.iter().map(times).max().filter(|most| *most > 0)?;
            let mut first = may.iter().filter(|p| times(p) == most);
            first.next().filter(|_| first.next().is_none()).copied()
        });
        if found.is_empty() {
            exact = family(word).is_none() || position.is_some();
        }
        let position = position.unwrap_or(usual);
        if !found.contains(&position) {
            found.push(position);
        }
    }
    (found, exact)
}

/// Those of a squad who play on the sides of the defence, among the centre-backs nothing else tells more of: each is a
/// position, whether it is a guess, and a height. A squad has as many on the sides as in the middle; the shortest go.
pub fn full_backs(squad: &[(Position, bool, Option<u8>)]) -> Vec<usize> {
    let count = |position| squad.iter().filter(|p| p.0 == position).count();
    let missing = count(Position::CentreBack).saturating_sub(count(Position::FullBack)) / 2;
    let unsure = (0..squad.len()).filter(|&i| squad[i].0 == Position::CentreBack && squad[i].1);
    let mut unsure: Vec<usize> = unsure.collect();
    unsure.sort_by_key(|&i| squad[i].2.unwrap_or(185));
    unsure.truncate(missing);
    unsure
}

/// The positions his page in French gives, one of those he may have first, and whether he is a defender of the left.
/// `None` when it is as vague.
pub fn french_positions(text: &str, may: &[Position]) -> Option<(Vec<Position>, bool)> {
    let text = clean(text);
    let boxes = wiki::templates(&text, |n| n.starts_with("infobox"));
    let place = plain(boxes.first()?.1.get("position")).to_lowercase();
    let mut found: Vec<Position> = Vec::new();
    for (_, position) in named(&place, &FRENCH_POSITIONS) {
        if !found.contains(&position) {
            found.push(position);
        }
    }
    let own = found.iter().position(|p| may.contains(p))?;
    found[..=own].rotate_right(1);
    let left = ["arrière gauche", "latéral gauche", "piston gauche"];
    Some((found, left.iter().any(|w| place.contains(w))))
}

/// Parts of words: "abwehr" and "abwehrspieler" tell the same.
const GERMAN_POSITIONS: [(&str, Position); 37] = {
    use Position::*;
    [
        ("torwart", Goalkeeper),
        ("torhüter", Goalkeeper),
        ("tor", Goalkeeper),
        ("abwehr", CentreBack),
        ("verteidiger", CentreBack),
        ("innenverteidig", CentreBack),
        ("außenverteidig", FullBack),
        ("rechtsverteidig", FullBack),
        ("linksverteidig", FullBack),
        ("rechter verteidiger", FullBack),
        ("linker verteidiger", FullBack),
        ("rechten verteidiger", FullBack),
        ("linken verteidiger", FullBack),
        ("schienenspieler", FullBack),
        ("mittelfeld", CentralMid),
        ("zentrales mittelfeld", CentralMid),
        ("zentralen mittelfeld", CentralMid),
        ("zentraler mittelfeld", CentralMid),
        ("defensives mittelfeld", DefensiveMid),
        ("defensiven mittelfeld", DefensiveMid),
        ("defensiver mittelfeld", DefensiveMid),
        ("offensives mittelfeld", AttackingMid),
        ("offensiven mittelfeld", AttackingMid),
        ("offensiver mittelfeld", AttackingMid),
        ("spielmacher", AttackingMid),
        ("rechtes mittelfeld", WideMid),
        ("linkes mittelfeld", WideMid),
        ("flügel", Winger),
        ("rechtsaußen", Winger),
        ("linksaußen", Winger),
        ("außenstürmer", Winger),
        ("außenbahn", Winger),
        ("sturm", Striker),
        ("stürmer", Striker),
        ("angriff", Striker),
        ("mittelstürmer", Striker),
        ("sturmspitze", Striker),
    ]
};

/// The exact ones only: "défenseur" says no more than a page in English.
const FRENCH_POSITIONS: [(&str, Position); 24] = {
    use Position::*;
    [
        ("gardien", Goalkeeper),
        ("défenseur central", CentreBack),
        ("libéro", CentreBack),
        ("stoppeur", CentreBack),
        ("arrière", FullBack),
        ("latéral", FullBack),
        ("piston", FullBack),
        ("défenseur droit", FullBack),
        ("défenseur gauche", FullBack),
        ("milieu défensif", DefensiveMid),
        ("récupérateur", DefensiveMid),
        ("sentinelle", DefensiveMid),
        ("milieu central", CentralMid),
        ("milieu axial", CentralMid),
        ("relayeur", CentralMid),
        ("milieu offensif", AttackingMid),
        ("meneur de jeu", AttackingMid),
        ("milieu droit", WideMid),
        ("milieu gauche", WideMid),
        ("milieu latéral", WideMid),
        ("ailier", Winger),
        ("avant-centre", Striker),
        ("buteur", Striker),
        ("deuxième attaquant", Striker),
    ]
};

/// Whether a defender plays on the left, by his box or else by the rest of his page.
fn on_the_left(place: &str, text: &str) -> bool {
    let times = |text: &str, side: &str| {
        let ways = ["-back", " back", " wing-back", " wing back"];
        let ways = ways.map(|way| text.matches(&format!("{side}{way}")).count());
        ways.into_iter().sum::<usize>()
    };
    if place.trim() == "defender" {
        times(text, "left") > times(text, "right")
    } else {
        times(place, "left") > 0
    }
}

/// Every position a text names, in its order, with the word it has for it.
fn named(text: &str, words: &[(&'static str, Position)]) -> Vec<(&'static str, Position)> {
    let mut all: Vec<(usize, &str, Position)> = (words.iter())
        .flat_map(|&(word, position)| text.match_indices(word).map(move |m| (m.0, word, position)))
        .collect();
    all.sort_unstable_by_key(|&(at, word, _)| (at, usize::MAX - word.len()));
    let mut end = 0;
    all.retain(|&(at, word, _)| {
        let new = at >= end;
        if new {
            end = at + word.len();
        }
        new
    });
    all.into_iter()
        .map(|(_, word, position)| (word, position))
        .collect()
}

/// The one of a line of the squad, for want of better.
pub fn position_of(line: &str) -> Position {
    match line {
        "GK" => Position::Goalkeeper,
        "DF" => Position::CentreBack,
        "FW" => Position::Striker,
        _ => Position::CentralMid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u8, d: u8) -> Date {
        Date::from_ymd(y, m, d).unwrap()
    }

    #[test]
    fn the_first_full_section_is_the_squad() {
        let line = |n: usize| format!("{{{{fs player|no={n}|nat=ORV|pos=MF|name=Joueur {n}}}}}\n");
        let few: String = (0..3).map(line).collect();
        let many: String = (0..11).map(line).collect();
        let text = format!(
            "== Prêts ==\n{few}== Équipe ==\n{{{{Football squad player|no=1|nat=tir|pos=GK|name=[[Ilo Tarec (gardien)|Ilo Tarec]]|other=[[Captain|captain]]}}}}\n{many}\n\
             {{{{fs player|no=40|nat=ORV|pos=MF|name=[[Parti]]|other=at [[Port FC|Port]] until 30 June 2027}}}}\n\
             {{{{fs player|no=41|nat=ORV|pos=MF|name=[[Loué]]|other=on loan to [[Port FC|Port]]}}}}\n== Réserve ==\n{many}"
        );
        let squad = squad(&text);
        assert_eq!(squad.len(), 12);
        let first = Member {
            page: Some("Ilo Tarec (gardien)".into()),
            name: "Ilo Tarec".into(),
            nation: "TIR".into(),
            line: "GK".into(),
            captain: Captain::First,
            loan: false,
        };
        assert_eq!(squad[0], first);
        assert_eq!((&squad[1].page, squad[1].captain), (&None, Captain::No));
    }

    #[test]
    fn a_squad_in_french_has_births_and_contracts() {
        let text = "{{Feff début|titre=Effectif}}\n{{Feff joueur |num=1|prénom=Ilo|nom=van den Tarec|nolink=oui|pos=Gardien|jour=5|mois=06|an=1997|nat=Orvanie|contrat=2023-2027}}\n\
            {{Feff joueur|prénom=|nom=[[Vell]]<ref>a</ref>|jour=|mois=|an=|contrat=2026-{{nobr|2028}}}}\n{{Feff joueur|prénom=Ové|nom=Vell Aran|jour=1|mois=1|an=2000}}";
        let lines = french_squad(text);
        assert_eq!(lines.len(), 3);
        assert_eq!(
            (lines[0].birth, lines[0].until),
            (Some(date(1997, 6, 5)), Some(2027))
        );
        assert_eq!((lines[1].birth, lines[2].until), (None, None));
        let find = |name: &str| same_name(name, &lines).map(|l| l.last_name.as_str());
        assert_eq!(find("Ilo Van den Tarec"), Some("van den Tarec"));
        assert_eq!(find("Vell"), Some("Vell"), "le nom exact d'abord");
        assert_eq!(find("Ove Vell"), None, "deux lignes lui ressemblent");
        assert_eq!(find("Tarec"), Some("van den Tarec"));
        assert_eq!(
            french_foot("{{Infobox Footballeur\n| pied = [[Gaucherie|Gauche]]<ref>b</ref>}}"),
            Some(Foot::Left)
        );
        assert_eq!(french_foot("{{Infobox Footballeur}}"), None);
    }

    #[test]
    fn a_squad_in_spanish_has_births_and_contracts() {
        let mut text = "== Historia ==\n{{Jugador de fútbol|num=9|nombre=Ancien|edad={{edad|1|1|1970}}}}\n== Plantilla ==\n\
            {{Jugador de fútbol con esquema|num='''1'''|nac=ESP|pos=POR|nombre=[[Ilo Tarec Vell|\"Ilo\" '''Tarec''']]|nota={{Cesión}}|edad={{edad|4|12|2002}}|contrato=2027}}\n\
            {{Jugador de fútbol|no=13|nat=España|name=[[Ové]] {{Canterano}}|pos=DEF|edad={{edad|31|02|2006}}|contrato= }}\n\
            {{Jugador de fútbol cedido|nombre=[[Parti]]|edad={{edad|4|4|2002}}|contrato=2027}}\n"
            .to_owned();
        for i in 0..9 {
            text += &format!(
                "{{{{Fs player|name=Joueur Num{i}|edad={{{{edad|1|2|2000}}}}|contrato=2028}}}}\n"
            );
        }
        let lines = spanish_squad(&text);
        assert_eq!(
            lines.len(),
            11,
            "ni l'ancien joueur, ni celui qui est prêté"
        );
        let first = &lines[0];
        assert_eq!(
            (first.first_name.as_str(), first.last_name.as_str()),
            ("Ilo", "Tarec")
        );
        assert_eq!(
            (first.birth, first.until),
            (Some(date(2002, 12, 4)), Some(2027))
        );
        assert_eq!(lines[1].last_name, "Ové");
        assert_eq!((lines[1].birth, lines[1].until), (None, None));
        assert!(spanish_squad("== Plantilla ==").is_empty());
    }

    #[test]
    fn a_squad_in_german_is_a_table_of_its_page() {
        let line = |name: &str, born: &str| {
            format!(
                "|-\n| '''{{{{0}}}}1''' || {{{{ORV|#}}}} ||style=\"a\"| {name} || {born} || 2021 || 2027\n"
            )
        };
        let text = ["== Ehemalige Spieler ==\n{|\n|-\n! Spieler !! Geboren\n|-\n| Vieux Vell || 1. Mai 1950\n|}\n\
            === Kader 2026/27 ===\n{|\n|-\n! Nr. !! Nat. !! Spieler !! Geb.-Dat. !! im Verein seit !! Vertrag bis\n"
            .to_owned(),
 line("[[Ilo Tamar (Spieler)|Ilo Tamar]] {{Kapitän}}", "{{DatumZelle|2004-01-07}}"),
            line("{{PersonZelle|Ossian|Vell Mar|k=Spieler, 2001}}", "28. März 2001 ({{Alter|2001|3|28}})"),
            line("{{PersonZelle|Un|Inconnu|nl=1}}", "09.02.2006"),
            line("{{PersonZelle|Ana|Bel|Bel Ana}}", "{{DatumZelle|9. September 1988|type=isoDate}}"),
            "|}\n=== Zweiter Kader ===\n{|\n|-\n! Tor\n|-\n|\n{|\n|-\n| 1 || [[Tir Nam]] || [[FC Loin]]\n|}\n|}\n".to_owned()].concat();
        let squad = german_squad(&text);
        let told = |l: &SquadLine| {
            let birth = l.birth.map(|b| b.ymd());
            let page = l.page.clone().unwrap_or_default();
            (
                format!("{}/{}", l.first_name, l.last_name),
                page,
                birth,
                l.until,
            )
        };
        let told: Vec<_> = squad.iter().map(told).collect();
        let one =
            |name: &str, page: &str, birth, until| (name.to_owned(), page.to_owned(), birth, until);
        assert_eq!(
            told,
            [
                one(
                    "Ilo/Tamar",
                    "Ilo Tamar (Spieler)",
                    Some((2004, 1, 7)),
                    Some(2027)
                ),
                one(
                    "Ossian/Vell Mar",
                    "Ossian Vell Mar (Spieler, 2001)",
                    Some((2001, 3, 28)),
                    Some(2027)
                ),
                one("Un/Inconnu", "", Some((2006, 2, 9)), Some(2027)),
                one("Ana/Bel", "Bel Ana", Some((1988, 9, 9)), Some(2027)),
                // no table to read: the pages it leads to
                one("Tir/Nam", "Tir Nam", None, None),
                one("FC/Loin", "FC Loin", None, None),
            ]
        );
    }

    #[test]
    fn a_page_in_german_tells_a_career() {
        let text = "{{Infobox Fußballspieler\n| geburtstag = [[30. April]] [[2005]]\n| größe = 1,81 m\n\
            | position = [[Außenverteidiger]] (links),<br />[[Mittelfeldspieler]]\n\
            | vereine_tabelle = {{Team-Station|{{0|0000}}–2022|[[Alt]]|3 (0)}}\n\
            {{Team-Station|2023–2025|[[Marine#Zweite|Marine II]]|40 {{0}}(2)}}\n\
            {{Team-Station|2024|[[Dockers]]|4 (1)|leihe=1}}\n{{Team-Station|2026–|[[Phare]]|1 (0)}}\n\
            | lgupdate = 2026-10-07\n}}";
        let him = german_career(text, date(2026, 12, 1));
        assert_eq!(him.birth, Some(date(2005, 4, 30)));
        assert_eq!((him.height, him.left, him.exact), (Some(181), true, true));
        assert_eq!(him.positions, [Position::FullBack, Position::CentralMid]);
        assert_eq!(him.updated, Some(date(2026, 10, 7)));
        let seasons: Vec<_> = (him.seasons.iter())
            .map(|s| {
                (
                    s.year,
                    s.club.page.as_str(),
                    s.club.reserve,
                    s.matches,
                    s.goals,
                )
            })
            .collect();
        assert_eq!(
            seasons,
            [
                (2023, "Marine", true, 20.0, 1.0),
                (2024, "Marine", true, 20.0, 1.0),
                (2024, "Dockers", false, 4.0, 1.0),
                (2026, "Phare", false, 1.0, 0.0),
            ]
        );
        let vague = german_career(
            "{{Infobox Fußballspieler|position=[[Abwehrspieler|Abwehr]]}} Der Innenverteidiger spielt als Innenverteidiger.",
            date(2026, 12, 1),
        );
        assert_eq!(
            (vague.positions, vague.exact),
            (vec![Position::CentreBack], true)
        );
        assert_eq!(
            german_career("Ein Dorf.", date(2026, 12, 1)),
            Career::default()
        );
    }

    #[test]
    fn a_page_gives_a_body_a_position_and_caps() {
        let text = "{{Infobox football biography\n| birth_date = {{birth date and age|df=y|2001|March|4}}\n| height = {{height|m=1.84}}<ref>a</ref>\n\
            | position = [[Defender (association football)#Full-back|Left-back]], [[Midfielder|Left midfielder]]\n\
            | years1 = 2019–2021 | clubs1 = [[AS Une|Une B]] | caps1 = 20 | goals1 = 2\n| years2 = 2021–\n| clubs2 = [[AS Une|Une]]\n| caps2 = 90\n| goals2 = (3)\n\
            | years3 = 2022 | clubs3 = → [[FC Deux|Deux]] (loan) | caps3 = 5 | goals3 = 0\n\
            | nationalyears1 = 2019 | nationalteam1 = [[Orvanie U-20]] | nationalcaps1 = 9\n| nationalyears2 = 2023– | nationalteam2 = [[Orvanie]] | nationalcaps2 = 12\n\
            | club_update = 21:15, 10 May 2024 (UTC)\n}}";
        let found = career(text, date(2026, 12, 31));
        assert_eq!(found.birth, Some(date(2001, 3, 4)));
        assert_eq!((found.height, found.left), (Some(184), true));
        assert_eq!(found.positions, [Position::FullBack, Position::WideMid]);
        assert_eq!((found.caps, found.last_cap), (12, 2023));
        assert_eq!(found.updated, Some(date(2024, 5, 10)));
        let seasons: Vec<_> = (found.seasons.iter())
            .map(|s| (s.year, s.club.page.as_str(), s.club.reserve, s.matches))
            .collect();
        let expected = [
            (2019, "AS Une", true, 10.0),
            (2020, "AS Une", true, 10.0),
            (2021, "AS Une", false, 30.0),
            (2022, "AS Une", false, 30.0),
            (2023, "AS Une", false, 30.0),
            (2022, "FC Deux", false, 5.0),
        ];
        assert_eq!(seasons, expected);
    }

    #[test]
    fn a_vague_position_is_read_in_the_text() {
        let of = |place: &str, text: &str| {
            let page = format!("{{{{Infobox football biography|position=[[{place}]]}}}}\n{text}");
            let found = career(&page, date(2026, 12, 31));
            (found.positions, found.left)
        };
        use Position::*;
        let text = "He plays as a [[defender]], most often a left-back or a left wing-back.\n==Career==\nA centre-back got hurt.";
        assert_eq!(of("Defender", text), (vec![FullBack], true));
        let text = "A right-back, he took the place of the left-back. ==Style== A fast full-back.";
        assert_eq!(of("defender", text), (vec![FullBack], false));
        assert_eq!(of("Midfielder", "A winger."), (vec![Winger], false));
        // nothing more, as much of both, a striker in defence, a page that is not vague
        assert_eq!(of("Defender", "A defender."), (vec![CentreBack], false));
        let text = "Centre-back or full-back.";
        assert_eq!(of("Defender", text), (vec![CentreBack], false));
        assert_eq!(
            of("Defender", "Hurt by a striker."),
            (vec![CentreBack], false)
        );
        let text = "Once a left-back.";
        assert_eq!(of("Centre-back", text), (vec![CentreBack], false));
    }

    #[test]
    fn a_squad_has_as_many_defenders_on_the_sides_as_in_the_middle() {
        use Position::*;
        let sure = |position| (position, false, None);
        let guess = |height| (CentreBack, true, height);
        let squad = [
            guess(Some(191)),
            sure(Goalkeeper),
            guess(None),
            guess(Some(178)),
            sure(CentreBack),
            guess(Some(190)),
        ];
        assert_eq!(full_backs(&squad), [3, 2]);
        // one of them is known, those left are sure, enough of them already
        assert_eq!(
            full_backs(&[sure(FullBack), guess(None), guess(None), guess(None)]),
            [1]
        );
        assert_eq!(
            full_backs(&[
                sure(CentreBack),
                sure(CentreBack),
                sure(CentreBack),
                sure(CentreBack)
            ]),
            [0; 0]
        );
        assert_eq!(
            full_backs(&[sure(FullBack), sure(FullBack), guess(None)]),
            [0; 0]
        );
        let of = |text: &str| !career(text, date(2026, 12, 31)).exact;
        assert!(of("{{Infobox football biography|position=[[Defender]]}}"));
        assert!(!of(
            "{{Infobox football biography|position=[[Defender]]}} A centre-back."
        ));
        assert!(of(""));
    }

    #[test]
    fn a_page_in_french_may_be_more_exact() {
        use Position::*;
        let of = |position: &str, box_: &str| {
            let page = format!("{{{{Infobox football biography|position=[[{box_}]]}}}}");
            let vague = career(&page, date(2026, 12, 31)).vague?;
            let page = format!("{{{{Infobox Footballeur\n | position = {position}\n}}}}");
            french_positions(&page, vague)
        };
        let text = "[[Défenseur (football)|Arrière gauche]] ou [[Milieu de terrain|milieu gauche]]";
        assert_eq!(of(text, "Defender"), Some((vec![FullBack, WideMid], true)));
        let text = "[[Milieu de terrain]], [[Défenseur central]], [[Latéral droit]]";
        let own = vec![CentreBack, FullBack];
        assert_eq!(of(text, "Defender"), Some((own, false)));
        // as vague, of another family, a page that needs nothing
        assert_eq!(
            of("[[Milieu de terrain]], arrière droit", "Midfielder"),
            None
        );
        assert_eq!(of("[[Défenseur (football)|Défenseur]]", "Defender"), None);
        assert_eq!(of("[[Ailier]]", "Striker"), None);
        let text = "Ailier droit, [[Attaquant (football)|avant-centre]]";
        assert_eq!(of(text, "Forward"), Some((vec![Winger, Striker], false)));
    }

    #[test]
    fn a_table_of_seasons_says_more_than_the_summary() {
        let text = "{{Infobox football biography|years1=2019–2022|clubs1=[[AS Une]]|caps1=50|goals1=5|years2=2022–|clubs2=[[FC Deux]]|caps2=9|goals2=1}}\n\
            ==Career statistics==\n{| class=\"wikitable\"\n|-\n!rowspan=\"2\"|Club\n!rowspan=\"2\"|Season\n!colspan=\"3\"|League\n!colspan=\"2\"|Cup\n|-\n!Division!!Apps!!Goals!!Apps!!Goals\n|-\n\
            |rowspan=\"3\"|[[AS Une|Une B]]\n|2019–20\n|[[2019–20 Division Deux|D2]]\n|12||4||—||—\n|-\n|2020–21\n|D2\n|{{0}}30||5||1||0\n|-\n!colspan=\"2\"|Total\n!42!!9!!1!!0\n|-\n\
            |[[AS Une|Une]]||2021||[[Ligue Une]]||8{{efn|x}}||0||0||0\n|}";
        let found = career(text, date(2023, 1, 1)).seasons;
        let found: Vec<_> = (found.iter())
            .map(|s| {
                (
                    s.year,
                    s.club.reserve,
                    s.league.as_deref(),
                    s.matches,
                    s.goals,
                )
            })
            .collect();
        let expected = [
            (2019, true, Some("Division Deux"), 12.0, 4.0),
            (2020, true, Some("Division Deux"), 30.0, 5.0),
            (2021, false, Some("Ligue Une"), 8.0, 0.0),
            // after the last season of the table
            (2022, false, None, 9.0, 1.0),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn words_become_values() {
        let forms = [
            "{{birth date and age|1989|4|7|df=y}}",
            "{{Birth-date and age|7 April 1989}}",
            "April 7, 1989",
        ];
        for text in forms {
            assert_eq!(birth(text), Some(date(1989, 4, 7)), "{text}");
        }
        for (text, cm) in [("1.84 m", 184), ("184 cm (6 ft 0 in)", 184)] {
            assert_eq!(height(text), Some(cm), "{text}");
        }
        assert_eq!(height("{{convert|6|ft|2|in}}"), Some(188));
        assert_eq!(height("?"), None);
        let text = "attacking midfielder, left winger, right wing-back / second striker";
        let (both, _) = exact_positions(text, "", &POSITIONS);
        use Position::*;
        assert_eq!(both, [AttackingMid, Winger, FullBack, Striker]);
        assert_eq!(without_year("2019–20 Ligue Une"), "Ligue Une");
        assert_eq!(without_year("2. Division"), "2. Division");
        assert_eq!(number("—"), None);
    }
}

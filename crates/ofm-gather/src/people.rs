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

/// The players of the first section that lists a squad.
pub fn squad(text: &str) -> Vec<Member> {
    let text = clean(text);
    let is_player = |n: &str| (n.starts_with("fs") || n.contains("squad")) && n.ends_with("player");
    let lines = wiki::templates(&text, is_player);
    let mut starts: Vec<usize> = wiki::headings(&text).into_iter().map(|h| h.0).collect();
    starts.push(text.len());
    let within = |from: usize, to: usize| {
        let from = lines.partition_point(|l| l.0 < from);
        &lines[from..lines.partition_point(|l| l.0 < to)]
    };
    let sections = starts.windows(2).map(|w| within(w[0], w[1]));
    let first = sections.into_iter().find(|s| s.len() >= SQUAD);
    let lines = first.unwrap_or_default().iter();
    lines.map(|(_, line)| member(line)).collect()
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

/// A line of the squad on the page of a club in French.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrenchLine {
    pub first_name: String,
    pub last_name: String,
    pub birth: Option<Date>,
    /// The year his contract ends in.
    pub until: Option<u16>,
}

pub fn french_squad(text: &str) -> Vec<FrenchLine> {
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
        let years = plain(line.get("contrat"));
        let last = years
            .rsplit(|c: char| !c.is_ascii_digit())
            .find(|y| y.len() == 4);
        FrenchLine {
            first_name: plain(line.get("prénom")),
            last_name: plain(line.get("nom")),
            birth,
            until: last.and_then(|y| y.parse().ok()),
        }
    };
    lines.iter().map(one).collect()
}

/// The line of someone: the one with his names, or the only one that has all those of the shorter name.
pub fn same_name<'a>(name: &str, lines: &'a [FrenchLine]) -> Option<&'a FrenchLine> {
    let words =
        |name: &str| -> Vec<String> { simple(name).split('-').map(str::to_owned).collect() };
    let own = words(name);
    let whole = |l: &FrenchLine| words(&format!("{} {}", l.first_name, l.last_name));
    let within = |a: &[String], b: &[String]| a.iter().all(|w| b.contains(w));
    lines.iter().find(|l| whole(l) == own).or_else(|| {
        let close = |l: &&FrenchLine| {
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
    let (year, m, _) = updated.unwrap_or(today).ymd();
    let now = year - i32::from(m < 7);

    let mut seasons = by_season(&text);
    let last = seasons.iter().map(|s| s.year).max();
    let spells = (1..=40).flat_map(|n| spell(own, n, now));
    seasons.extend(spells.filter(|s| last.is_none_or(|last| s.year > last)));

    let mut found = Career {
        birth: birth(&first(&["birth_date", "dateofbirth"])),
        height: height(&first(&["height"])),
        positions: positions(&place),
        left: place.contains("left-back") || place.contains("left back"),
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

/// The seasons one spell of the summary covers, its matches shared between them.
fn spell(own: &Template, n: usize, now: i32) -> Vec<Season> {
    let club = own.get(&format!("clubs{n}"));
    let years = plain(own.get(&format!("years{n}")));
    let (Some(club), Some((first, last))) = (team(club), span(&years, now)) else {
        return Vec::new();
    };
    let count = |key: &str| number(own.get(&format!("{key}{n}")));
    let Some(matches) = count("caps") else {
        return Vec::new();
    };
    let goals = count("goals").unwrap_or(0.0);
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
    let last = words.split_whitespace().last().unwrap_or_default();
    let marks = [
        "B", "II", "2", "C", "III", "U19", "U21", "U23", "U20", "U18",
    ];
    let named = ["Castilla", "Reserves", "Jong ", "Academy", " Youth"];
    let reserve = marks.contains(&last) || named.iter().any(|n| words.contains(n));
    Some(Club { page, reserve })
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

/// "2019–20 Ligue 1" is a season of "Ligue 1".
pub fn without_year(page: &str) -> &str {
    let digits = |c: char| c.is_ascii_digit() || "–-/ ".contains(c);
    let rest = page.trim_start_matches(digits);
    // "2. Bundesliga" and the like keep their number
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

/// Those a text names, in its order, once each.
fn positions(text: &str) -> Vec<Position> {
    let mut found = Vec::new();
    let mut rest = text;
    loop {
        let places = POSITIONS.iter().filter_map(|(word, position)| {
            let at = rest.find(word)?;
            Some((at, usize::MAX - word.len(), *position))
        });
        let Some((at, length, position)) = places.min_by_key(|p| (p.0, p.1)) else {
            return found;
        };
        if !found.contains(&position) {
            found.push(position);
        }
        rest = &rest[at + (usize::MAX - length)..];
    }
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
            "== Prêts ==\n{few}== Équipe ==\n{{{{Football squad player|no=1|nat=tir|pos=GK|name=[[Ilo Tarec (gardien)|Ilo Tarec]]|other=[[Captain|captain]]}}}}\n{many}\n== Réserve ==\n{many}"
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
        let both = positions("attacking midfielder, left winger, right wing-back / second striker");
        use Position::*;
        assert_eq!(both, [AttackingMid, Winger, FullBack, Striker]);
        assert_eq!(without_year("2019–20 Ligue Une"), "Ligue Une");
        assert_eq!(without_year("2. Division"), "2. Division");
        assert_eq!(number("—"), None);
    }
}

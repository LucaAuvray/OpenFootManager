//! What a content says: its manifest, its nations, clubs and players, its house rules and its scripts.

use ofm_core::Date;
use ofm_world::content::{
    ClubContent, CoachContent, CountryContent, PlayerContent, StadiumContent,
};
use ofm_world::{Attr, Foot, Position, TeamKind};
use serde::{Deserialize, Serialize};

use crate::files::{Files, is_plain};
use crate::table::{self, NAME, Row, code, color, date, is_name, name_of, named};
use crate::{Problem, plugins};

/// Of the texts of a content. A content of another format is refused.
pub const FORMAT: u16 = 1;

/// `pack.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u16,
    /// Small letters, digits and dashes: its own among all contents.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub license: String,
    /// The version of the script functions it is written for; needed with scripts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api: Option<u16>,
}

/// `nations/<name>.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationFile {
    pub code: String,
    pub name: String,
    /// Names of a profile and of a calendar of the rules.
    pub profile: String,
    pub calendar: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cup: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supercup: Option<String>,
    /// The name of its second cup; its profile has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub league_cup: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub first_names: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub last_names: Vec<String>,
    /// The day of the squads given: no transfer before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfers_from: Option<String>,
    /// One of the best continental seasons before the game: one more place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub performance_place: bool,
    /// That of its finals and of its team: no club plays there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stadium: Option<StadiumContent>,
    /// Those of its supercup and of the last rounds of its second cup, when they are played elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supercup_stadium: Option<StadiumContent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub league_cup_stadium: Option<StadiumContent>,
    pub divisions: Vec<DivisionFile>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DivisionFile {
    pub name: String,
    pub clubs: u32,
}

/// A row of `clubs.csv`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClubLine {
    pub line: usize,
    pub nation: String,
    /// 1 for the top one.
    pub division: u8,
    pub club: ClubContent,
}

/// A row of `players.csv`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerLine {
    pub line: usize,
    pub nation: String,
    pub club: String,
    pub player: PlayerContent,
}

/// A row of `fixtures.csv`: a match of the first season of a division.
#[derive(Clone, Debug, PartialEq)]
pub struct FixtureLine {
    pub line: usize,
    pub nation: String,
    /// 1 for the top one, as the round.
    pub division: u8,
    pub round: u8,
    pub date: Date,
    pub home: String,
    pub away: String,
}

/// A row of `countries.csv`.
#[derive(Clone, Debug, PartialEq)]
pub struct CountryLine {
    pub line: usize,
    /// Its rules are named in the two next fields, and given a place when the contents are put together.
    pub country: CountryContent,
    pub profile: Option<String>,
    pub calendar: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pack {
    pub manifest: Manifest,
    /// House rules, by path in the rules of the game.
    pub rules: Vec<(String, String)>,
    /// By file.
    pub nations: Vec<(String, NationFile)>,
    pub clubs: Vec<ClubLine>,
    pub players: Vec<PlayerLine>,
    pub fixtures: Vec<FixtureLine>,
    pub countries: Vec<CountryLine>,
    /// By file.
    pub scripts: Vec<(String, String)>,
}

pub(crate) const MANIFEST: &str = "pack.toml";
pub(crate) const CLUBS: &str = "clubs.csv";
pub(crate) const PLAYERS: &str = "players.csv";
pub(crate) const FIXTURES: &str = "fixtures.csv";
pub(crate) const COUNTRIES: &str = "countries.csv";
const CAPACITIES: std::ops::RangeInclusive<u32> = 100..=250_000;
const FIXTURE_COLUMNS: [&str; 6] = ["nation", "division", "round", "date", "home", "away"];
const COUNTRY_COLUMNS: [&str; 5] = ["code", "name", "strength", "profile", "calendar"];
pub(crate) const CLUB_COLUMNS: [&str; 22] = [
    "nation",
    "division",
    "name",
    "city",
    "population",
    "stadium",
    "capacity",
    "reputation",
    "color1",
    "color2",
    "coach_first",
    "coach_last",
    "coach_birth",
    "coach_nationality",
    "last_season",
    "last_cup",
    "last_league_cup",
    "last_continental",
    "points_deducted",
    "group",
    "reserve_of",
    "cup_rank",
];
pub(crate) const PLAYER_COLUMNS: [&str; 15] = [
    "nation",
    "club",
    "first_name",
    "last_name",
    "birth",
    "position",
    "nationality",
    "team",
    "level",
    "potential",
    "contract",
    "foot",
    "height",
    "weight",
    "also",
];
const PLAYER_NEEDS: [&str; 5] = ["nation", "club", "last_name", "birth", "position"];
const DAY: &str = "une date AAAA-MM-JJ";
const CODE: &str = "trois lettres majuscules";

impl Pack {
    /// Every mistake is told at once.
    pub fn parse(files: &Files) -> Result<Pack, Vec<Problem>> {
        let mut pack = Pack::default();
        let mut problems = Vec::new();
        for (file, text) in files {
            let folder = file.split_once('/').map(|(folder, _)| folder);
            let at = |e: toml::de::Error| Problem::new(file, e.to_string());
            match (file.as_str(), folder) {
                (file, _) if !is_plain(file) => {
                    problems.push(Problem::new(file, "nom de fichier refusé"));
                }
                (MANIFEST, _) => match read_manifest(text) {
                    Ok(manifest) => pack.manifest = manifest,
                    Err(say) => problems.push(Problem::new(MANIFEST, say)),
                },
                (CLUBS, _) => pack.clubs = read_clubs(text, &mut problems),
                (PLAYERS, _) => pack.players = read_players(text, &mut problems),
                (FIXTURES, _) => pack.fixtures = read_fixtures(text, &mut problems),
                (COUNTRIES, _) => pack.countries = read_countries(text, &mut problems),
                (_, Some("rules")) => match text.parse::<toml::Table>() {
                    Ok(_) => {
                        let path = file.trim_start_matches("rules/");
                        pack.rules.push((path.to_owned(), text.clone()));
                    }
                    Err(e) => problems.push(at(e)),
                },
                (_, Some("nations")) if file.ends_with(".toml") => {
                    match toml::from_str::<NationFile>(text) {
                        Ok(nation) => {
                            check_nation_file(file, &nation, &mut problems);
                            pack.nations.push((file.clone(), nation));
                        }
                        Err(e) => problems.push(at(e)),
                    }
                }
                (_, Some("scripts")) if file.ends_with(".rhai") => {
                    pack.scripts.push((file.clone(), text.clone()));
                }
                _ => {
                    let say = "fichier inconnu : un contenu est fait de pack.toml, clubs.csv, \
                               players.csv, fixtures.csv, countries.csv, nations/*.toml, rules/*.toml et scripts/*.rhai";
                    problems.push(Problem::new(file, say));
                }
            }
        }
        if !files.contains_key(MANIFEST) {
            problems.insert(0, Problem::new(MANIFEST, "fichier absent"));
        } else if problems.is_empty() {
            problems = plugins::check(&pack);
        }
        if problems.is_empty() {
            Ok(pack)
        } else {
            let of = |p: Problem| p.of(&pack.manifest.id);
            Err(problems.into_iter().map(of).collect())
        }
    }

    /// The texts that say the same.
    pub fn files(&self) -> Files {
        let toml = |text: Result<String, toml::ser::Error>| text.expect("plain values");
        let mut files = Files::new();
        files.insert(MANIFEST.into(), toml(toml::to_string(&self.manifest)));
        for (file, nation) in &self.nations {
            files.insert(file.clone(), toml(toml::to_string(nation)));
        }
        for (file, text) in &self.rules {
            files.insert(format!("rules/{file}"), text.clone());
        }
        files.extend(self.scripts.iter().cloned());
        if !self.clubs.is_empty() {
            files.insert(CLUBS.into(), write_clubs(&self.clubs));
        }
        if !self.players.is_empty() {
            files.insert(PLAYERS.into(), write_players(&self.players));
        }
        if !self.fixtures.is_empty() {
            let row = |l: &FixtureLine| {
                let [division, round] = [l.division, l.round].map(|n| n.to_string());
                let [nation, home, away] = [&l.nation, &l.home, &l.away].map(String::clone);
                vec![nation, division, round, iso(l.date), home, away]
            };
            let rows = self.fixtures.iter().map(row);
            files.insert(FIXTURES.into(), table::write(&FIXTURE_COLUMNS, rows));
        }
        if !self.countries.is_empty() {
            let row = |l: &CountryLine| {
                let c = &l.country;
                let rule = |name: &Option<String>| name.clone().unwrap_or_default();
                vec![
                    code_text(c.code),
                    c.name.clone(),
                    text(c.strength),
                    rule(&l.profile),
                    rule(&l.calendar),
                ]
            };
            let rows = self.countries.iter().map(row);
            files.insert(COUNTRIES.into(), table::write(&COUNTRY_COLUMNS, rows));
        }
        files
    }
}

fn read_manifest(text: &str) -> Result<Manifest, String> {
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    // a later format may have other keys: its number comes first
    if let Some(format) = table.get("format").and_then(toml::Value::as_integer)
        && format != i64::from(FORMAT)
    {
        return Err(format!(
            "format {format} : cette version du jeu lit le format {FORMAT}"
        ));
    }
    let m: Manifest = toml::from_str(text).map_err(|e| e.to_string())?;
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if m.id.is_empty() || m.id.len() > 40 || !m.id.chars().all(plain) {
        return Err(format!(
            "id « {} » : il faut des minuscules sans accent, des chiffres ou des tirets, 40 au plus",
            m.id
        ));
    }
    for (key, value) in [("name", &m.name), ("version", &m.version)] {
        if !is_name(value) {
            return Err(format!("{key} « {value} » : il faut {NAME}"));
        }
    }
    Ok(m)
}

fn check_nation_file(file: &str, n: &NationFile, problems: &mut Vec<Problem>) {
    let mut ensure = |ok: bool, say: String| {
        if !ok {
            problems.push(Problem::new(file, say));
        }
    };
    ensure(
        code(&n.code).is_some(),
        format!("code « {} » : il faut {CODE}", n.code),
    );
    let divisions = n.divisions.iter().map(|d| &d.name);
    let cups = [&n.cup, &n.supercup, &n.league_cup].into_iter().flatten();
    let grounds = [
        ("stadium", &n.stadium),
        ("supercup_stadium", &n.supercup_stadium),
        ("league_cup_stadium", &n.league_cup_stadium),
    ];
    let grounds = (grounds.into_iter()).filter_map(|(key, s)| Some((key, s.as_ref()?)));
    let named = grounds.clone().flat_map(|(_, s)| [&s.name, &s.city]);
    let names = [&n.name].into_iter().chain(cups).chain(named);
    let people = n.first_names.iter().chain(&n.last_names);
    for name in names.chain(divisions).chain(people) {
        ensure(is_name(name), format!("nom « {name} » : il faut {NAME}"));
    }
    ensure(
        n.strength != Some(0),
        "strength : 1 pour le pays le plus fort".into(),
    );
    for (key, ground) in grounds {
        let (low, high) = CAPACITIES.into_inner();
        ensure(
            CAPACITIES.contains(&ground.capacity),
            format!(
                "{key} : capacity {}, il faut un nombre de {low} à {high}",
                ground.capacity
            ),
        );
    }
    if let Some(day) = &n.transfers_from {
        ensure(
            date(day).is_some(),
            format!("transfers_from « {day} » : il faut {DAY}"),
        );
    }
    ensure(
        (1..=20).contains(&n.divisions.len()),
        format!("{} divisions : il en faut de 1 à 20", n.divisions.len()),
    );
    for d in &n.divisions {
        ensure(
            (2..=100).contains(&d.clubs),
            format!("{} : {} clubs, il en faut de 2 à 100", d.name, d.clubs),
        );
    }
}

fn read_clubs(text: &str, problems: &mut Vec<Problem>) -> Vec<ClubLine> {
    let needed = &CLUB_COLUMNS[..3];
    table::read(CLUBS, text, &CLUB_COLUMNS, needed, problems, |row| {
        let hue = |row: &mut Row, column| row.read(column, "une couleur comme #1a2b3c", color);
        row.needed("division");
        row.needed("name");
        let born = row.read("coach_birth", DAY, date);
        let from = row.read("coach_nationality", CODE, code);
        let first = row.name("coach_first");
        let mut coach = None;
        if row.text("coach_last").is_some() {
            coach = Some(CoachContent {
                first_name: first.unwrap_or_default(),
                last_name: row.name("coach_last").unwrap_or_default(),
                birth: born,
                nationality: from,
            });
        } else if first.is_some() || born.is_some() || from.is_some() {
            row.needed("coach_last");
        }
        ClubLine {
            line: row.line,
            nation: row.needed("nation").to_owned(),
            division: row.number("division", 1..=20).unwrap_or(1),
            club: ClubContent {
                name: row.name("name").unwrap_or_default(),
                city: row.name("city"),
                population: row.number("population", 100..=50_000_000),
                stadium: row.name("stadium"),
                capacity: row.number("capacity", CAPACITIES),
                reputation: row.number("reputation", 1..=10_000),
                colors: [hue(row, "color1"), hue(row, "color2")],
                coach,
                last_season: row.number("last_season", 1..=100),
                last_cup: row.number("last_cup", 1..=2),
                last_league_cup: row.number("last_league_cup", 1..=2),
                last_continental: row.number("last_continental", 1..=9),
                points_deducted: row.number("points_deducted", 1..=99),
                group: row.number("group", 1..=20),
                reserve_of: row.name("reserve_of"),
                cup_rank: row.number("cup_rank", 1..=u8::MAX),
                players: Vec::new(),
            },
        }
    })
}

/// The columns of `players.csv`: who he is, then an attribute each.
pub(crate) fn player_columns() -> Vec<String> {
    let attrs = attributes().into_iter().map(|(name, _)| name);
    (PLAYER_COLUMNS.into_iter())
        .map(str::to_owned)
        .chain(attrs)
        .collect()
}

/// The attributes, by column.
pub fn attributes() -> Vec<(String, Attr)> {
    Attr::ALL.map(|a| (name_of(&a), a)).into()
}

fn read_players(text: &str, problems: &mut Vec<Problem>) -> Vec<PlayerLine> {
    let columns = player_columns();
    let attrs = &columns[PLAYER_COLUMNS.len()..];
    let known: Vec<&str> = columns.iter().map(String::as_str).collect();
    let positions = Position::ALL.map(|p| name_of(&p)).join(", ");
    table::read(PLAYERS, text, &known, &PLAYER_NEEDS, problems, |row| {
        let also = "des postes et leur maîtrise, comme « winger:15 striker:12 »";
        let mut own = [0; Attr::COUNT];
        for (value, name) in own.iter_mut().zip(attrs) {
            *value = row.number(name, 1..=20).unwrap_or(0);
        }
        for column in &PLAYER_NEEDS[2..] {
            row.needed(column);
        }
        PlayerLine {
            line: row.line,
            nation: row.needed("nation").to_owned(),
            club: row.needed("club").to_owned(),
            player: PlayerContent {
                first_name: row.name("first_name").unwrap_or_default(),
                last_name: row.name("last_name").unwrap_or_default(),
                birth: row.read("birth", DAY, date).unwrap_or_default(),
                nationality: row.read("nationality", CODE, code),
                team: row
                    .read("team", "senior ou under19", team)
                    .unwrap_or(TeamKind::Senior),
                position: row
                    .read("position", &positions, named)
                    .unwrap_or(Position::Goalkeeper),
                also: row.read("also", also, familiar).unwrap_or_default(),
                level: row.tenths("level", 10..=200),
                potential: row.number("potential", 1..=20),
                contract: row.number("contract", 1900..=2200),
                foot: row.read("foot", "right, left ou both", foot),
                height_cm: row.number("height", 140..=220),
                weight_kg: row.number("weight", 40..=130),
                attrs: own,
            },
        }
    })
}

fn read_fixtures(text: &str, problems: &mut Vec<Problem>) -> Vec<FixtureLine> {
    let columns = &FIXTURE_COLUMNS;
    table::read(FIXTURES, text, columns, columns, problems, |row| {
        for column in &columns[1..] {
            row.needed(column);
        }
        FixtureLine {
            line: row.line,
            nation: row.needed("nation").to_owned(),
            division: row.number("division", 1..=20).unwrap_or(1),
            round: row.number("round", 1..=u8::MAX).unwrap_or(1),
            date: row.read("date", DAY, date).unwrap_or_default(),
            home: row.name("home").unwrap_or_default(),
            away: row.name("away").unwrap_or_default(),
        }
    })
}

fn read_countries(text: &str, problems: &mut Vec<Problem>) -> Vec<CountryLine> {
    let columns = &COUNTRY_COLUMNS;
    table::read(COUNTRIES, text, columns, &columns[..2], problems, |row| {
        row.needed("code");
        row.needed("name");
        CountryLine {
            line: row.line,
            country: CountryContent {
                code: row.read("code", CODE, code).unwrap_or_default(),
                name: row.name("name").unwrap_or_default(),
                strength: row.number("strength", 1..=u8::MAX),
                profile: None,
                calendar: None,
            },
            profile: row.name("profile"),
            calendar: row.name("calendar"),
        }
    })
}

fn team(name: &str) -> Option<TeamKind> {
    match name {
        "senior" => Some(TeamKind::Senior),
        "under19" => Some(TeamKind::Under19),
        _ => None,
    }
}

const FEET: [(&str, Foot); 3] = [
    ("right", Foot::Right),
    ("left", Foot::Left),
    ("both", Foot::Both),
];

fn foot(name: &str) -> Option<Foot> {
    FEET.iter().find(|f| f.0 == name).map(|f| f.1)
}

/// `winger:15 striker:12`.
fn familiar(text: &str) -> Option<[u8; Position::COUNT]> {
    let mut known = [0; Position::COUNT];
    for word in text.split_whitespace() {
        let (position, mastery) = word.split_once(':')?;
        let position: Position = named(position)?;
        let mastery = mastery.parse().ok().filter(|m| (1..=20).contains(m))?;
        known[position as usize] = mastery;
    }
    Some(known)
}

fn text<T: ToString>(value: Option<T>) -> String {
    value.map_or(String::new(), |v| v.to_string())
}

fn code_text(code: [u8; 3]) -> String {
    String::from_utf8_lossy(&code).into_owned()
}

fn write_clubs(clubs: &[ClubLine]) -> String {
    let hue = |c: Option<[u8; 3]>| c.map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
    let row = |l: &ClubLine| {
        let c = &l.club;
        let coach = c.coach.as_ref();
        vec![
            l.nation.clone(),
            l.division.to_string(),
            c.name.clone(),
            text(c.city.as_ref()),
            text(c.population),
            text(c.stadium.as_ref()),
            text(c.capacity),
            text(c.reputation),
            text(hue(c.colors[0])),
            text(hue(c.colors[1])),
            text(coach.map(|c| &c.first_name)),
            text(coach.map(|c| &c.last_name)),
            text(coach.and_then(|c| c.birth).map(iso)),
            text(coach.and_then(|c| c.nationality).map(code_text)),
            text(c.last_season),
            text(c.last_cup),
            text(c.last_league_cup),
            text(c.last_continental),
            text(c.points_deducted),
            text(c.group),
            text(c.reserve_of.as_ref()),
            text(c.cup_rank),
        ]
    };
    table::write(&CLUB_COLUMNS, clubs.iter().map(row))
}

pub(crate) fn iso(day: Date) -> String {
    let (y, m, d) = day.ymd();
    format!("{y:04}-{m:02}-{d:02}")
}

fn write_players(players: &[PlayerLine]) -> String {
    // only the attributes somebody has
    let given = |a: &usize| players.iter().any(|l| l.player.attrs[*a] > 0);
    let attrs: Vec<usize> = (0..Attr::COUNT).filter(given).collect();
    let names: Vec<String> = attrs.iter().map(|&a| name_of(&Attr::ALL[a])).collect();
    let columns: Vec<&str> = (PLAYER_COLUMNS.into_iter())
        .chain(names.iter().map(String::as_str))
        .collect();
    let row = |l: &PlayerLine| {
        let p = &l.player;
        let also = (Position::ALL.iter().zip(p.also)).filter(|(_, known)| *known > 0);
        let also: Vec<String> = also.map(|(at, k)| format!("{}:{k}", name_of(at))).collect();
        let team = match p.team {
            TeamKind::Senior => "senior",
            TeamKind::Under19 => "under19",
            TeamKind::National => unreachable!("players come with a club"),
        };
        let foot = p.foot.and_then(|f| FEET.iter().find(|n| n.1 == f));
        let mut row = vec![
            l.nation.clone(),
            l.club.clone(),
            p.first_name.clone(),
            p.last_name.clone(),
            iso(p.birth),
            name_of(&p.position),
            text(p.nationality.map(code_text)),
            team.to_owned(),
            text(p.level.map(|l| format!("{}.{}", l / 10, l % 10))),
            text(p.potential),
            text(p.contract),
            text(foot.map(|f| f.0)),
            text(p.height_cm),
            text(p.weight_kg),
            also.join(" "),
        ];
        row.extend(
            attrs
                .iter()
                .map(|&a| text(Some(p.attrs[a]).filter(|v| *v > 0))),
        );
        row
    };
    table::write(&columns, players.iter().map(row))
}

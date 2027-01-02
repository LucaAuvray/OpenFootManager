//! The survey: which pages to read, and what no page says. It stays with the content it makes.

use std::cell::Cell;
use std::collections::BTreeMap;

use ofm_core::Date;
use ofm_rules::Position;
use ofm_world::Foot;
use serde::{Deserialize, Deserializer};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Survey {
    /// Address of the `api.php` of the wiki.
    pub wiki: String,
    /// That of the wiki in French: its squads have dates of birth and contracts, its players a foot.
    pub french_wiki: Option<String>,
    /// That of the wiki in Spanish: its squads have dates of birth and contracts.
    pub spanish_wiki: Option<String>,
    /// That of the wiki in German: the same, and the careers of those without a page in English.
    pub german_wiki: Option<String>,
    /// The first year of the season to play.
    pub season: i32,
    /// First and last days of its leagues.
    #[serde(deserialize_with = "date")]
    start: Date,
    #[serde(deserialize_with = "date")]
    end: Date,
    /// Day of the squads.
    #[serde(deserialize_with = "date")]
    pub today: Date,
    /// National teams, by the codes of their nations, the strongest first.
    #[serde(default)]
    national_teams: Vec<String>,
    /// Other codes a page writes for a nation.
    #[serde(default)]
    pub codes: BTreeMap<String, String>,
    /// The leagues of clubs whose pages name none, by the titles of these pages.
    #[serde(default)]
    pub homes: BTreeMap<String, String>,
    /// Season pages with the scores of their matches.
    #[serde(default)]
    pub results: Vec<ResultsPage>,
    #[serde(default)]
    pub leagues: Vec<League>,
    pub divisions: Vec<Division>,
    #[serde(default)]
    pub corrections: Vec<Correction>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultsPage {
    pub page: String,
    /// One of `leagues`.
    pub league: String,
    pub season: i32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct League {
    /// Titles of its pages, those of its former names with them.
    pub names: Vec<String>,
    /// Average level of the best elevens of its clubs, in tenths.
    pub level: i64,
    /// Those of a team in a season.
    pub matches: f64,
}

/// A division whose squads are read.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Division {
    pub nation: String,
    pub division: u8,
    pub league: String,
    /// Address of the file of its matches, or the name of one beside the survey.
    pub fixtures: Option<String>,
    clubs: Vec<ClubPage>,
}

impl Division {
    pub fn clubs(&self) -> impl Iterator<Item = &ClubPage> {
        self.clubs.iter()
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClubPage {
    /// As in `clubs.csv`.
    pub name: String,
    pub page: String,
    /// The page of its squad in French, when it is not on its own.
    pub french_squad: Option<String>,
    /// Its names in the file of the matches.
    #[serde(default)]
    pub calls: Vec<String>,
}

/// What a page says wrong, or not at all.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Correction {
    /// Title of his page, or his name when he has none.
    pub player: String,
    /// The club he plays for, when someone elsewhere has the same name.
    pub club: Option<String>,
    /// For whoever reads the survey.
    #[allow(dead_code)]
    pub why: String,
    #[serde(default)]
    pub leave_out: bool,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    #[serde(default, deserialize_with = "maybe_date")]
    pub birth: Option<Date>,
    pub nationality: Option<String>,
    pub position: Option<Position>,
    pub foot: Option<Foot>,
    /// In tenths.
    pub level: Option<i64>,
    pub potential: Option<u8>,
    #[serde(skip)]
    pub used: Cell<bool>,
}

fn date<'de, D: Deserializer<'de>>(from: D) -> Result<Date, D::Error> {
    let text = String::deserialize(from)?;
    let mut parts = text.split('-').map(|p| p.parse::<u16>().ok());
    let mut next = || parts.next().flatten();
    let day = (|| {
        let (year, month, day) = (next()?, next()?, next()?);
        Date::from_ymd(year.into(), month.try_into().ok()?, day.try_into().ok()?)
    })();
    let say = || serde::de::Error::custom(format!("« {text} » : il faut une date AAAA-MM-JJ"));
    day.ok_or_else(say)
}

fn maybe_date<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Date>, D::Error> {
    date(from).map(Some)
}

impl Survey {
    pub fn parse(text: &str) -> Result<Survey, String> {
        let survey: Survey = toml::from_str(text).map_err(|e| e.to_string())?;
        let wikis = [
            Some(&survey.wiki),
            survey.french_wiki.as_ref(),
            survey.spanish_wiki.as_ref(),
            survey.german_wiki.as_ref(),
        ];
        for address in wikis.into_iter().flatten() {
            if !address.starts_with("https://") {
                return Err(format!("« {address} » : il faut une adresse https://"));
            }
        }
        for file in survey.divisions.iter().filter_map(|d| d.fixtures.as_ref()) {
            if !file.starts_with("https://") && file.contains([':', '/', '\\']) {
                return Err(format!(
                    "« {file} » : il faut une adresse https:// ou un fichier voisin du relevé"
                ));
            }
        }
        if survey.start >= survey.end {
            return Err("la saison finit avant de commencer".into());
        }
        Ok(survey)
    }

    /// Those of `corrections` for a player of a club.
    pub fn correction(&self, player: &str, club: &str) -> Option<&Correction> {
        let here = |c: &&Correction| c.club.as_ref().is_none_or(|own| own == club);
        let mut found = self.corrections.iter().filter(|c| c.player == player);
        found.find(here).inspect(|c| c.used.set(true))
    }

    /// 1 for the strongest; those not named come after.
    pub fn national_rank(&self, code: &str) -> i64 {
        let teams = &self.national_teams;
        let at = teams.iter().position(|t| t == code);
        at.unwrap_or(teams.len() + 20) as i64 + 1
    }

    /// Part of the season played on a day, never nothing.
    pub fn gone_by(&self, day: Date) -> f64 {
        let (all, gone) = (
            self.end.days() - self.start.days(),
            day.days() - self.start.days(),
        );
        (f64::from(gone) / f64::from(all)).clamp(0.05, 1.0)
    }
}

//! Makes the players and the matches of a content from free sources: a survey (`releve.toml`) names the pages, what
//! they say is kept in a folder beside it, and the levels are estimated from facts. No name of a real club, player or
//! league stands in this crate.

mod estimate;
mod fetch;
mod people;
mod results;
mod survey;
mod wiki;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ofm_content::plain as simple;
use ofm_content::{Files, FixtureLine, Pack, PlayerLine, Problem, read, write_dir};
use ofm_core::Date;
use ofm_rules::{Position, RuleSet};
use ofm_world::content::PlayerContent;
use ofm_world::{Foot, TeamKind};

use estimate::{Estimate, Placed, Settled, Subject, settle};
use fetch::{Library, Part};
use people::{Career, Member, Season, SquadLine, career, squad};
use results::{fixtures, grid, ratings};
use survey::{ClubPage, Division, Survey};

/// The files written; the rest of the content is not touched.
const MADE: [&str; 2] = ["players.csv", "fixtures.csv"];

/// Reads a squad in the text of a page.
type ReadSquad = fn(&str) -> Vec<SquadLine>;

/// What was made, and what to look at again.
#[derive(Debug, Default)]
pub struct Report {
    pub clubs: Vec<ClubReport>,
    pub players: usize,
    pub fixtures: usize,
    /// In the squads, but left out: they have no page, or no date of birth.
    pub left_out: Vec<String>,
    /// Leagues the survey gives no level to, with the seasons they would have told about.
    pub unknown_leagues: Vec<(String, usize)>,
    pub warnings: Vec<String>,
}

#[derive(Debug)]
pub struct ClubReport {
    pub name: String,
    pub players: usize,
    /// Average level of its best eleven, in tenths.
    pub level: i64,
}

/// Reads the survey at `from`, then writes `players.csv` and `fixtures.csv` in the content at `to`. `data` holds the
/// rules of the game; `tell` hears of what takes time.
pub fn gather(
    from: &Path,
    to: &Path,
    data: &Path,
    tell: &dyn Fn(&str),
) -> Result<Report, Vec<Problem>> {
    let name = || from.display().to_string();
    let fail = |text: String| {
        vec![Problem {
            file: name(),
            text,
            ..Problem::default()
        }]
    };
    let text = std::fs::read_to_string(from).map_err(|e| fail(e.to_string()))?;
    let survey = Survey::parse(&text).map_err(fail)?;
    let before: Files = read(to).map_err(|p| vec![p])?;
    let mut by_hand = before.clone();
    by_hand.retain(|file, _| !MADE.contains(&file.as_str()));
    let mut pack = Pack::parse(&by_hand)?;
    let rules = RuleSet::load_dir(data).map_err(|e| fail(e.to_string()))?;
    let library = Library {
        wiki: &survey.wiki,
        dir: from.with_file_name("cache"),
        tell,
    };
    let french = survey.french_wiki.as_deref().map(|wiki| Library {
        wiki,
        dir: from.with_file_name("cache").join("fr"),
        tell,
    });
    let spanish = survey.spanish_wiki.as_deref().map(|wiki| Library {
        wiki,
        dir: from.with_file_name("cache").join("es"),
        tell,
    });
    let german = survey.german_wiki.as_deref().map(|wiki| Library {
        wiki,
        dir: from.with_file_name("cache").join("de"),
        tell,
    });
    let mut work = Work {
        from,
        survey: &survey,
        library,
        french,
        spanish,
        german,
        estimate: Estimate::standard(),
        rules: &rules,
        report: Report::default(),
    };
    pack.players = work.players().map_err(fail)?;
    pack.fixtures = work.fixtures().map_err(fail)?;
    // the other files are written by hand: they stay as they are
    let mut after = by_hand;
    let made = pack.files().into_iter();
    after.extend(made.filter(|(file, _)| MADE.contains(&file.as_str())));
    write_dir(to, &before, &after).map_err(|p| vec![p])?;
    Ok(work.report)
}

struct Work<'a> {
    from: &'a Path,
    survey: &'a Survey,
    library: Library<'a>,
    french: Option<Library<'a>>,
    spanish: Option<Library<'a>>,
    german: Option<Library<'a>>,
    estimate: Estimate,
    rules: &'a RuleSet,
    report: Report,
}

/// A player of a squad with a page and a date of birth.
struct Found {
    member: Member,
    page: String,
    career: Career,
    birth: Date,
    position: Position,
    names: (String, String),
    /// The year his contract ends in.
    until: Option<u16>,
    foot: Option<Foot>,
}

/// How strong each place was: in tenths of a level.
struct Places {
    /// Clubs whose results are known, by the titles of their pages.
    clubs: BTreeMap<String, i64>,
    /// Leagues: their level, and the matches of a team in a season.
    leagues: BTreeMap<String, (i64, f64)>,
    /// The league a club plays in now.
    league_of: BTreeMap<String, String>,
}

impl<'a> Work<'a> {
    fn players(&mut self) -> Result<Vec<PlayerLine>, String> {
        let survey = self.survey;
        let today = survey.today;
        let of = |d| Division::clubs(d).map(move |c| (d, c));
        let clubs: Vec<(&Division, &ClubPage)> = survey.divisions.iter().flat_map(of).collect();
        let titles: Vec<String> = clubs.iter().map(|(_, c)| c.page.clone()).collect();
        self.library.fetch(&titles, Part::Whole)?;
        let mut squads = Vec::new();
        for (_, club) in &clubs {
            let page = self.library.page(&club.page, Part::Whole);
            let page = page.ok_or(format!("{} : pas de page « {} »", club.name, club.page))?;
            let mut members = squad(&page.text);
            for m in &mut members {
                if let Some(usual) = survey.codes.get(&m.nation) {
                    m.nation.clone_from(usual);
                }
            }
            if members.is_empty() {
                (self.report.warnings).push(format!("{} : aucun effectif sur sa page", club.name));
            }
            squads.push(members);
        }
        let titles: Vec<String> = (squads.iter().flatten())
            .filter_map(|m| m.page.clone())
            .collect();
        self.library.fetch(&titles, Part::Whole)?;
        if let Some(french) = &self.french {
            let pages = clubs.iter().map(|(_, c)| c.page.clone());
            let titles: Vec<String> = titles.into_iter().chain(pages).collect();
            self.library.fetch(&titles, Part::French)?;
            let there = titles.iter().filter_map(|t| self.title_in_french(t));
            let there = there.chain(clubs.iter().filter_map(|(_, c)| c.french_squad.clone()));
            french.fetch(&there.collect::<Vec<_>>(), Part::Whole)?;
        }
        for (library, part, _) in self.others() {
            let pages: Vec<String> = clubs.iter().map(|(_, c)| c.page.clone()).collect();
            self.library.fetch(&pages, part)?;
            let there = pages.iter();
            let there = there.filter_map(|p| Some(self.library.page(p, part)?.text));
            library.fetch(&there.collect::<Vec<_>>(), Part::Whole)?;
        }
        if let Some(german) = &self.german {
            let mut pages = Vec::new();
            for (members, (_, club)) in squads.iter().zip(&clubs) {
                let lines = self.squad_elsewhere(club);
                let apart = members.iter().filter(|m| self.page_of(m).is_none());
                let own = apart.filter_map(|m| people::same_name(&m.name, &lines)?.page.clone());
                pages.extend(own);
            }
            german.fetch(&pages, Part::Whole)?;
            let careers = pages.iter().filter_map(|p| german.page(p, Part::Whole));
            let careers = careers.map(|p| people::german_career(&p.text, today));
            let there = careers.flat_map(|c| c.seasons).map(|s| s.club.page);
            german.fetch(&there.collect::<Vec<_>>(), Part::English)?;
        }
        let mut squads: Vec<Vec<Found>> = (squads.into_iter().zip(&clubs))
            .map(|(members, (_, club))| self.known(members, club, today))
            .collect();
        self.part_squads(&mut squads, &clubs);
        let places = self.places(&squads)?;

        let mut lines = Vec::new();
        for (squad, (division, club)) in squads.iter().zip(&clubs) {
            lines.extend(self.squad_lines(squad, division, club, &places));
        }
        self.report.players = lines.len();
        for wrong in survey.corrections.iter().filter(|c| !c.used.get()) {
            (self.report.warnings).push(format!("correction sans joueur : {}", wrong.player));
        }
        Ok(lines)
    }

    /// The wikis whose squads are read from the page of each club, and how.
    fn others(&self) -> Vec<(&Library<'a>, Part, ReadSquad)> {
        let spanish = self.spanish.iter();
        let spanish = spanish.map(|l| (l, Part::Spanish, people::spanish_squad as ReadSquad));
        let german = self.german.iter();
        let german = german.map(|l| (l, Part::German, people::german_squad as ReadSquad));
        spanish.chain(german).collect()
    }

    /// The squad of a club in another language than English: the last one that has it.
    fn squad_elsewhere(&self, club: &ClubPage) -> Vec<SquadLine> {
        let apart = club.french_squad.as_ref();
        let lines = match apart.zip(self.french.as_ref()) {
            Some((title, french)) => french.page(title, Part::Whole),
            None => self.page_in_french(&club.page),
        };
        let mut lines = lines.map_or_else(Vec::new, |p| people::french_squad(&p.text));
        for (library, part, squad) in self.others() {
            let title = self.library.page(&club.page, part);
            let page = title.and_then(|t| library.page(&t.text, Part::Whole));
            let own = page.map_or_else(Vec::new, |p| squad(&p.text));
            if !own.is_empty() {
                lines = own;
            }
        }
        lines
    }

    /// His page in English; without a link, a page under his name is that of someone else.
    fn page_of(&self, member: &Member) -> Option<fetch::Page> {
        self.library.page(member.page.as_deref()?, Part::Whole)
    }

    /// The career of someone without a page in English, his clubs by their titles in English.
    fn german_career(&self, line: Option<&SquadLine>, today: Date) -> Option<Career> {
        let german = self.german.as_ref()?;
        let page = german.page(line?.page.as_ref()?, Part::Whole)?;
        let mut career = people::german_career(&page.text, today);
        for season in &mut career.seasons {
            if let Some(there) = german.page(&season.club.page, Part::English) {
                season.club.page = there.text;
            }
        }
        Some(career)
    }

    fn title_in_french(&self, page: &str) -> Option<String> {
        Some(self.library.page(page, Part::French)?.text)
    }

    fn page_in_french(&self, page: &str) -> Option<fetch::Page> {
        let title = self.title_in_french(page)?;
        self.french.as_ref()?.page(&title, Part::Whole)
    }

    /// Someone two squads list plays for one of these clubs: the one that has him on loan, then the one his page names, then
    /// the first.
    fn part_squads(&mut self, squads: &mut [Vec<Found>], clubs: &[(&Division, &ClubPage)]) {
        let mut claims: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        let mut gone: BTreeSet<(usize, usize)> = BTreeSet::new();
        let claim = |(s, i): (usize, usize)| {
            let (found, club) = (&squads[s][i], clubs[s].1);
            let page = self.library.page(&club.page, Part::Whole).map(|p| p.title);
            let named = (found.career.club.as_ref()).is_some_and(|own| {
                [Some(&club.page), page.as_ref()].contains(&Some(own)) || *own == club.name
            });
            (found.member.loan, named)
        };
        for (s, squad) in squads.iter().enumerate() {
            for (i, found) in squad.iter().enumerate() {
                let name = &found.member.name;
                let born = format!("{} {:?}", simple(name), found.birth.ymd());
                let keys: Vec<String> = found.member.page.iter().cloned().chain([born]).collect();
                let here = (s, i);
                let before = keys.iter().find_map(|k| claims.get(k).copied());
                let kept = before.filter(|b| claim(*b) >= claim(here)).unwrap_or(here);
                if let Some(before) = before {
                    gone.insert(if kept == here { before } else { here });
                    let say = format!(
                        "{name} : dans deux effectifs, gardé à {}",
                        clubs[kept.0].1.name
                    );
                    self.report.warnings.push(say);
                }
                claims.extend(keys.into_iter().map(|k| (k, kept)));
            }
        }
        for (s, squad) in squads.iter_mut().enumerate() {
            let mut at = 0..;
            squad.retain(|_| !gone.contains(&(s, at.next().expect("without end"))));
        }
    }

    /// The members of a squad whose pages say enough.
    fn known(&mut self, members: Vec<Member>, club: &ClubPage, today: Date) -> Vec<Found> {
        let mut found: Vec<Found> = Vec::new();
        let lines = self.squad_elsewhere(club);
        if (self.french.is_some() || !self.others().is_empty()) && lines.is_empty() {
            let say = "aucun effectif dans une autre langue que l'anglais";
            (self.report.warnings).push(format!("{} : {say}", club.name));
        }
        for member in members {
            let title = member.page.as_deref().unwrap_or(&member.name);
            let fix = self.survey.correction(title, &club.name);
            if fix.is_some_and(|c| c.leave_out) {
                continue;
            }
            let own = member.page.as_deref();
            let line = people::same_name(&member.name, &lines);
            let mut career = match self.page_of(&member) {
                Some(page) => career(&page.text, today),
                None => self.german_career(line, today).unwrap_or_default(),
            };
            let birth = fix.and_then(|c| c.birth).or(career.birth);
            let Some(birth) = birth.or(line.and_then(|l| l.birth)) else {
                let who = format!("{} ({})", member.name, club.name);
                self.report.left_out.push(who);
                continue;
            };
            // the line in another language knows where the first name ends
            let names = line.map(|l| (l.first_name.clone(), l.last_name.clone()));
            let same = |(first, last): &(String, String)| {
                simple(&format!("{first} {last}")) == simple(&member.name)
            };
            let whole = |n: &(String, String)| !n.1.is_empty() && same(n);
            let names = names.filter(whole).unwrap_or_else(|| {
                let name = &member.name;
                let (first, last) = name.split_once(' ').unwrap_or(("", name));
                (first.to_owned(), last.to_owned())
            });
            let back = member.loan.then_some(self.survey.season as u16 + 1);
            let french = own.and_then(|own| self.page_in_french(own));
            let foot = french.as_ref().and_then(|p| people::french_foot(&p.text));
            let exact = |may| people::french_positions(&french.as_ref()?.text, may);
            if let Some((positions, left)) = career.vague.and_then(exact) {
                (career.positions, career.left, career.exact) = (positions, left, true);
            }
            let career_left = career.left;
            let position = fix.and_then(|c| c.position);
            career.exact |= position.is_some();
            let position = position.or(career.positions.first().copied());
            let position = position.unwrap_or_else(|| people::position_of(&member.line));
            found.push(Found {
                page: title.to_owned(),
                career,
                birth,
                position,
                names,
                until: back.or(line.and_then(|l| l.until)),
                foot: foot.or(career_left.then_some(Foot::Left)),
                member,
            });
        }
        let squad = found.iter();
        let squad = squad.map(|f| (f.position, !f.career.exact, f.career.height));
        for side in people::full_backs(&squad.collect::<Vec<_>>()) {
            found[side].position = Position::FullBack;
        }
        found
    }

    /// Reads what is needed to place every season of every career.
    fn places(&mut self, squads: &[Vec<Found>]) -> Result<Places, String> {
        let survey = self.survey;
        let titles: Vec<String> = survey.results.iter().map(|r| r.page.clone()).collect();
        self.library.fetch(&titles, Part::Whole)?;
        let mut matches = Vec::new();
        let mut own_league: Vec<(String, i32, &str)> = Vec::new();
        for source in &survey.results {
            let page = self.library.page(&source.page, Part::Whole);
            let page = page.ok_or(format!("pas de page « {} »", source.page))?;
            let weight = f64::from(self.estimate.season_weight) / 100.0;
            let played = grid(&page.text, weight.powi(survey.season - source.season));
            if played.is_empty() {
                (self.report.warnings).push(format!("{} : aucun résultat", source.page));
            }
            for m in &played {
                own_league.push((m.home.clone(), source.season, &source.league));
                own_league.push((m.away.clone(), source.season, &source.league));
            }
            matches.extend(played);
        }

        let seasons = || squads.iter().flatten().flat_map(|p| &p.career.seasons);
        let mut clubs: BTreeSet<String> = seasons().map(|s| s.club.page.clone()).collect();
        clubs.extend(own_league.iter().map(|(club, ..)| club.clone()));
        let own = survey.divisions.iter().flat_map(Division::clubs);
        clubs.extend(own.map(|c| c.page.clone()));
        let clubs: Vec<String> = clubs.into_iter().collect();
        self.library.fetch(&clubs, Part::Lead)?;
        let mut leagues: BTreeSet<String> = seasons().filter_map(|s| s.league.clone()).collect();
        leagues.extend(survey.leagues.iter().flat_map(|l| l.names.iter().cloned()));
        let mut league_of = BTreeMap::new();
        for club in &clubs {
            let named = || league_named(&self.library.page(club, Part::Lead)?.text);
            let told = survey.homes.get(club).cloned();
            if let Some(league) = told.or_else(named) {
                leagues.insert(league.clone());
                league_of.insert(self.title(club), league);
            }
        }
        let leagues: Vec<String> = leagues.into_iter().collect();
        self.library.fetch(&leagues, Part::Lead)?;
        for league in league_of.values_mut() {
            *league = self.title(league);
        }

        let mut known = BTreeMap::new();
        for league in &survey.leagues {
            for name in &league.names {
                known.insert(self.title(name), (league.level, league.matches));
            }
        }
        for m in &mut matches {
            (m.home, m.away) = (self.title(&m.home), self.title(&m.away));
        }
        // the last league of each club is its own
        own_league.sort_by_key(|(_, season, _)| *season);
        let last: BTreeMap<String, String> = (own_league.iter())
            .map(|(club, _, league)| (self.title(club), self.title(league)))
            .collect();
        let worth = ratings(&matches, self.estimate.still);
        let mut levels = BTreeMap::new();
        for league in last.values().collect::<BTreeSet<_>>() {
            let Some(&(level, _)) = known.get(league) else {
                return Err(format!("results : « {league} » n'est pas dans leagues"));
            };
            let of = || last.iter().filter(|(_, l)| *l == league).map(|(c, _)| c);
            let mean = of().map(|c| worth[c]).sum::<f64>() / of().count() as f64;
            for club in of() {
                let over = (worth[club] - mean) * self.estimate.goal;
                levels.insert(club.clone(), level + over.round() as i64);
            }
        }
        league_of.extend(last);
        Ok(Places {
            clubs: levels,
            leagues: known,
            league_of,
        })
    }

    /// The title a page goes by, wherever its name was read.
    fn title(&self, name: &str) -> String {
        let page = self.library.page(name, Part::Lead);
        page.map_or_else(|| name.to_owned(), |p| p.title)
    }

    /// Where a season was played; `None`, and noted, when nothing is known of the place.
    fn place<'s>(&mut self, season: &'s Season, places: &Places) -> Option<Placed<'s>> {
        let club = self.title(&season.club.page);
        let named = season.league.as_ref().map(|l| self.title(l));
        let home = places.league_of.get(&club);
        let Some(league) = named.as_ref().or(home) else {
            *self.unknown(&season.club.page) += 1;
            return None;
        };
        let Some(&(level, matches)) = places.leagues.get(league) else {
            *self.unknown(league) += 1;
            return None;
        };
        let recent = self.survey.season - season.year <= self.estimate.recent_seasons;
        let own = places.clubs.get(&club).filter(|_| {
            recent && !season.club.reserve && Some(league) == places.league_of.get(&club)
        });
        // a reserve team plays somewhere under its club, unless a page of its own tells its league
        let under = named.is_none() && season.club.reserve && !people::is_reserve(&club);
        let level = own.copied().unwrap_or(level) + if under { self.estimate.reserve } else { 0 };
        Some(Placed {
            season,
            level,
            matches,
        })
    }

    fn unknown(&mut self, league: &str) -> &mut usize {
        let known = &mut self.report.unknown_leagues;
        let at = known.iter().position(|(l, _)| l == league);
        let at = at.unwrap_or_else(|| {
            known.push((league.to_owned(), 0));
            known.len() - 1
        });
        &mut known[at].1
    }

    fn squad_lines(
        &mut self,
        squad: &[Found],
        division: &Division,
        club: &ClubPage,
        places: &Places,
    ) -> Vec<PlayerLine> {
        let survey = self.survey;
        let now = survey.season;
        let league = places.leagues.get(&self.title(&division.league));
        let usual = league.map_or(0, |l| l.0);
        let target = places.clubs.get(&self.title(&club.page)).copied();
        if target.is_none() {
            (self.report.warnings).push(format!("{} : aucun résultat connu", club.name));
        }
        let target = target.unwrap_or(usual);
        let mut placed: Vec<Vec<Placed>> = Vec::new();
        for player in squad {
            // the season being played has not had all its matches
            let day = player.career.updated.unwrap_or(survey.today);
            let gone = survey.gone_by(day);
            let seasons = player.career.seasons.iter();
            let seasons = seasons.filter(|s| s.year <= now && s.matches >= 0.0);
            let mut own: Vec<Placed> = seasons.filter_map(|s| self.place(s, places)).collect();
            for p in own.iter_mut().filter(|p| p.season.year == now) {
                p.matches *= gone;
            }
            placed.push(own);
        }
        let subjects: Vec<Subject> = (squad.iter())
            .map(|p| Subject {
                career: &p.career,
                birth: p.birth,
                position: p.position,
                club: target,
                national_rank: survey.national_rank(&p.member.nation),
                known: !p.career.seasons.is_empty(),
            })
            .collect();
        let mut levels: Vec<Settled> = (subjects.iter().zip(&placed))
            .map(|(who, seasons)| {
                let mut known = self.estimate.also(who.career, who.position);
                known[who.position as usize] = 20;
                let level = self.estimate.level(who, seasons, now);
                Settled { level, known }
            })
            .collect();
        settle(&mut levels, target, self.rules);

        let mut lines = Vec::new();
        for (i, p) in squad.iter().enumerate() {
            let fix = survey.correction(&p.page, &club.name);
            let level = fix.and_then(|c| c.level).unwrap_or(levels[i].level);
            let level = level.clamp(10, 200);
            let estimate = &self.estimate;
            let age = p.birth.age_on(survey.today);
            let potential = estimate.potential(level, usual, age);
            let attrs = estimate.attributes(
                &subjects[i],
                &placed[i],
                (level, now),
                p.member.captain,
                &self.rules.matches.positions,
            );
            let first = fix.and_then(|c| c.first_name.as_ref());
            let last = fix.and_then(|c| c.last_name.as_ref());
            let nation = fix.and_then(|c| c.nationality.as_deref());
            let nation = nation.unwrap_or(&p.member.nation).as_bytes();
            if nation.len() != 3 {
                (self.report.warnings).push(format!("{} : pays inconnu", p.member.name));
            }
            lines.push(PlayerLine {
                line: 0,
                nation: division.nation.clone(),
                club: club.name.clone(),
                player: PlayerContent {
                    first_name: first.unwrap_or(&p.names.0).clone(),
                    last_name: last.unwrap_or(&p.names.1).clone(),
                    birth: p.birth,
                    nationality: nation.try_into().ok(),
                    team: TeamKind::Senior,
                    position: p.position,
                    also: estimate.also(&p.career, p.position),
                    level: Some(level as u16),
                    potential: Some(fix.and_then(|c| c.potential).unwrap_or(potential)),
                    contract: p.until,
                    foot: fix.and_then(|c| c.foot).or(p.foot),
                    height_cm: p.career.height,
                    weight_kg: None,
                    attrs,
                },
            });
        }
        self.report.clubs.push(ClubReport {
            name: club.name.clone(),
            players: lines.len(),
            level: target,
        });
        lines
    }

    fn fixtures(&mut self) -> Result<Vec<FixtureLine>, String> {
        let mut lines = Vec::new();
        for division in &self.survey.divisions {
            let Some(address) = &division.fixtures else {
                continue;
            };
            let text = if address.starts_with("https://") {
                self.library.file(address)?
            } else {
                let beside = self.from.with_file_name(address);
                std::fs::read_to_string(beside).map_err(|e| format!("{address} : {e}"))?
            };
            let own = |called: &str| {
                let clubs = division.clubs();
                let mut own =
                    clubs.filter(|c| c.calls.iter().any(|n| n == called) || c.name == called);
                own.next().map(|c| c.name.clone())
            };
            let mut strangers = BTreeSet::new();
            for f in fixtures(&text, self.survey.season) {
                let (home, away) = (own(&f.home), own(&f.away));
                for (name, known) in [(&f.home, &home), (&f.away, &away)] {
                    if known.is_none() {
                        strangers.insert(name.clone());
                    }
                }
                if let (Some(home), Some(away)) = (home, away) {
                    lines.push(FixtureLine {
                        line: 0,
                        nation: division.nation.clone(),
                        division: division.division,
                        round: f.round,
                        date: f.date,
                        home,
                        away,
                    });
                }
            }
            if !strangers.is_empty() {
                let names: Vec<String> = strangers.into_iter().collect();
                return Err(format!(
                    "{address} : des équipes que `calls` ne donne pas : {}",
                    names.join(", ")
                ));
            }
        }
        self.report.fixtures = lines.len();
        Ok(lines)
    }
}

/// The league a club says it plays in.
fn league_named(text: &str) -> Option<String> {
    let text = wiki::clean(text);
    let boxes = wiki::templates(&text, |n| n.starts_with("infobox"));
    let (page, _) = wiki::link(boxes.first()?.1.get("league"))?;
    Some(people::without_year(&page).to_owned())
}

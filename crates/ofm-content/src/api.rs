//! What a script can read: what the screens of the game already show, and nothing else.

use std::cell::RefCell;
use std::rc::Rc;

use ofm_core::Date;
use ofm_sim::{Judge, News, believed_value, league_phase_ranking, league_ranking, news};
use ofm_view::life::{coach_text, own_club};
use ofm_view::market::{club_name, money};
use ofm_view::matches::{absence, person_name, position_text};
use ofm_view::news::news_text;
use ofm_view::{competition_of, edition_under_way, name_of, season_fixtures, short, team_name};
use ofm_world::{
    Attr, ClubId, CompetitionId, CompetitionKind, EditionId, FixtureId, NationId, Owner, PersonId,
    PlayerSeason, TeamId, TeamKind, World,
};
use rhai::{Array, Dynamic, Engine, EvalAltResult, ImmutableString, Map};

use crate::blocks::{club, edition, known, person};
use crate::table::{date, name_of as word, named};

/// What the functions work on, for the time of a call.
#[derive(Default)]
pub(crate) struct Desk {
    pub world: Option<Rc<World>>,
    pub manager: Option<usize>,
    /// Values that may still be read.
    pub left: usize,
}

impl Desk {
    /// What the club of the manager knows of the players.
    fn judge<'a>(&self, w: &'a World) -> Judge<'a> {
        Judge::new(w, self.manager.and_then(|m| own_club(w, m)))
    }
}

type Fault = Box<EvalAltResult>;
type Shared = Rc<RefCell<Desk>>;

/// The world, against `cost` values.
fn open(desk: &Shared, cost: usize) -> Result<Rc<World>, Fault> {
    let mut desk = desk.borrow_mut();
    let world = desk.world.clone();
    let world = world.ok_or("il n'y a pas de monde à lire hors d'une partie")?;
    desk.left =
        (desk.left.checked_sub(cost)).ok_or("trop de données lues, le script est arrêté")?;
    Ok(world)
}

fn maybe<T: Into<Dynamic>>(value: Option<T>) -> Dynamic {
    value.map_or(Dynamic::UNIT, Into::into)
}

fn id(index: usize) -> Dynamic {
    (index as i64).into()
}

/// The club of a team; nothing for a nation.
fn club_id(w: &World, team: TeamId) -> Dynamic {
    maybe(match w.teams[team.index()].owner {
        Owner::Club(c) => Some(c.index() as i64),
        Owner::Nation(_) => None,
    })
}

fn iso(day: Date) -> Dynamic {
    crate::pack::iso(day).into()
}

/// A map: its keys are part of the version of the functions.
macro_rules! map {
    ($($key:ident: $value:expr),* $(,)?) => {{
        let mut map = Map::new();
        $(map.insert(stringify!($key).into(), $value.into());)*
        map
    }};
}

fn array(maps: impl Iterator<Item = Map>) -> Array {
    maps.map(Into::into).collect()
}

pub(crate) fn register(engine: &mut Engine, desk: &Shared) {
    // the values of a map, as `open` counts them
    const PLAYER: usize = 32;
    const CLUB: usize = 16;
    const MATCH: usize = 20;
    const LINE: usize = 14;

    let d = desk.clone();
    engine.register_fn("today", move || open(&d, 1).map(|w| iso(w.meta.today)));
    let d = desk.clone();
    engine.register_fn("my_club", move || -> Result<Dynamic, Fault> {
        let w = open(&d, 1)?;
        let own = d.borrow().manager.and_then(|m| own_club(&w, m));
        Ok(maybe(own.map(|c| c.index() as i64)))
    });
    let d = desk.clone();
    engine.register_fn("nations", move || -> Result<Array, Fault> {
        let w = open(&d, 0)?;
        open(&d, 4 * w.nations.len())?;
        Ok(array(w.nations.iter().enumerate().map(|(i, n)| {
            map! {
                id: id(i),
                name: name_of(&w, n.name),
                code: String::from_utf8_lossy(&n.code).as_ref(),
                strength: i64::from(n.strength),
            }
        })))
    });
    let clubs = |w: &World, of: Option<NationId>| {
        let all = (0..w.clubs.len()).map(ClubId::from_index);
        let of = all.filter(|c| {
            of.is_none() || Some(w.cities[w.clubs[c.index()].city.index()].nation) == of
        });
        array(of.map(|c| map! { id: id(c.index()), name: club_name(w, c) }))
    };
    let d = desk.clone();
    engine.register_fn("clubs", move || -> Result<Array, Fault> {
        let w = open(&d, 0)?;
        open(&d, 2 * w.clubs.len())?;
        Ok(clubs(&w, None))
    });
    let d = desk.clone();
    engine.register_fn("clubs", move |nation: i64| -> Result<Array, Fault> {
        let w = open(&d, 0)?;
        open(&d, 2 * w.clubs.len())?;
        let nation = known(nation, w.nations.len(), "aucun pays")?;
        Ok(clubs(&w, Some(NationId::from_index(nation))))
    });
    let d = desk.clone();
    engine.register_fn("club", move |c: i64| -> Result<Map, Fault> {
        let w = open(&d, CLUB)?;
        Ok(club_map(&w, club(&w, c)?))
    });
    let d = desk.clone();
    engine.register_fn("squad", move |c: i64| {
        let w = open(&d, 100 * PLAYER)?;
        squad(&w, &d.borrow().judge(&w), c, "senior")
    });
    let d = desk.clone();
    engine.register_fn("squad", move |c: i64, team: ImmutableString| {
        let w = open(&d, 100 * PLAYER)?;
        squad(&w, &d.borrow().judge(&w), c, &team)
    });
    let d = desk.clone();
    engine.register_fn("player", move |p: i64| -> Result<Map, Fault> {
        let w = open(&d, PLAYER)?;
        Ok(player_map(&w, &d.borrow().judge(&w), person(&w, p)?))
    });
    let d = desk.clone();
    engine.register_fn(
        "attribute",
        move |p: i64, name: ImmutableString| -> Result<i64, Fault> {
            let w = open(&d, 1)?;
            let attr: Option<Attr> = named(&name);
            let attr = attr.ok_or_else(|| format!("aucun attribut « {name} »"))?;
            let of = person(&w, p)?;
            let seen = d.borrow().judge(&w).of(of);
            let (low, high) = seen.attr(&w.persons[of.index()], attr);
            Ok((i64::from(low) + i64::from(high)) / 2)
        },
    );
    let d = desk.clone();
    engine.register_fn("competitions", move || -> Result<Array, Fault> {
        let w = open(&d, 0)?;
        open(&d, 6 * w.competitions.len())?;
        let all = (0..w.competitions.len()).map(CompetitionId::from_index);
        let now = all.filter_map(|c| edition_under_way(&w, c).ok());
        Ok(array(now.map(|e| competition_map(&w, e))))
    });
    let d = desk.clone();
    engine.register_fn("competition", move |e: i64| -> Result<Map, Fault> {
        let w = open(&d, 6)?;
        Ok(competition_map(&w, edition(&w, e)?))
    });
    let d = desk.clone();
    engine.register_fn("table", move |e: i64| -> Result<Array, Fault> {
        let w = open(&d, 0)?;
        let e = edition(&w, e)?;
        open(&d, 11 * w.entries_of(e).len() + w.fixtures_of(e).len())?;
        Ok(table(&w, e))
    });
    let d = desk.clone();
    engine.register_fn("stats", move |e: i64| -> Result<Array, Fault> {
        let w = open(&d, 0)?;
        let lines = w.player_seasons_in(edition(&w, e)?);
        open(&d, LINE * lines.len())?;
        let line = |l: &ofm_world::PlayerSeasonId| {
            let l = &w.player_seasons[l.index()];
            let mut map = map! {
                player: id(l.person.index()),
                name: person_name(&w, l.person),
                club: club_id(&w, l.team),
                club_name: team_name(&w, l.team),
            };
            map.extend(sums([l].into_iter()));
            map
        };
        Ok(array(lines.iter().map(line)))
    });
    let d = desk.clone();
    engine.register_fn("matches", move |e: i64| -> Result<Array, Fault> {
        let w = open(&d, 0)?;
        let all = w.fixtures_of(edition(&w, e)?);
        open(&d, MATCH * all.len())?;
        Ok(array(all.iter().map(|f| match_map(&w, *f))))
    });
    let d = desk.clone();
    engine.register_fn("fixtures", move |c: i64| -> Result<Array, Fault> {
        let w = open(&d, 100 * MATCH)?;
        let all = season_fixtures(&w, w.senior_team(club(&w, c)?));
        Ok(array(all.into_iter().map(|f| match_map(&w, f))))
    });
    let d = desk.clone();
    engine.register_fn("news", move || -> Result<Array, Fault> {
        let w = open(&d, 5_000)?;
        let own = d.borrow().manager.and_then(|m| own_club(&w, m));
        let all = own.map_or(Vec::new(), |c| news(&w, c));
        Ok(array(all.iter().map(|n| event(&w, n))))
    });

    engine.register_fn("money", |amount: i64| money(amount));
    // 1234 with 2 digits: "12,34"
    engine.register_fn(
        "decimal",
        |value: i64, digits: i64| -> Result<String, Fault> {
            let digits = known(digits, 10, "decimal : pas de nombre de décimales")?;
            let (sign, value) = (if value < 0 { "−" } else { "" }, value.unsigned_abs());
            let one = 10u64.pow(digits as u32);
            let mut text = format!("{sign}{}", value / one);
            if digits > 0 {
                text += &format!(",{:0digits$}", value % one);
            }
            Ok(text)
        },
    );
    let day = |text: &str| -> Result<Date, Fault> {
        let day = date(text);
        day.ok_or_else(|| format!("« {text} » n'est pas une date AAAA-MM-JJ").into())
    };
    engine.register_fn("date_text", move |d: ImmutableString| day(&d).map(short));
    engine.register_fn(
        "days_between",
        move |a: ImmutableString, b: ImmutableString| -> Result<i64, Fault> {
            Ok(i64::from(day(&b)?.days()) - i64::from(day(&a)?.days()))
        },
    );
}

fn club_map(w: &World, club: ClubId) -> Map {
    let c = &w.clubs[club.index()];
    let league = w.league_at(w.senior_team(club), w.meta.today);
    let city = &w.cities[c.city.index()];
    let stadium = &w.stadiums[c.stadium.index()];
    map! {
        id: id(club.index()),
        name: name_of(w, c.name),
        city: name_of(w, city.name),
        nation: name_of(w, w.nations[city.nation.index()].name),
        nation_id: id(city.nation.index()),
        stadium: name_of(w, stadium.name),
        capacity: i64::from(stadium.capacity),
        reputation: i64::from(c.reputation),
        coach: coach_text(w, club),
        competition: maybe(league.map(|e| e.index() as i64)),
        division: maybe(league.map(|e| i64::from(competition_of(w, e).tier))),
    }
}

fn squad(w: &World, judge: &Judge, c: i64, team: &str) -> Result<Array, Fault> {
    let kind = match team {
        "senior" => TeamKind::Senior,
        "under19" => TeamKind::Under19,
        _ => return Err(format!("équipe « {team} » : senior ou under19").into()),
    };
    let team = w.team_of_kind(club(w, c)?, kind);
    let players = (w.squad_at(team, w.meta.today)).filter(|p| w.persons[p.index()].is_player());
    Ok(array(players.map(|p| player_map(w, judge, p))))
}

/// Matches, goals and so on, added up.
fn sums<'a>(lines: impl Iterator<Item = &'a PlayerSeason>) -> Map {
    let mut sum = [0i64; 8];
    for l in lines {
        let own = [
            l.matches.into(),
            l.starts.into(),
            l.minutes.into(),
            l.goals.into(),
            l.assists.into(),
            l.yellows.into(),
            l.reds.into(),
            l.ratings.into(),
        ];
        sum.iter_mut().zip(own).for_each(|(s, n): (_, i64)| *s += n);
    }
    let [
        matches,
        starts,
        minutes,
        goals,
        assists,
        yellows,
        reds,
        ratings,
    ] = sum;
    map! {
        matches: matches,
        starts: starts,
        minutes: minutes,
        goals: goals,
        assists: assists,
        yellows: yellows,
        reds: reds,
        // in hundredths
        rating: maybe((matches > 0).then(|| ratings / matches.max(1))),
    }
}

/// Levels are in tenths; what makes no sense for somebody who does not play is absent.
fn player_map(w: &World, judge: &Judge, person: PersonId) -> Map {
    let (p, today) = (&w.persons[person.index()], w.meta.today);
    let (plays, seen) = (p.is_player(), judge.of(person));
    let owner = w.owner_contract(person, today);
    let nation = &w.nations[p.nation.index()];
    let of = |c: ClubId| c.index() as i64;
    let (caps, caps_goals) = w.caps_of(person);
    let mut map = map! {
        id: id(person.index()),
        name: person_name(w, person),
        birth: iso(p.birth),
        age: i64::from(p.birth.age_on(today)),
        nation: name_of(w, nation.name),
        nation_id: id(p.nation.index()),
        position: maybe(plays.then(|| word(&p.best_position()))),
        position_text: maybe(plays.then(|| position_text(p.best_position()))),
        level: maybe(plays.then(|| i64::from(seen.level))),
        known: maybe(plays.then_some(seen.known / 10)),
        potential: maybe(plays.then(|| i64::from(seen.potential))),
        value: maybe(plays.then(|| believed_value(w, person, &seen))),
        height: i64::from(p.height_cm),
        weight: i64::from(p.weight_kg),
        club: maybe(owner.map(|c| of(w.club_of(c)))),
        club_name: maybe(owner.map(|c| club_name(w, w.club_of(c)))),
        on_loan_at: maybe(w.loan_of(person, today).map(|c| of(w.club_of(c)))),
        wage: maybe(owner.map(|c| seen.amount(w.contracts[c.index()].weekly_wage.into()))),
        contract_end: maybe(owner.map(|c| iso(w.contracts[c.index()].end))),
        absence: absence(w, person),
        caps: i64::from(caps),
        caps_goals: i64::from(caps_goals),
    };
    let now = |l: &&PlayerSeason| {
        let s = &w.seasons[w.editions[l.edition.index()].season.index()];
        (s.start..=s.end).contains(&today)
    };
    map.extend(sums(w.club_seasons_of(person).filter(now)));
    map
}

fn competition_map(w: &World, e: EditionId) -> Map {
    let c = competition_of(w, e);
    let kind = match c.kind {
        CompetitionKind::League => "league",
        CompetitionKind::SecondStage => "second_stage",
        CompetitionKind::Cup if c.tier == 0 => "cup",
        CompetitionKind::Cup => "league_cup",
        CompetitionKind::Supercup => "supercup",
        CompetitionKind::Playoff => "playoff",
        CompetitionKind::Playout => "playout",
        CompetitionKind::Decider => "decider",
        CompetitionKind::Continental => "continental",
        CompetitionKind::ContinentalSupercup => "continental_supercup",
        CompetitionKind::International => "international",
        CompetitionKind::Friendly => "friendly",
    };
    map! {
        id: id(e.index()),
        name: name_of(w, c.name),
        kind: kind,
        tier: i64::from(c.tier),
        nation: maybe(c.nation.map(|n| name_of(w, w.nations[n.index()].name))),
        nation_id: maybe(c.nation.map(|n| n.index() as i64)),
    }
}

/// Of a league or of a league phase; other competitions have none.
fn table(w: &World, e: EditionId) -> Array {
    let ranking = match competition_of(w, e).kind {
        CompetitionKind::League | CompetitionKind::SecondStage => league_ranking(w, e),
        CompetitionKind::Continental => league_phase_ranking(w, e),
        _ => return Array::new(),
    };
    array(ranking.rows.iter().enumerate().map(|(i, r)| {
        let team = TeamId(r.team);
        map! {
            rank: i as i64 + 1,
            club: club_id(w, team),
            name: team_name(w, team),
            played: i64::from(r.played),
            won: i64::from(r.won),
            drawn: i64::from(r.drawn),
            lost: i64::from(r.lost),
            goals_for: i64::from(r.goals_for),
            goals_against: i64::from(r.goals_against),
            points: i64::from(r.points),
        }
    }))
}

fn match_map(w: &World, f: FixtureId) -> Map {
    let fx = &w.fixtures[f.index()];
    let of = |t: TeamId| club_id(w, t);
    let score = fx.score.as_ref();
    let goals = score.map(|s| s.total());
    let shootout = score.and_then(|s| s.penalties);
    map! {
        id: id(f.index()),
        date: iso(fx.date),
        competition: id(fx.edition.index()),
        competition_name: name_of(w, competition_of(w, fx.edition).name),
        round: i64::from(fx.round),
        home: of(fx.home),
        away: of(fx.away),
        home_name: team_name(w, fx.home),
        away_name: team_name(w, fx.away),
        played: score.is_some(),
        home_goals: maybe(goals.map(|g| i64::from(g.0))),
        away_goals: maybe(goals.map(|g| i64::from(g.1))),
        home_penalties: maybe(shootout.map(|g| i64::from(g.0))),
        away_penalties: maybe(shootout.map(|g| i64::from(g.1))),
    }
}

/// A news, as `on_event` gets it.
pub(crate) fn event(w: &World, n: &News) -> Map {
    map! {
        date: iso(n.on),
        kind: word(&n.story),
        text: news_text(w, n),
        club: id(n.club.index()),
        other: maybe(n.other.map(|c| c.index() as i64)),
        player: maybe(n.person.map(|p| p.index() as i64)),
        competition: maybe(n.edition.map(|e| e.index() as i64)),
        game: maybe(n.fixture.map(|f| f.index() as i64)),
        number: n.number,
    }
}

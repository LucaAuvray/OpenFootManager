//! What a coach reads in the news: found in the tables of the world, never stored.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use ofm_core::Date;
use ofm_rules::Story;
use ofm_world::{
    BanReason, Cause, ClubId, CompetitionKind, ContractId, ContractKind, EditionId, Exit,
    FixtureId, NationId, Penalty, PersonId, Reason, SeasonId, TalkEnd, TeamKind, World,
};

use crate::international::nations_winner;
use crate::knockout::is_playoff;
use crate::life::ONE_SIDED;
use crate::scouting;
use crate::stages;

/// The reason that goes with a story.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Ban(BanReason),
    Exit(Exit),
    Penalty(Penalty),
    Deal(ContractKind),
    Answer(TalkEnd),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct News {
    pub on: Date,
    pub story: Story,
    /// Whose story it is.
    pub club: ClubId,
    /// The opponent, the buyer, the bidder.
    pub other: Option<ClubId>,
    pub person: Option<PersonId>,
    pub nation: Option<NationId>,
    pub edition: Option<EditionId>,
    pub fixture: Option<FixtureId>,
    /// Money, matches, players or points, as the story goes.
    pub number: i64,
    pub until: Option<Date>,
    pub why: Option<Why>,
}

impl News {
    fn new(on: Date, story: Story, club: ClubId) -> News {
        News {
            on,
            story,
            club,
            other: None,
            person: None,
            nation: None,
            edition: None,
            fixture: None,
            number: 0,
            until: None,
            why: None,
        }
    }
}

/// The news of the last days for the coach of a club, the latest first, then the heaviest.
pub fn news(w: &World, club: ClubId) -> Vec<News> {
    let rules = &w.rules.news;
    let first = w.meta.today.add_days(-i32::from(rules.days));
    let mut out = Vec::new();
    matches(w, club, first, &mut out);
    trophies(w, club, &mut out);
    nations(w, club, first, &mut out);
    moves(w, club, first, &mut out);
    answers(w, club, first, &mut out);
    squad(w, club, &mut out);
    office(w, club, &mut out);
    out.extend(coaches(w, club, first));
    out.retain(|n| (first..w.meta.today).contains(&n.on));
    out.sort_by_key(|n| (Reverse(n.on), Reverse(rules.story(n.story).weight), n.story));
    out
}

/// Those of the day just gone that he should be told at once.
pub fn stops(w: &World, club: ClubId) -> Vec<News> {
    let (rules, yesterday) = (&w.rules.news, w.meta.today.add_days(-1));
    let mut out = news(w, club);
    out.retain(|n| {
        let short = n.story == Story::Injury && n.number < i64::from(rules.long_injury);
        n.on == yesterday && rules.story(n.story).stops && !short
    });
    out
}

/// His results, and those of the rest of his league.
fn matches(w: &World, club: ClubId, first: Date, out: &mut Vec<News>) {
    let team = w.senior_team(club);
    let recent = |f: &&FixtureId| {
        let f = &w.fixtures[f.index()];
        f.score.is_some() && f.date >= first
    };
    for &id in w.fixtures_of_team(team).iter().filter(recent) {
        let f = &w.fixtures[id.index()];
        let score = f.score.as_ref().expect("played");
        let (home, away) = score.total();
        let gap = i32::from(home) - i32::from(away);
        let shootout = (score.penalties).map_or(0, |(h, a)| (i32::from(h) - i32::from(a)).signum());
        let his = if f.home == team { 1 } else { -1 };
        let story = match (his * gap, his * shootout) {
            (ONE_SIDED.., _) => Story::BigWin,
            (1.., _) | (0, 1) => Story::Win,
            (0, 0) => Story::Draw,
            (gap, _) if gap <= -ONE_SIDED => Story::HeavyDefeat,
            _ => Story::Defeat,
        };
        let other = if f.home == team { f.away } else { f.home };
        out.push(News {
            other: Some(w.teams[other.index()].club()),
            edition: Some(f.edition),
            fixture: Some(id),
            ..News::new(f.date, story, club)
        });
    }
    let Some(league) = w.league_at(team, w.meta.today) else {
        return;
    };
    let league = stages::table_of(w, w.editions[league.index()].season, team);
    let mut days: Vec<(Date, i64)> = Vec::new();
    for f in w.fixtures_of(league).iter().filter(recent) {
        let f = &w.fixtures[f.index()];
        if f.home != team && f.away != team {
            match days.iter_mut().find(|(on, _)| *on == f.date) {
                Some((_, count)) => *count += 1,
                None => days.push((f.date, 1)),
            }
        }
    }
    out.extend(days.into_iter().map(|(on, number)| News {
        edition: Some(league),
        number,
        ..News::new(on, Story::Round, club)
    }));
}

/// Who won what in his nation and on the continent, and the division he goes to.
fn trophies(w: &World, club: ClubId, out: &mut Vec<News>) {
    let team = w.senior_team(club);
    let nation = w.seasons_of(w.nation_of_team(team));
    let last = |seasons: &[SeasonId]| seasons.iter().rev().take(2).copied().collect::<Vec<_>>();
    for season in [last(nation), last(w.continental_seasons())].concat() {
        for &e in w.editions_of_season(season) {
            let dates = w.fixtures_of(e).iter().map(|f| w.fixtures[f.index()].date);
            let Some(on) = dates.max() else { continue };
            let of = &w.competitions[w.editions[e.index()].competition.index()];
            // its pools tell it all, and nothing is won in those after the first
            if of.kind == CompetitionKind::League && stages::goes_on(w, e) {
                continue;
            }
            let minor = of.kind == CompetitionKind::SecondStage && !stages::crowns(w, e);
            let playoff = is_playoff(of.kind);
            for o in w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()]) {
                let won = matches!(o.reason, Reason::Won { .. });
                let edition = Some(e);
                if o.position == 1 && !playoff && !minor && of.kind != CompetitionKind::Decider {
                    let winner = w.teams[o.team.index()].club();
                    out.push(News {
                        edition,
                        ..News::new(on, Story::Trophy, winner)
                    });
                }
                if o.team != team {
                    continue;
                }
                let league = w.league_at(team, on);
                let tier =
                    |e: EditionId| w.competitions[w.editions[e.index()].competition.index()].tier;
                let upper = league.is_some_and(|l| tier(l) == of.tier);
                let story = match o.reason {
                    Reason::Promoted { .. } => Story::Promoted,
                    Reason::Relegated { .. } => Story::Relegated,
                    _ if playoff && won && !upper => Story::Promoted,
                    _ if playoff && !won && upper => Story::Relegated,
                    _ => continue,
                };
                out.push(News {
                    edition,
                    ..News::new(on, story, club)
                });
            }
        }
    }
}

/// Which nation won what, and who of his players is with his own.
fn nations(w: &World, club: ClubId, first: Date, out: &mut Vec<News>) {
    // an edition ends within a year of its opening: at most two others and two years of friendlies are opened since
    let last = w.international_seasons().iter().rev().take(4);
    for &e in last.flat_map(|s| w.editions_of_season(*s)) {
        let season = &w.seasons[w.editions[e.index()].season.index()];
        if let Some(nation) = nations_winner(w, e).filter(|_| season.end >= first) {
            out.push(News {
                nation: Some(nation),
                edition: Some(e),
                ..News::new(season.end, Story::NationTrophy, club)
            });
        }
    }
    let squad = w.squad_at(w.senior_team(club), w.meta.today);
    let mut gone: BTreeMap<Date, (i64, Date)> = BTreeMap::new();
    for c in squad.filter_map(|p| w.call_up_of(p)) {
        let (count, until) = gone.entry(c.from).or_insert((0, c.until));
        (*count, *until) = (*count + 1, c.until.max(*until));
    }
    out.extend(gone.into_iter().map(|(on, (number, until))| News {
        number,
        until: Some(until),
        ..News::new(on, Story::CalledUp, club)
    }));
}

/// Who came, who left, and the dearest moves between the other clubs of his nation.
fn moves(w: &World, club: ClubId, first: Date, out: &mut Vec<News>) {
    let nation = w.nation_of_team(w.senior_team(club));
    let made = w.contracts[0].start; // the squads the world was made with did not move
    let mut elsewhere = Vec::new();
    let mut seen = |id: ContractId, out: &mut Vec<News>| {
        let c = &w.contracts[id.index()];
        let senior = w.teams[c.team.index()].kind == TeamKind::Senior;
        if c.start <= made || !senior || w.persons[c.person.index()].is_staff() {
            return;
        }
        let day = match c.kind {
            ContractKind::Permanent => c.start.add_days(-1),
            ContractKind::Loan => c.start,
        };
        let from = w.owner_contract(c.person, day).map(|o| w.club_of(o));
        let to = w.club_of(id);
        if from == Some(to) {
            return; // a new contract, or a youth who turns professional
        }
        let story = match (to == club, from == Some(club)) {
            (true, _) => Story::Signing,
            (_, true) => Story::Sale,
            _ => Story::Transfer,
        };
        let told = News {
            other: if to == club { from } else { Some(to) },
            person: Some(c.person),
            number: c.fee.into(),
            why: Some(Why::Deal(c.kind)),
            ..News::new(c.start.add_days(-1), story, club)
        };
        if story != Story::Transfer {
            out.push(told);
        } else if c.fee > 0
            && [Some(to), from]
                .into_iter()
                .flatten()
                .any(|c| w.nation_of_team(w.senior_team(c)) == nation)
        {
            elsewhere.push(News {
                club: to,
                other: from,
                ..told
            });
        }
    };
    // Contracts are in the order they were signed, and none starts before that.
    let signed = w
        .contracts
        .iter()
        .rposition(|c| c.start < first)
        .map_or(0, |i| i + 1);
    for i in signed..w.contracts.len() {
        seen(ContractId::from_index(i), out);
    }
    // shortcut: a player who had signed long before his new contract starts is only told when he
    // joins him; one he loses that way was told when the contract ran out
    for &id in w.contracts_of_team(w.senior_team(club)) {
        if id.index() < signed && w.contracts[id.index()].start >= first {
            seen(id, out);
        }
    }
    let most = usize::from(w.rules.news.elsewhere);
    out.extend(best_of_each_day(elsewhere, most, |n| n.number));
}

/// What happens to his players.
fn squad(w: &World, club: ClubId, out: &mut Vec<News>) {
    let (rules, today) = (&w.rules.news, w.meta.today);
    let senior = w.senior_team(club);
    if let Some(m) = w.manager_of(club) {
        for h in &w.managers[m].infirmary {
            out.push(News {
                person: Some(h.person),
                number: i64::from(h.until.days() - h.on.days()),
                until: Some(h.until),
                ..News::new(h.on, Story::Injury, club)
            });
        }
    }
    let mut ends: BTreeMap<Date, i64> = BTreeMap::new();
    for person in w.squad_at(senior, today) {
        let about = |on, story| News {
            person: Some(person),
            ..News::new(on, story, club)
        };
        for b in w.bans_of(person) {
            out.push(News {
                number: b.matches.into(),
                why: Some(Why::Ban(b.reason)),
                ..about(w.fixtures[b.fixture.index()].date, Story::Suspension)
            });
        }
        for e in w.episodes_of(person) {
            let story = match e.cause {
                Cause::WantsAway => Story::Unhappy,
                Cause::PromiseKept => Story::PromiseKept,
                Cause::PromiseBroken => Story::PromiseBroken,
                _ => continue,
            };
            out.push(about(e.on, story));
        }
        let own = w
            .owner_contract(person, today)
            .filter(|c| w.club_of(*c) == club);
        if let Some(c) = own.filter(|_| w.next_contract(person, today).is_none()) {
            *ends.entry(w.contracts[c.index()].end).or_default() += 1;
        }
    }
    out.extend(ends.into_iter().map(|(end, number)| News {
        number,
        until: Some(end),
        ..News::new(end.add_days(-i32::from(rules.expiry)), Story::Expiry, club)
    }));

    let made = w.contracts[0].start;
    let mut joined: BTreeMap<Date, i64> = BTreeMap::new();
    for id in w.contracts_of_team(w.team_of_kind(club, TeamKind::Under19)) {
        let c = &w.contracts[id.index()];
        if c.start > made && w.contracts_of_person(c.person).first() == Some(id) {
            *joined.entry(c.start.add_days(-1)).or_default() += 1;
        }
    }
    out.extend(joined.into_iter().map(|(on, number)| News {
        number,
        ..News::new(on, Story::Youth, club)
    }));
}

/// What the humans who coach the players he asked for told him.
fn answers(w: &World, club: ClubId, first: Date, out: &mut Vec<News>) {
    if w.recruiter(club).is_none() {
        return;
    }
    // what a club of the computer says, or a player, is told on the spot
    let late = |end| {
        matches!(
            end,
            TalkEnd::NotForSale
                | TalkEnd::TooExpensive { .. }
                | TalkEnd::ChoseAnother
                | TalkEnd::FailedMedical
        )
    };
    for t in (w.talks.iter()).filter(|t| t.club == club && t.on >= first && late(t.end)) {
        let owner = w.owner_contract(t.person, t.on).map(|c| w.club_of(c));
        if owner.is_some_and(|o| o != club && w.recruiter(o).is_some()) {
            out.push(News {
                other: owner,
                person: Some(t.person),
                why: Some(Why::Answer(t.end)),
                ..News::new(t.on, Story::Answered, club)
            });
        }
    }
}

/// What waits on his desk: offers, the press, his board, the auditors.
fn office(w: &World, club: ClubId, out: &mut Vec<News>) {
    if let Some(m) = w.manager_of(club).map(|m| &w.managers[m]) {
        out.extend(m.bids.iter().map(|b| News {
            other: Some(b.club),
            person: Some(b.person),
            number: b.fee.into(),
            until: Some(b.until),
            why: Some(Why::Deal(b.kind)),
            ..News::new(b.on, Story::Offer, club)
        }));
        let done = |p: &PersonId| {
            let r = m.reports.binary_search_by_key(p, |r| r.person).ok()?;
            Some((*p, m.reports[r].done?))
        };
        out.extend(m.followed.iter().filter_map(done).map(|(p, on)| News {
            person: Some(p),
            ..News::new(on, Story::Report, club)
        }));
        let back = m.missions.iter().filter_map(|s| Some((s, s.back?)));
        out.extend(back.map(|(s, on)| News {
            person: s.best,
            edition: scouting::latest(w, s.brief.competition),
            number: s.found.into(),
            ..News::new(on, Story::ScoutBack, club)
        }));
        if let Some(press) = &m.press {
            let asked = press.questions.iter().flatten();
            let number = asked.filter(|q| q.answer.is_none()).count() as i64;
            let arrived = || {
                w.owner_contract(m.person, w.meta.today)
                    .map(|c| w.contracts[c.index()].start)
            };
            let on = match press.fixture {
                Some(f) => Some(w.fixtures[f.index()].date),
                None => arrived().map(|start| start.add_days(-1)),
            };
            if let Some(on) = on.filter(|_| number > 0) {
                out.push(News {
                    number,
                    fixture: press.fixture,
                    ..News::new(on, Story::Press, club)
                });
            }
        }
    }
    if let Some(n) = w.seat(club).notice {
        out.push(News {
            number: n.wanted.into(),
            ..News::new(n.on, Story::Ultimatum, club)
        });
    }
    out.extend(w.sanctions.iter().filter(|s| s.club == club).map(|s| News {
        why: Some(Why::Penalty(s.penalty)),
        ..News::new(s.on, Story::Sanction, club)
    }));
}

/// The coaches who come and go in his nation.
fn coaches(w: &World, club: ClubId, first: Date) -> impl Iterator<Item = News> {
    let nation = w.nation_of_team(w.senior_team(club));
    let (mut left, mut came) = (Vec::new(), Vec::new());
    for d in &w.departures {
        if d.club == club || w.nation_of_team(w.senior_team(d.club)) != nation {
            continue;
        }
        if d.on >= first {
            left.push(News {
                person: Some(d.person),
                why: Some(Why::Exit(d.exit)),
                ..News::new(d.on, Story::CoachOut, d.club)
            });
        }
        if let Some(next) = d.next.filter(|n| n.on >= first) {
            came.push(News {
                person: Some(next.person),
                ..News::new(next.on, Story::CoachIn, d.club)
            });
        }
    }
    let most = usize::from(w.rules.news.elsewhere);
    let fame = |n: &News| i64::from(w.clubs[n.club.index()].reputation);
    let (left, came) = (
        best_of_each_day(left, most, fame),
        best_of_each_day(came, most, fame),
    );
    left.into_iter().chain(came)
}

fn best_of_each_day(mut all: Vec<News>, most: usize, worth: impl Fn(&News) -> i64) -> Vec<News> {
    all.sort_by_key(|n| (n.on, Reverse(worth(n)), n.club, n.person));
    let mut rank = 0;
    let mut day = None;
    all.retain(|n| {
        rank = if day == Some(n.on) { rank + 1 } else { 0 };
        day = Some(n.on);
        rank < most
    });
    all
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ofm_world::{Bid, Episode, GenParams, Hurt, Interest, Marks, Notice, Sanction, WorldSize};

    use super::*;
    use crate::test_support::rules;
    use crate::{Simulation, new_game};

    const HIS: ClubId = ClubId(3);

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day).unwrap()
    }

    fn taken() -> Simulation {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        sim.take_charge(HIS, ("Ada", "Lune"), None).unwrap();
        sim
    }

    /// The stories of each day of a season, as he reads them the morning after.
    #[test]
    fn a_season_tells_every_match_injury_and_move_on_its_day() {
        let mut sim = taken();
        let mut told = BTreeSet::new();
        let (mut hurt, mut played) = (0, 0);
        while sim.world.meta.today < d(2027, 7, 20) {
            let before = sim.world.clone();
            sim.advance_day();
            let w = &sim.world;
            if w.manager_of(HIS).is_none() {
                break; // sacked: he reads no more
            }
            let yesterday = before.meta.today;
            let news = news(w, HIS);
            let first = w.meta.today.add_days(-i32::from(w.rules.news.days));
            assert!(news.iter().all(|n| (first..=yesterday).contains(&n.on)));
            assert!(news.is_sorted_by_key(|n| std::cmp::Reverse(n.on)));
            let of_day: Vec<&News> = news.iter().filter(|n| n.on == yesterday).collect();
            told.extend(of_day.iter().map(|n| n.story));

            let team = w.senior_team(HIS);
            for f in w
                .fixtures_of_team(team)
                .iter()
                .map(|f| (*f, &w.fixtures[f.index()]))
            {
                if f.1.date == yesterday {
                    let his: Vec<_> = of_day.iter().filter(|n| n.fixture == Some(f.0)).collect();
                    let results = his.iter().filter(|n| n.story <= Story::HeavyDefeat);
                    assert_eq!(results.count(), 1, "{yesterday}");
                    played += 1;
                }
            }
            for p in w.squad_at(team, yesterday) {
                let out = |w: &World| w.persons[p.index()].fit_from;
                if out(w) > w.meta.today && out(&before) <= yesterday {
                    let told = |n: &&&News| n.story == Story::Injury && n.person == Some(p);
                    assert_eq!(of_day.iter().filter(told).count(), 1, "{yesterday} {p:?}");
                    hurt += 1;
                }
            }
        }
        assert!(played > 10 && hurt > 3, "{played} {hurt}");
        for story in [
            Story::Win,
            Story::Defeat,
            Story::Round,
            Story::Transfer,
            Story::Press,
        ] {
            assert!(told.contains(&story), "{story:?} : {told:?}");
        }
    }

    #[test]
    fn what_waits_for_him_stops_the_days() {
        let mut sim = taken();
        while sim.world.meta.today < d(2026, 9, 10) {
            sim.advance_day();
        }
        let w = &mut sim.world;
        let yesterday = w.meta.today.add_days(-1);
        let squad: Vec<PersonId> = w.squad_at(w.senior_team(HIS), yesterday).collect();
        let quiet: Vec<Story> = stops(w, HIS).iter().map(|n| n.story).collect();
        assert!(!quiet.contains(&Story::Offer) && !quiet.contains(&Story::Ultimatum));
        w.managers[0].bids.push(Bid {
            on: yesterday,
            until: yesterday.add_days(5),
            club: ClubId(0),
            person: squad[2],
            kind: ContractKind::Permanent,
            fee: 3_000_000,
            wage: 10_000,
            end: d(2029, 6, 30),
            marks: Marks::default(),
            interest: Interest::default(),
        });
        w.seats[HIS.index()].notice = Some(Notice {
            on: yesterday,
            left: 5,
            wanted: 7,
            won: 0,
        });
        w.add_episode(Episode {
            person: squad[4],
            on: yesterday,
            cause: Cause::WantsAway,
            by: -10,
        });
        let season = w.account(HIS).season;
        w.sanctions.push(Sanction {
            club: HIS,
            season,
            on: yesterday,
            penalty: Penalty::Warning,
            breach: ofm_world::Breach::SquadCost {
                share: 80,
                allowed: 70,
            },
        });
        let long = i32::from(w.rules.news.long_injury);
        let hurt = [(squad[0], long + 5), (squad[1], 6)].map(|(person, days)| Hurt {
            on: yesterday,
            person,
            until: yesterday.add_days(days),
        });
        w.managers[0].infirmary = hurt.to_vec();
        let found = stops(w, HIS);
        let of = |story| found.iter().find(|n| n.story == story);
        let offer = of(Story::Offer).unwrap();
        assert_eq!(
            (offer.other, offer.person),
            (Some(ClubId(0)), Some(squad[2]))
        );
        assert_eq!(
            (offer.number, offer.until),
            (3_000_000, Some(yesterday.add_days(5)))
        );
        assert_eq!(of(Story::Ultimatum).unwrap().number, 7);
        assert_eq!(of(Story::Unhappy).unwrap().person, Some(squad[4]));
        assert_eq!(
            of(Story::Sanction).unwrap().why,
            Some(Why::Penalty(Penalty::Warning))
        );
        // only the long absence stops him; both are told
        let hurt = |news: &[News]| -> Vec<Option<PersonId>> {
            let hurt = news
                .iter()
                .filter(|n| n.story == Story::Injury && n.on == yesterday);
            hurt.map(|n| n.person).collect()
        };
        assert_eq!(hurt(&found), [Some(squad[0])]);
        assert_eq!(hurt(&news(w, HIS)).len(), 2);
        // the heaviest first
        let weight = |n: &News| w.rules.news.story(n.story).weight;
        assert!(found.is_sorted_by_key(|n| std::cmp::Reverse(weight(n))));
        // a day later, nothing new
        w.meta.today = w.meta.today.add_days(1);
        assert!(stops(w, HIS).iter().all(|n| n.on > yesterday));
        assert!(news(w, HIS).iter().any(|n| n.story == Story::Offer));
    }
}

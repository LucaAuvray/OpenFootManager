//! The dressing room, the board and the press as text, and what an intent changed.

use ofm_sim::{
    Climate, Demand, Echo, Heard, Intent, Judge, Mind, Reaction, Say, board_view, dressing_room,
    means, mind,
};
use ofm_world::{
    BoardMarks, Brief, Cause, ClubId, Conference, Exit, PersonId, Pledge, Question, World,
};

use crate::market::{club_name, end_text, money};
use crate::matches::{person_name, position_text};
use crate::person::level_text;
use crate::{name_of, score_text, short, signed, team_name};

/// The club he coaches, from tomorrow at the latest.
pub fn own_club(w: &World, manager: usize) -> Option<ClubId> {
    let person = w.managers.get(manager)?.person;
    let last = *w.contracts_of_person(person).last()?;
    (w.contracts[last.index()].end >= w.meta.today).then(|| w.club_of(last))
}

pub fn say_text(say: Say) -> &'static str {
    match say {
        Say::Praise => "vos félicitations",
        Say::Criticise => "vos critiques",
        Say::Reassure => "vos paroles rassurantes",
        Say::PromiseTime => "votre promesse de temps de jeu",
        Say::PromiseExit => "votre promesse d'un départ",
    }
}

/// Whom a scout looks for, and where.
pub fn brief_text(w: &World, b: &Brief) -> String {
    let competition = &w.competitions[b.competition.index()];
    let mut text = name_of(w, competition.name).to_owned();
    if let Some(nation) = competition.nation {
        text += &format!(" ({})", name_of(w, w.nations[nation.index()].name));
    }
    if let Some(at) = b.position {
        text += &format!(", {}", position_text(at));
    }
    if let Some(age) = b.age {
        text += &format!(", {age} ans au plus");
    }
    text
}

/// The scouts of a manager, whom they follow and what they have seen.
pub fn scout_lines(w: &World, manager: usize, club: ClubId) -> Vec<String> {
    let (m, now, judge) = (
        &w.managers[manager],
        means(w, manager, club),
        Judge::new(w, Some(club)),
    );
    let level = |(low, high): (i32, i32)| format!("{} à {}", level_text(low), level_text(high));
    let player = |p: PersonId| {
        let (of, seen) = (&w.persons[p.index()], judge.of(p));
        format!(
            "  {} ({}, {} ans, {}) : niveau {}, potentiel {}, connu à {} %",
            person_name(w, p),
            position_text(of.best_position()),
            of.birth.age_on(w.meta.today),
            (w.club_on(p, w.meta.today)).map_or("sans club", |c| club_name(w, c)),
            level(seen.range()),
            level(seen.hopes()),
            seen.known / 10
        )
    };
    let mut lines = vec![format!(
        "{} : {} recruteurs, dont {} en mission ; {} joueurs suivis sur {} possibles",
        club_name(w, club),
        now.scouts,
        now.away,
        m.followed.len(),
        now.places
    )];
    let mut away = 0;
    for s in &m.missions {
        let when = match s.back {
            Some(day) => format!("rentré le {}", short(day)),
            None => {
                away += 1;
                format!("mission {away}, encore {} semaines de matchs", s.left)
            }
        };
        let best = s
            .best
            .map(|p| format!(", le mieux noté : {}", person_name(w, p)));
        lines.push(format!(
            "  {} : {when}, joueurs vus : {}{}",
            brief_text(w, &s.brief),
            s.found,
            best.unwrap_or_default()
        ));
    }
    lines.push("Joueurs suivis :".into());
    lines.extend(m.followed.iter().map(|p| player(*p)));
    if m.followed.is_empty() {
        lines.push("  personne".into());
    }
    let mut latest: Vec<_> = m.reports.iter().collect();
    latest.sort_by_key(|r| std::cmp::Reverse((r.on, r.learnt, r.person)));
    lines.push(format!("Derniers rapports, sur {} :", latest.len()));
    lines.extend(latest.iter().take(20).map(|r| player(r.person)));
    lines
}

pub fn reaction_lines(w: &World, intent: Intent, reaction: Reaction) -> Vec<String> {
    let name = |p: PersonId| person_name(w, p);
    let line = match (intent, reaction) {
        (Intent::Talk { player, say }, Reaction::Heard(Heard { worked, odds, by })) => format!(
            "{} {} {} ({} ; {odds} % de chances)",
            name(player),
            if worked {
                "accueille bien"
            } else {
                "prend mal"
            },
            say_text(say),
            signed(by.into())
        ),
        (_, Reaction::Meeting(m)) => format!(
            "{} joueurs convaincus sur {}, soutien du vestiaire {} → {}",
            m.convinced, m.of, m.support[0], m.support[1]
        ),
        (Intent::SetAside(p), Reaction::SetAside { upset }) => format!(
            "{} s'entraîne à l'écart et ne jouera plus ; {upset} coéquipiers le prennent mal",
            name(p)
        ),
        (Intent::TakeBack(p), _) => format!("{} retrouve le groupe", name(p)),
        (_, Reaction::Echo(echo)) => echo_text(w, echo),
        (Intent::Ask(Demand::Time), _) => {
            "la direction accepte de vous laisser travailler en paix".into()
        }
        (Intent::Ask(what), Reaction::Granted(amount)) => format!(
            "la direction accepte : {} de plus {}",
            money(amount),
            match what {
                Demand::Transfers => "pour les transferts",
                _ => "par semaine pour les salaires",
            }
        ),
        (Intent::Offer(offer), Reaction::Signed(day)) => {
            format!(
                "accord conclu : {} arrive le {}",
                name(offer.person),
                short(day)
            )
        }
        (Intent::Offer(offer), Reaction::Sent(day)) => format!(
            "{} est d'accord ; son entraîneur a jusqu'au {} pour répondre",
            name(offer.person),
            short(day)
        ),
        (Intent::Reply { club, .. }, Reaction::Passed) => {
            format!("votre prix est transmis à {}", club_name(w, club))
        }
        (_, Reaction::Failed(end)) => end_text(end),
        (Intent::Extend { player, .. }, Reaction::Extended(day)) => {
            format!("{} prolonge jusqu'au {}", name(player), short(day))
        }
        (Intent::Release(player), Reaction::Freed(cost)) => format!(
            "{} est libre demain ; indemnité de rupture : {}",
            name(player),
            money(cost)
        ),
        (Intent::Reply { club, player, .. }, Reaction::Sold) => {
            format!("{} part demain pour {}", name(player), club_name(w, club))
        }
        (Intent::Reply { club, .. }, Reaction::Withdrawn(barrier)) => {
            format!("{} retire son offre : {barrier}", club_name(w, club))
        }
        (Intent::Follow(p), _) => {
            format!(
                "un recruteur ira voir {} chaque semaine, s'il joue",
                name(p)
            )
        }
        (Intent::Unfollow(p), _) => format!("{} n'est plus suivi", name(p)),
        (Intent::Scout(brief), _) => format!(
            "un recruteur part {} semaines de matchs : {}",
            brief.weeks,
            brief_text(w, &brief)
        ),
        (Intent::Recall(_), _) => "votre recruteur rentre".into(),
        (_, Reaction::Resigned) => "vous démissionnez".into(),
        _ => "c'est noté".into(),
    };
    vec![line]
}

pub fn echo_text(w: &World, echo: Echo) -> String {
    let name = echo.player.map(|(p, by)| (person_name(w, p), by));
    let mut parts = vec![
        (echo.squad.into(), "effectif"),
        (echo.board.into(), "direction"),
        (echo.fans.into(), "supporters"),
    ];
    if let Some((name, by)) = &name {
        parts.push(((*by).into(), name));
    }
    format!("effet de la réponse : {}", reasons_text(&parts))
}

/// The reasons that count, the strongest first: "temps de jeu −8, salaire +2".
pub fn reasons_text(reasons: &[(i32, &str)]) -> String {
    let mut told: Vec<&(i32, &str)> = reasons.iter().filter(|(by, _)| *by != 0).collect();
    told.sort_by_key(|(by, _)| std::cmp::Reverse(by.abs()));
    let parts: Vec<String> = (told.iter())
        .map(|(by, what)| format!("{what} {}", signed(*by)))
        .collect();
    if parts.is_empty() {
        return "rien à signaler".into();
    }
    parts.join(", ")
}

pub fn mood_reasons(m: &Mind) -> [(i32, &'static str); 6] {
    [
        (m.mood.playing_time, "temps de jeu"),
        (m.mood.results, "résultats"),
        (m.mood.wage, "salaire"),
        (m.mood.level, "niveau du club"),
        (m.mood.coach, "entraîneur"),
        (m.mood.events, "événements récents"),
    ]
}

pub fn trust_reasons(m: &Mind) -> [(i32, &'static str); 5] {
    [
        (m.trust.coach, "compétence"),
        (m.trust.results, "résultats"),
        (m.trust.playing_time, "temps de jeu"),
        (m.trust.leaders, "avis des cadres"),
        (m.trust.events, "événements récents"),
    ]
}

pub fn cause_text(cause: Cause) -> &'static str {
    match cause {
        Cause::Praise => "félicité",
        Cause::Criticism => "critiqué",
        Cause::Comfort => "rassuré",
        Cause::Press => "cité devant la presse",
        Cause::PromiseMade => "a reçu une promesse",
        Cause::PromiseKept => "promesse tenue",
        Cause::PromiseBroken => "promesse rompue",
        Cause::SetAside => "mis à l'écart",
        Cause::TakenBack => "réintégré",
        Cause::Friend => "un proche a été écarté",
        Cause::WantsAway => "veut partir",
        Cause::Blocked => "retenu alors qu'un meilleur club le voulait",
    }
}

pub fn pledge_text(pledge: Pledge) -> String {
    match pledge {
        Pledge::PlayingTime { share, played, of } => {
            let so_far = match of {
                0 => String::new(),
                _ => format!(
                    ", {} % pour l'instant",
                    u32::from(played) * 100 / u32::from(of)
                ),
            };
            format!("{share} % du temps de jeu{so_far}")
        }
        Pledge::Leave => "un départ".into(),
    }
}

/// What lasts: set aside, wants to leave, and the promises that run.
pub fn standing_text(w: &World, person: PersonId) -> String {
    let lasting = (w.episodes_of(person).iter())
        .filter(|e| e.cause.lasts())
        .map(|e| cause_text(e.cause).to_owned());
    let promised = (w.promises_of(person).iter()).map(|p| {
        format!(
            "promis avant le {} : {}",
            short(p.until),
            pledge_text(p.pledge)
        )
    });
    lasting.chain(promised).map(|t| format!(" ; {t}")).collect()
}

/// The mind of a player, for his own page.
pub fn mind_lines(w: &World, person: PersonId) -> Vec<String> {
    let Some(m) = mind(w, person) else {
        return Vec::new();
    };
    let p = &w.persons[person.index()];
    let mut lines = vec![
        format!(
            "Moral : {} sur 100, tend vers {} ({}){}",
            p.mood,
            m.mood_target,
            reasons_text(&mood_reasons(&m)),
            standing_text(w, person)
        ),
        format!(
            "  confiance envers l'entraîneur : {}, tend vers {} ({})",
            p.trust,
            m.trust_target,
            reasons_text(&trust_reasons(&m))
        ),
    ];
    lines.extend(recent_text(w, person).map(|text| format!("  {text}")));
    lines
}

/// The last things that touched him, the latest first.
pub(crate) fn recent_text(w: &World, person: PersonId) -> Option<String> {
    let mut recent: Vec<_> = (w.episodes_of(person).iter())
        .filter(|e| !e.cause.lasts())
        .collect();
    recent.sort_by_key(|e| std::cmp::Reverse(e.on));
    let told: Vec<String> = (recent.iter().take(4))
        .map(|e| {
            format!(
                "{} le {} ({})",
                cause_text(e.cause),
                short(e.on),
                signed(e.by.into())
            )
        })
        .collect();
    (!told.is_empty()).then(|| format!("récemment : {}", told.join(", ")))
}

pub fn climate_text(climate: Climate) -> &'static str {
    match climate {
        Climate::Lost => "perdu",
        Climate::Split => "divisé",
        Climate::Fair => "correct",
        Climate::United => "uni",
    }
}

/// Who coaches a club, since when, and the formation its squad is built for.
pub fn coach_text(w: &World, club: ClubId) -> String {
    let who = match w.head_coach(club, w.meta.today) {
        Some((person, contract)) => {
            let start = short(w.contracts[contract.index()].start);
            format!("{}, en poste depuis le {start}", person_name(w, person))
        }
        None => "aucun, un adjoint assure l'intérim".into(),
    };
    let system = &w.rules.tactics.formations[w.system_of(club, w.meta.today)];
    format!("{who}, système {}", system.name)
}

/// The dressing room, the most listened to first.
pub fn room_lines(w: &World, club: ClubId) -> Vec<String> {
    let room = dressing_room(w, club);
    let names: Vec<String> = room
        .minds
        .iter()
        .map(|m| person_name(w, m.person))
        .collect();
    let width = names.iter().map(|n| n.chars().count()).max().unwrap_or(0);
    let mut lines = vec![
        format!(
            "{} — vestiaire {} au {}, soutien à l'entraîneur {} sur 100",
            club_name(w, club),
            climate_text(room.climate),
            w.meta.today,
            room.support
        ),
        format!("  entraîneur : {}", coach_text(w, club)),
        format!(
            "  {:<width$}  influence  confiance  moral  joue  attend  ce qui joue sur son moral",
            ""
        ),
    ];
    for (m, name) in room.minds.iter().zip(&names) {
        let p = &w.persons[m.person.index()];
        lines.push(format!(
            "  {name:<width$}  {:>8}{}  {:>9}  {:>5}  {:>3}%  {:>5}%  {}{}",
            m.influence,
            if m.leader { "*" } else { " " },
            p.trust,
            p.mood,
            m.share,
            m.expected,
            reasons_text(&mood_reasons(m)),
            standing_text(w, m.person)
        ));
    }
    lines.push("  * cadre du vestiaire ; joue et attend : part des minutes de l'équipe".into());
    lines
}

pub fn marks_text(marks: &BoardMarks) -> String {
    let named = [
        "résultats",
        "classement",
        "vestiaire",
        "supporters",
        "argent",
        "crédit",
    ];
    let reasons: Vec<(i32, &str)> = marks.all().into_iter().map(i32::from).zip(named).collect();
    reasons_text(&reasons)
}

pub fn exit_text(exit: Exit) -> &'static str {
    match exit {
        Exit::Sacked => "renvoyé",
        Exit::Poached => "parti dans un autre club",
        Exit::Expired => "contrat non prolongé",
        Exit::Retired => "a pris sa retraite",
        Exit::Resigned => "a démissionné",
    }
}

/// What the board thinks of the coach, and those who left in the last twelve months.
pub fn board_lines(w: &World, club: ClubId) -> Vec<String> {
    let view = board_view(w, club);
    let mut lines = vec![
        format!("{} — direction au {}", club_name(w, club), w.meta.today),
        format!("  entraîneur : {}", coach_text(w, club)),
        format!(
            "  confiance {} sur 100 ({}), ultimatum au-dessous de {}, renvoi au-dessous de {}",
            view.confidence,
            marks_text(&view.marks),
            view.limit,
            w.rules.life.board.sack
        ),
    ];
    let mut goal = format!("  objectif : place {}", view.goal);
    if let Some(s) = view.standing.filter(|s| s.played > 0) {
        goal += &format!(
            ", place {} sur {} après {} matchs sur {}",
            s.rank, s.clubs, s.played, s.total
        );
    }
    lines.push(goal);
    if let Some(n) = view.notice {
        lines.push(format!(
            "  ultimatum du {} : {} points pris sur {} demandés, matchs restants : {}",
            n.on, n.won, n.wanted, n.left
        ));
    }
    let gone: Vec<_> = w.departures.iter().filter(|d| d.club == club).collect();
    if !gone.is_empty() {
        lines.push("  départs des douze derniers mois".into());
    }
    for d in gone {
        lines.push(format!(
            "    {} : {} {}, confiance {} ({})",
            d.on,
            person_name(w, d.person),
            exit_text(d.exit),
            d.marks.confidence(),
            marks_text(&d.marks)
        ));
        if let Some(n) = d.next {
            let why = [
                (n.skill, "compétence"),
                (n.fame, "réputation"),
                (n.home, "connaît le pays"),
                (n.free, "libre"),
                (n.talk, "entretien"),
            ]
            .map(|(by, what)| (i32::from(by), what));
            lines.push(format!(
                "      remplacé le {} par {} ({})",
                short(n.on),
                person_name(w, n.person),
                reasons_text(&why)
            ));
        }
    }
    lines
}

/// A question as it is asked: names and score in their place.
pub fn question_text(w: &World, press: &Conference, q: &Question, club: ClubId) -> String {
    let text = &w.rules.press.topic(q.context).questions[usize::from(q.number)];
    let about = q.about.map_or(String::new(), |p| person_name(w, p));
    let (mut other, mut score) = (String::new(), String::new());
    if let Some(f) = press.fixture.map(|f| &w.fixtures[f.index()]) {
        let home = w.teams[f.home.index()].club() == club;
        other = team_name(w, if home { f.away } else { f.home });
        score = f.score.as_ref().map_or(String::new(), score_text);
    }
    text.replace("{joueur}", &about)
        .replace("{adversaire}", &other)
        .replace("{score}", &score)
        .replace("{club}", club_name(w, club))
}

/// The last conference of a human who coaches `club`, none before the first one.
pub fn press_lines(w: &World, manager: usize, club: ClubId) -> Option<Vec<String>> {
    let press = w.managers[manager].press.as_ref()?;
    let mut lines = vec![match press.fixture.map(|f| &w.fixtures[f.index()]) {
        Some(f) => format!(
            "Conférence de presse après {} {} {} ({})",
            team_name(w, f.home),
            f.score.as_ref().map_or(String::new(), score_text),
            team_name(w, f.away),
            f.date
        ),
        None => "Conférence de presse d'arrivée".into(),
    }];
    for (q, i) in press.questions.iter().flatten().zip(1..) {
        lines.push(format!("  {i}. « {} »", question_text(w, press, q, club)));
        let replies = &w.rules.press.topic(q.context).replies;
        for (reply, n) in replies.iter().zip(1..) {
            match q.answer {
                Some(a) if a + 1 == n => lines.push(format!("     réponse : {}", reply.text)),
                Some(_) => {}
                None => lines.push(format!("     {n}) {}", reply.text)),
            }
        }
    }
    Some(lines)
}

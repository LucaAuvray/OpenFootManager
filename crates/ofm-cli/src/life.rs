//! The human coach: the club he takes, what its dressing room and its board think, and what he says
//! and asks.

use std::error::Error;
use std::path::{Path, PathBuf};

use ofm_sim::{
    Climate, Demand, Echo, Heard, Intent, Mind, Reaction, Refusal, Say, Simulation, Tell,
    board_view, dressing_room, mind,
};
use ofm_world::{
    BoardMarks, Cause, ClubId, Conference, Exit, PersonId, Pledge, Question, World, load, save,
};

use crate::market::{club_name, money};
use crate::matches::person_name;
use crate::person::find_player;
use crate::{Options, file_and_options, find_club, find_labelled, score_text, signed, team_name};

/// A club by its name, and its nation when several share it.
type Club = (String, Option<String>);

#[derive(Debug, PartialEq, Eq)]
pub enum Order {
    TakeCharge(Club, Option<String>),
    /// His own club when absent.
    Room(Option<Club>),
    Board(Option<Club>),
    Talk(String, Say),
    Gather(Tell),
    SetAside(String),
    TakeBack(String),
    /// Reads the questions, or answers one: both numbers from 1.
    Press(Option<(u8, u8)>),
    Ask(Demand),
    Resign,
}

const SAY: [(&str, Say); 5] = [
    ("feliciter", Say::Praise),
    ("critiquer", Say::Criticise),
    ("rassurer", Say::Reassure),
    ("promettre-du-temps", Say::PromiseTime),
    ("promettre-un-depart", Say::PromiseExit),
];
const TELL: [(&str, Tell); 3] = [
    ("calme", Tell::Calm),
    ("encourager", Tell::Encourage),
    ("exiger", Tell::Demand),
];
const ASK: [(&str, Demand); 3] = [
    ("transferts", Demand::Transfers),
    ("salaires", Demand::Wages),
    ("temps", Demand::Time),
];

/// The one value among `known` an option may take.
fn one_of<T: Copy>(option: &str, value: &str, known: &[(&str, T)]) -> Result<T, String> {
    let found = known.iter().find(|(name, _)| *name == value);
    found.map(|(_, v)| *v).ok_or_else(|| {
        let names: Vec<&str> = known.iter().map(|(name, _)| *name).collect();
        format!("{option} : {} attendu, pas « {value} »", names.join(", "))
    })
}

/// The values of the options `names`, in this order; no other is allowed.
fn values<const N: usize>(
    command: &str,
    options: &Options,
    names: [&str; N],
) -> Result<[Option<String>; N], String> {
    let mut found = [const { None }; N];
    for (option, value) in options {
        let at = (names.iter().position(|n| n == option))
            .ok_or_else(|| format!("{command} : option inconnue : {option}"))?;
        found[at] = Some((*value).to_owned());
    }
    Ok(found)
}

/// `None` when the command is not about a human coach.
pub fn parse(command: &str, rest: &[String]) -> Option<Result<(PathBuf, Order), String>> {
    let known = [
        "diriger",
        "vestiaire",
        "direction",
        "parler",
        "reunion",
        "ecarter",
        "reintegrer",
        "presse",
        "demander",
        "demissionner",
    ];
    known.contains(&command).then(|| order(command, rest))
}

fn order(command: &str, rest: &[String]) -> Result<(PathBuf, Order), String> {
    let (path, options) = file_and_options(command, rest)?;
    let need = |value: Option<String>, what: &str| {
        value.ok_or_else(|| format!("{command} : {what} attendu"))
    };
    let order = match command {
        "diriger" => {
            let [club, nation, name] = values(command, &options, ["--club", "--nation", "--nom"])?;
            Order::TakeCharge((need(club, "--club <nom>")?, nation), name)
        }
        "vestiaire" | "direction" => {
            let of = match values(command, &options, ["--club", "--nation"])? {
                [None, None] => None,
                [club, nation] => Some((need(club, "--club <nom>")?, nation)),
            };
            match command {
                "vestiaire" => Order::Room(of),
                _ => Order::Board(of),
            }
        }
        "parler" => {
            let [player, say] = values(command, &options, ["--joueur", "--dire"])?;
            let player = need(player, "--joueur <nom>")?;
            Order::Talk(
                player,
                one_of("--dire", &need(say, "--dire <parole>")?, &SAY)?,
            )
        }
        "reunion" => {
            let [tone] = values(command, &options, ["--ton"])?;
            Order::Gather(one_of("--ton", &need(tone, "--ton <ton>")?, &TELL)?)
        }
        "ecarter" | "reintegrer" => {
            let [player] = values(command, &options, ["--joueur"])?;
            let player = need(player, "--joueur <nom>")?;
            match command {
                "ecarter" => Order::SetAside(player),
                _ => Order::TakeBack(player),
            }
        }
        "presse" => match values(command, &options, ["--question", "--reponse"])? {
            [None, None] => Order::Press(None),
            [question, reply] => {
                let number = |value: Option<String>, option: &str| {
                    let value = need(value, &format!("{option} <numéro>"))?;
                    (value.parse::<u8>().ok().filter(|&n| n > 0))
                        .ok_or_else(|| format!("{option} : numéro attendu, pas « {value} »"))
                };
                let question = number(question, "--question")?;
                Order::Press(Some((question, number(reply, "--reponse")?)))
            }
        },
        "demander" => {
            let [what] = values(command, &options, ["--objet"])?;
            Order::Ask(one_of("--objet", &need(what, "--objet <objet>")?, &ASK)?)
        }
        _ => {
            values(command, &options, [])?;
            Order::Resign
        }
    };
    Ok((path, order))
}

/// The human of this game: the command line plays one.
const HUMAN: usize = 0;

/// The club he coaches, from tomorrow at the latest.
fn own_club(w: &World) -> Option<ClubId> {
    let person = w.managers.get(HUMAN)?.person;
    let last = *w.contracts_of_person(person).last()?;
    (w.contracts[last.index()].end >= w.meta.today).then(|| w.club_of(last))
}

fn named_or_own(w: &World, club: Option<&Club>) -> Result<ClubId, String> {
    match club {
        Some((club, nation)) => find_club(w, club, nation.as_deref()),
        None => own_club(w).ok_or_else(|| {
            "vous ne dirigez aucun club : --club <nom> attendu, ou ofm diriger".into()
        }),
    }
}

pub fn run(path: &Path, order: &Order) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let lines = match order {
        Order::Room(club) => room_lines(&w, named_or_own(&w, club.as_ref())?),
        Order::Board(club) => board_lines(&w, named_or_own(&w, club.as_ref())?),
        Order::Press(None) => press_lines(&w)?,
        order => {
            let mut sim = Simulation::new(w);
            let lines = act(&mut sim, order)?;
            save(sim.world(), path)?;
            lines
        }
    };
    lines.iter().for_each(|line| println!("{line}"));
    Ok(())
}

/// Carries out an order that changes the world.
fn act(sim: &mut Simulation, order: &Order) -> Result<Vec<String>, String> {
    let player = |sim: &Simulation, name: &str| {
        let w = sim.world();
        let club = own_club(w).ok_or_else(|| Refusal::NoClub.to_string())?;
        find_own(w, name, club)
    };
    let intent = match order {
        Order::TakeCharge((club, nation), name) => {
            return take_charge(sim, club, nation.as_deref(), name.as_deref());
        }
        Order::Talk(name, say) => Intent::Talk {
            player: player(sim, name)?,
            say: *say,
        },
        Order::Gather(tell) => Intent::Gather(*tell),
        Order::SetAside(name) => Intent::SetAside(player(sim, name)?),
        Order::TakeBack(name) => Intent::TakeBack(player(sim, name)?),
        Order::Press(Some((question, reply))) => Intent::Answer {
            question: question - 1,
            reply: reply - 1,
        },
        Order::Ask(demand) => Intent::Ask(*demand),
        Order::Resign => Intent::Resign,
        Order::Room(_) | Order::Board(_) | Order::Press(None) => unreachable!("only read"),
    };
    match sim.submit(HUMAN, intent) {
        Ok(reaction) => Ok(reaction_lines(sim.world(), intent, reaction)),
        Err(Refusal::NoClub) if own_club(sim.world()).is_some() => {
            Err("vous prenez vos fonctions demain : ofm simuler <fichier> --jours 1".into())
        }
        Err(refusal) => Err(refusal.to_string()),
    }
}

/// A player of the squad, borrowed ones included.
fn find_own(w: &World, name: &str, club: ClubId) -> Result<PersonId, String> {
    let squad = w.squad_at(w.senior_team(club), w.meta.today);
    let players = squad
        .filter(|p| w.persons[p.index()].is_player())
        .map(|p| (p, person_name(w, p), person_name(w, p)));
    // a player of the academy or on loan is found too, to be refused with the reason
    find_labelled(players, name).or_else(|e| find_player(w, name, Some(club), None).map_err(|_| e))
}

fn take_charge(
    sim: &mut Simulation,
    club: &str,
    nation: Option<&str>,
    name: Option<&str>,
) -> Result<Vec<String>, String> {
    let w = sim.world();
    let club = find_club(w, club, nation)?;
    if own_club(w) == Some(club) {
        return Err(format!("vous dirigez déjà {}", club_name(w, club)));
    }
    let known = (!w.managers.is_empty()).then_some(HUMAN);
    let name = match (known, name) {
        (Some(_), Some(_)) => return Err("--nom : votre entraîneur a déjà un nom".into()),
        (Some(_), None) => "",
        (None, Some(name)) if !name.trim().is_empty() => name.trim(),
        (None, _) => return Err("diriger : --nom <prénom nom> attendu la première fois".into()),
    };
    let (first, last) = name.split_once(' ').unwrap_or(("", name));
    let manager =
        (sim.take_charge(club, (first, last.trim()), known)).map_err(|e| e.to_string())?;
    let w = sim.world();
    let view = board_view(w, club);
    let who = person_name(w, w.managers[manager].person);
    Ok(vec![
        format!(
            "{} prend {} à partir de demain",
            who.trim(),
            club_name(w, club)
        ),
        format!(
            "  la direction attend la place {} du championnat",
            view.goal
        ),
        "  à suivre : ofm vestiaire, ofm direction, ofm presse".into(),
    ])
}

fn say_text(say: Say) -> &'static str {
    match say {
        Say::Praise => "vos félicitations",
        Say::Criticise => "vos critiques",
        Say::Reassure => "vos paroles rassurantes",
        Say::PromiseTime => "votre promesse de temps de jeu",
        Say::PromiseExit => "votre promesse d'un départ",
    }
}

fn reaction_lines(w: &World, intent: Intent, reaction: Reaction) -> Vec<String> {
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
        (_, Reaction::Noted) => "c'est noté".into(),
        _ => "vous démissionnez".into(),
    };
    vec![line]
}

fn echo_text(w: &World, echo: Echo) -> String {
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
fn reasons_text(reasons: &[(i32, &str)]) -> String {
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

fn mood_reasons(m: &Mind) -> [(i32, &'static str); 6] {
    [
        (m.mood.playing_time, "temps de jeu"),
        (m.mood.results, "résultats"),
        (m.mood.wage, "salaire"),
        (m.mood.level, "niveau du club"),
        (m.mood.coach, "entraîneur"),
        (m.mood.events, "événements récents"),
    ]
}

fn trust_reasons(m: &Mind) -> [(i32, &'static str); 5] {
    [
        (m.trust.coach, "compétence"),
        (m.trust.results, "résultats"),
        (m.trust.playing_time, "temps de jeu"),
        (m.trust.leaders, "avis des cadres"),
        (m.trust.events, "événements récents"),
    ]
}

fn cause_text(cause: Cause) -> &'static str {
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

fn pledge_text(pledge: Pledge) -> String {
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
fn standing_text(w: &World, person: PersonId) -> String {
    let lasting = (w.episodes_of(person).iter())
        .filter(|e| e.cause.lasts())
        .map(|e| cause_text(e.cause).to_owned());
    let promised = (w.promises_of(person).iter())
        .map(|p| format!("promis avant le {} : {}", p.until, pledge_text(p.pledge)));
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
    let mut recent: Vec<_> = (w.episodes_of(person).iter())
        .filter(|e| !e.cause.lasts())
        .collect();
    recent.sort_by_key(|e| std::cmp::Reverse(e.on));
    if !recent.is_empty() {
        let told: Vec<String> = (recent.iter().take(4))
            .map(|e| {
                format!(
                    "{} le {} ({})",
                    cause_text(e.cause),
                    e.on,
                    signed(e.by.into())
                )
            })
            .collect();
        lines.push(format!("  récemment : {}", told.join(", ")));
    }
    lines
}

fn climate_text(climate: Climate) -> &'static str {
    match climate {
        Climate::Lost => "perdu",
        Climate::Split => "divisé",
        Climate::Fair => "correct",
        Climate::United => "uni",
    }
}

fn coach_text(w: &World, club: ClubId) -> String {
    match w.head_coach(club, w.meta.today) {
        Some((person, contract)) => {
            let start = w.contracts[contract.index()].start;
            format!("{}, en poste depuis le {start}", person_name(w, person))
        }
        None => "aucun, un adjoint assure l'intérim".into(),
    }
}

/// The dressing room, the most listened to first.
fn room_lines(w: &World, club: ClubId) -> Vec<String> {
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

fn marks_text(marks: &BoardMarks) -> String {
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

fn exit_text(exit: Exit) -> &'static str {
    match exit {
        Exit::Sacked => "renvoyé",
        Exit::Poached => "parti dans un autre club",
        Exit::Expired => "contrat non prolongé",
        Exit::Retired => "a pris sa retraite",
        Exit::Resigned => "a démissionné",
    }
}

/// What the board thinks of the coach, and those who left in the last twelve months.
fn board_lines(w: &World, club: ClubId) -> Vec<String> {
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
                n.on,
                person_name(w, n.person),
                reasons_text(&why)
            ));
        }
    }
    lines
}

/// A question as it is asked: names and score in their place.
fn question_text(w: &World, press: &Conference, q: &Question, club: ClubId) -> String {
    let text = &w.rules.press.topic(q.context).questions[usize::from(q.number)];
    let about = q.about.map_or(String::new(), |p| person_name(w, p));
    let (mut other, mut score) = (String::new(), String::new());
    if let Some(f) = press.fixture.map(|f| &w.fixtures[f.index()]) {
        let home = w.teams[f.home.index()].club == club;
        other = team_name(w, if home { f.away } else { f.home });
        score = f.score.as_ref().map_or(String::new(), score_text);
    }
    text.replace("{joueur}", &about)
        .replace("{adversaire}", &other)
        .replace("{score}", &score)
        .replace("{club}", club_name(w, club))
}

fn press_lines(w: &World) -> Result<Vec<String>, String> {
    let club = named_or_own(w, None)?;
    let press = (w.managers[HUMAN].press.as_ref()).ok_or("aucune conférence de presse")?;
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
    lines.push("  répondre : ofm presse <fichier> --question <n> --reponse <n>".into());
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::rules;
    use ofm_core::Date;
    use ofm_sim::new_game;
    use ofm_world::{GenParams, WorldSize};

    fn read(line: &str) -> Result<Order, String> {
        let words: Vec<String> = line.split_whitespace().map(String::from).collect();
        let (path, order) = parse(&words[0], &words[1..]).expect("a known command")?;
        assert_eq!(path, PathBuf::from("m.ofm"));
        Ok(order)
    }

    #[test]
    fn orders_are_read() {
        let orsk = || ("Orsk".to_owned(), None);
        for (line, order) in [
            (
                "diriger m.ofm --nom Ada --club Orsk",
                Order::TakeCharge(orsk(), Some("Ada".into())),
            ),
            ("vestiaire m.ofm", Order::Room(None)),
            ("direction m.ofm --club Orsk", Order::Board(Some(orsk()))),
            (
                "parler m.ofm --joueur Ada --dire critiquer",
                Order::Talk("Ada".into(), Say::Criticise),
            ),
            ("reunion m.ofm --ton exiger", Order::Gather(Tell::Demand)),
            ("ecarter m.ofm --joueur Ada", Order::SetAside("Ada".into())),
            (
                "reintegrer m.ofm --joueur Ada",
                Order::TakeBack("Ada".into()),
            ),
            ("presse m.ofm", Order::Press(None)),
            (
                "presse m.ofm --reponse 2 --question 1",
                Order::Press(Some((1, 2))),
            ),
            ("demander m.ofm --objet temps", Order::Ask(Demand::Time)),
            ("demissionner m.ofm", Order::Resign),
        ] {
            assert_eq!(read(line), Ok(order), "{line}");
        }
        for (line, problem) in [
            ("diriger m.ofm", "--club"),
            ("vestiaire m.ofm --nation Nivare", "--club"),
            ("parler m.ofm --joueur Ada", "--dire"),
            ("parler m.ofm --joueur Ada --dire crier", "feliciter"),
            ("reunion m.ofm --ton", "valeur manquante"),
            ("presse m.ofm --question 1", "--reponse"),
            ("presse m.ofm --question 0 --reponse 1", "numéro"),
            ("demissionner m.ofm --club Orsk", "option inconnue"),
        ] {
            let error = read(line).expect_err(line);
            assert!(error.contains(problem), "{line} : {error}");
        }
        assert!(parse("vendre", &[]).is_none());
    }

    #[test]
    fn a_human_coach_reads_speaks_and_is_answered() {
        let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
        sim.advance_until(Date::from_ymd(2026, 9, 10).unwrap());
        let says = |lines: &[String], text: &str| {
            assert!(
                lines.iter().any(|l| l.contains(text)),
                "{text} :\n{}",
                lines.join("\n")
            );
        };
        let club = ClubId(3);
        let name = club_name(sim.world(), club).to_owned();
        let charge =
            |who: Option<&str>| Order::TakeCharge((name.clone(), None), who.map(Into::into));
        assert!(
            act(&mut sim, &Order::Resign)
                .unwrap_err()
                .contains("sans club")
        );
        assert!(act(&mut sim, &charge(None)).unwrap_err().contains("--nom"));
        says(
            &act(&mut sim, &charge(Some("Ada Lune"))).unwrap(),
            "Ada Lune prend",
        );
        assert!(act(&mut sim, &charge(None)).unwrap_err().contains("déjà"));
        says(&press_lines(sim.world()).unwrap(), "d'arrivée");
        let calm = Order::Gather(Tell::Calm);
        assert!(act(&mut sim, &calm).unwrap_err().contains("demain"));

        sim.advance_day();
        says(&act(&mut sim, &calm).unwrap(), "convaincus sur");
        assert!(act(&mut sim, &calm).unwrap_err().contains("trop tôt"));
        let captain = dressing_room(sim.world(), club).minds[0].person;
        let who = person_name(sim.world(), captain);
        let promise = Order::Talk(who.clone(), Say::PromiseTime);
        says(
            &act(&mut sim, &promise).unwrap(),
            "promesse de temps de jeu",
        );
        says(
            &act(&mut sim, &Order::SetAside(who.clone())).unwrap(),
            "à l'écart",
        );
        let own = mind_lines(sim.world(), captain);
        for text in [
            "Moral : ",
            "confiance envers",
            "promis avant le",
            "mis à l'écart",
        ] {
            says(&own, text);
        }
        says(&room_lines(sim.world(), club), &who);
        says(&act(&mut sim, &Order::TakeBack(who)).unwrap(), "retrouve");
        let ask = act(&mut sim, &Order::Ask(Demand::Time));
        assert!(ask.unwrap_or_else(|e| vec![e])[0].contains("la direction"));

        // a match, a conference: no name is left to fill in
        let today = sim.world().meta.today;
        sim.advance_until(today.add_days(40));
        let press = press_lines(sim.world()).unwrap();
        says(&press, "après");
        assert!(press.iter().all(|l| !l.contains('{')), "{press:?}");
        let answer = Order::Press(Some((1, 1)));
        says(&act(&mut sim, &answer).unwrap(), "effet de la réponse");
        says(&press_lines(sim.world()).unwrap(), "réponse : ");
        let board = board_lines(sim.world(), club);
        for text in ["confiance", "objectif : place", "renvoyé", "Ada Lune"] {
            says(&board, text);
        }
        says(&act(&mut sim, &Order::Resign).unwrap(), "démissionnez");
        sim.advance_day();
        assert!(press_lines(sim.world()).is_err());
        says(&board_lines(sim.world(), club), "a démissionné");
        assert_eq!(sim.world().validate(), Ok(()));
    }
}

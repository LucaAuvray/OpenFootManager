//! The human coach: the club he takes, what its dressing room and its board think, and what he says
//! and asks.

use std::error::Error;
use std::path::{Path, PathBuf};

use ofm_rules::Position;
use ofm_sim::{Demand, Intent, Refusal, Say, Simulation, Tell, board_view};
use ofm_view::life::{board_lines, own_club, press_lines, reaction_lines, room_lines, scout_lines};
use ofm_view::market::club_name;
use ofm_view::matches::{person_name, position_text};
use ofm_view::person::find_player;
use ofm_view::{find_club, find_competition, find_labelled, find_nation};
use ofm_world::{Brief, ClubId, CompetitionKind, PersonId, World, load, save};

use crate::{Options, file_and_options};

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
    Scouts,
    /// A player, his club and his nation; false to stop.
    Follow(String, Option<String>, Option<String>, bool),
    Prospect {
        competition: String,
        position: Option<Position>,
        age: Option<u8>,
        weeks: u8,
    },
    /// From 1, as `recruteurs` numbers them.
    Recall(u8),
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

/// Weeks of a mission when none is said.
const WEEKS: u8 = 8;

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
        "recruteurs",
        "suivre",
        "delaisser",
        "prospecter",
        "rappeler",
        "demissionner",
    ];
    known.contains(&command).then(|| order(command, rest))
}

fn order(command: &str, rest: &[String]) -> Result<(PathBuf, Order), String> {
    let (path, options) = file_and_options(command, rest)?;
    let need = |value: Option<String>, what: &str| {
        value.ok_or_else(|| format!("{command} : {what} attendu"))
    };
    let number = |value: String, option: &str| {
        (value.parse::<u8>().ok().filter(|&n| n > 0))
            .ok_or_else(|| format!("{option} : numéro attendu, pas « {value} »"))
    };
    let order = match command {
        "recruteurs" => {
            values(command, &options, [])?;
            Order::Scouts
        }
        "suivre" | "delaisser" => {
            let [player, club, nation] =
                values(command, &options, ["--joueur", "--club", "--nation"])?;
            let player = need(player, "--joueur <nom>")?;
            Order::Follow(player, club, nation, command == "suivre")
        }
        "prospecter" => {
            let names = ["--competition", "--poste", "--age", "--semaines"];
            let [competition, position, age, weeks] = values(command, &options, names)?;
            let known = Position::ALL.map(|p| (position_text(p), p));
            Order::Prospect {
                competition: need(competition, "--competition <nom>")?,
                position: (position.map(|p| one_of("--poste", &p, &known))).transpose()?,
                age: age.map(|n| number(n, "--age")).transpose()?,
                weeks: weeks.map_or(Ok(WEEKS), |n| number(n, "--semaines"))?,
            }
        }
        "rappeler" => {
            let [mission] = values(command, &options, ["--mission"])?;
            Order::Recall(number(need(mission, "--mission <numéro>")?, "--mission")?)
        }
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
                let told = |value: Option<String>, option: &str| {
                    number(need(value, &format!("{option} <numéro>"))?, option)
                };
                let question = told(question, "--question")?;
                Order::Press(Some((question, told(reply, "--reponse")?)))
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

fn named_or_own(w: &World, club: Option<&Club>) -> Result<ClubId, String> {
    match club {
        Some((club, nation)) => find_club(w, club, nation.as_deref()),
        None => own_club(w, HUMAN).ok_or_else(|| {
            "vous ne dirigez aucun club : --club <nom> attendu, ou ofm diriger".into()
        }),
    }
}

pub fn run(path: &Path, order: &Order) -> Result<(), Box<dyn Error>> {
    let w = load(path)?;
    let lines = match order {
        Order::Room(club) => room_lines(&w, named_or_own(&w, club.as_ref())?),
        Order::Board(club) => board_lines(&w, named_or_own(&w, club.as_ref())?),
        Order::Press(None) => questions(&w)?,
        Order::Scouts => scout_lines(&w, HUMAN, named_or_own(&w, None)?),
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

fn questions(w: &World) -> Result<Vec<String>, String> {
    let club = named_or_own(w, None)?;
    let mut lines = press_lines(w, HUMAN, club).ok_or("aucune conférence de presse")?;
    lines.push("  répondre : ofm presse <fichier> --question <n> --reponse <n>".into());
    Ok(lines)
}

/// Carries out an order that changes the world.
fn act(sim: &mut Simulation, order: &Order) -> Result<Vec<String>, String> {
    let player = |sim: &Simulation, name: &str| {
        let w = sim.world();
        let club = own_club(w, HUMAN).ok_or_else(|| Refusal::NoClub.to_string())?;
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
        Order::Follow(name, club, nation, on) => {
            let w = sim.world();
            let nation = nation.as_deref();
            let club = (club.as_deref().map(|c| find_club(w, c, nation))).transpose()?;
            let nation = nation.map(|n| find_nation(w, n)).transpose()?;
            let person = find_player(w, name, club, nation)?;
            match on {
                true => Intent::Follow(person),
                false => Intent::Unfollow(person),
            }
        }
        Order::Prospect {
            competition,
            position,
            age,
            weeks,
        } => {
            use CompetitionKind::{Continental, Cup, League};
            let kinds = [League, Cup, Continental];
            Intent::Scout(Brief {
                competition: find_competition(sim.world(), Some(competition), &kinds)?,
                position: *position,
                age: *age,
                weeks: *weeks,
            })
        }
        Order::Recall(number) => Intent::Recall(number - 1),
        Order::Resign => Intent::Resign,
        Order::Room(_) | Order::Board(_) | Order::Press(None) | Order::Scouts => {
            unreachable!("only read")
        }
    };
    match sim.submit(HUMAN, intent) {
        Ok(reaction) => Ok(reaction_lines(sim.world(), intent, reaction)),
        Err(Refusal::NoClub) if own_club(sim.world(), HUMAN).is_some() => {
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
    if own_club(w, HUMAN) == Some(club) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::rules;
    use ofm_core::Date;
    use ofm_sim::{dressing_room, new_game};
    use ofm_view::life::mind_lines;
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
            ("recruteurs m.ofm", Order::Scouts),
            (
                "suivre m.ofm --joueur Ada --club Orsk",
                Order::Follow("Ada".into(), Some("Orsk".into()), None, true),
            ),
            (
                "delaisser m.ofm --joueur Ada --nation Nivare",
                Order::Follow("Ada".into(), None, Some("Nivare".into()), false),
            ),
            (
                "prospecter m.ofm --competition Coupe --poste BU --age 21 --semaines 4",
                Order::Prospect {
                    competition: "Coupe".into(),
                    position: Some(Position::Striker),
                    age: Some(21),
                    weeks: 4,
                },
            ),
            (
                "prospecter m.ofm --competition Coupe",
                Order::Prospect {
                    competition: "Coupe".into(),
                    position: None,
                    age: None,
                    weeks: 8,
                },
            ),
            ("rappeler m.ofm --mission 2", Order::Recall(2)),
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
            ("suivre m.ofm", "--joueur"),
            ("prospecter m.ofm --poste BU", "--competition"),
            ("prospecter m.ofm --competition a --poste avant", "GB, DC"),
            ("prospecter m.ofm --competition a --semaines 0", "numéro"),
            ("rappeler m.ofm --mission un", "numéro"),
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
        says(&questions(sim.world()).unwrap(), "d'arrivée");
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

        // his scouts: someone abroad is followed, a competition searched
        let far = sim.world().senior_team(ClubId(9));
        let plays = |p: &PersonId| sim.world().persons[p.index()].is_player();
        let far = (sim.world().squad_at(far, sim.world().meta.today)).find(plays);
        let who = person_name(sim.world(), far.unwrap());
        let club_of_his = club_name(sim.world(), ClubId(9)).to_owned();
        let nation = sim
            .world()
            .nation_of_team(sim.world().senior_team(ClubId(9)));
        let nation = ofm_view::name_of(sim.world(), sim.world().nations[nation.index()].name);
        let nation = nation.to_owned();
        let follow = |on| {
            Order::Follow(
                who.clone(),
                Some(club_of_his.clone()),
                Some(nation.clone()),
                on,
            )
        };
        says(&act(&mut sim, &follow(true)).unwrap(), "chaque semaine");
        assert!(act(&mut sim, &follow(true)).is_err());
        let league = sim
            .world()
            .competitions
            .iter()
            .find(|c| c.tier == 1)
            .unwrap();
        let prospect = Order::Prospect {
            competition: ofm_view::name_of(sim.world(), league.name).into(),
            position: Some(Position::Striker),
            age: None,
            weeks: 2,
        };
        says(&act(&mut sim, &prospect).unwrap(), "2 semaines de matchs");
        let scouts = |sim: &Simulation| scout_lines(sim.world(), HUMAN, club);
        says(&scouts(&sim), &who);
        says(&scouts(&sim), "mission 1, encore 2");
        assert!(act(&mut sim, &Order::Recall(2)).is_err());

        // a match, a conference: no name is left to fill in
        let today = sim.world().meta.today;
        sim.advance_until(today.add_days(40));
        says(&scouts(&sim), "rentré le");
        assert!(scouts(&sim).iter().any(|l| l.contains("(BU, ")));
        says(&act(&mut sim, &follow(false)).unwrap(), "n'est plus suivi");
        says(&act(&mut sim, &prospect).unwrap(), "BU");
        says(&act(&mut sim, &Order::Recall(1)).unwrap(), "rentre");
        let press = questions(sim.world()).unwrap();
        says(&press, "après");
        assert!(press.iter().all(|l| !l.contains('{')), "{press:?}");
        let answer = Order::Press(Some((1, 1)));
        says(&act(&mut sim, &answer).unwrap(), "effet de la réponse");
        says(&questions(sim.world()).unwrap(), "réponse : ");
        let board = board_lines(sim.world(), club);
        for text in ["confiance", "objectif : place", "renvoyé", "Ada Lune"] {
            says(&board, text);
        }
        says(&act(&mut sim, &Order::Resign).unwrap(), "démissionnez");
        sim.advance_day();
        assert!(questions(sim.world()).is_err());
        says(&board_lines(sim.world(), club), "a démissionné");
        assert_eq!(sim.world().validate(), Ok(()));
    }
}

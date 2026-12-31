//! His match of today, led from the bench.

use ofm_rules::{Call, MAX_SQUAD, Orders};
use ofm_sim::{Intent, Live, Moment, live as match_of_today};
use ofm_world::PersonId;

use super::play::{conditions, figures_table};
use super::team::order_choices;
use super::{Eye, Page, grade, heading};
use crate::film::film;
use crate::matches::{deeds, hundredths, person_name, position_text};
use crate::person::level_text;
use crate::view::{Act, Block, Cell, Choice, Screen, Spot, Tone};
use crate::{continental, name_of, team_name};

fn plural(n: u8, one: &str, many: &str) -> String {
    match n {
        0 => format!("aucun {one}"),
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

/// What can be asked for at `clock`.
struct Bench<'a> {
    eye: &'a Eye<'a>,
    live: Live,
    now: Moment,
    clock: u16,
}

impl Bench<'_> {
    fn person(&self, place: u8) -> PersonId {
        self.live.sheet.teams[self.live.side].players()[usize::from(place)]
    }

    fn name(&self, place: u8) -> &str {
        let person = &self.eye.w.persons[self.person(place).index()];
        name_of(self.eye.w, person.last_name)
    }

    fn decide(&self, call: Call) -> Act {
        let clock = self.clock;
        Act::send("", Intent::Decide { clock, call })
    }

    /// Why no change can be made now, if so.
    fn stuck(&self) -> Option<&'static str> {
        let bench = &self.now.bench;
        if bench.changes == 0 {
            Some("Tous vos changements sont faits")
        } else if bench.stops == 0 && !bench.rest {
            Some("Plus d'arrêt de jeu pour un changement avant la prochaine pause")
        } else {
            None
        }
    }

    fn spots(&self) -> Vec<Spot> {
        let w = self.eye.w;
        let sheet = &self.live.sheet.teams[self.live.side];
        let formation = &w.rules.tactics.formations[usize::from(sheet.formation)];
        let places = formation.slots.iter().zip(self.now.bench.eleven);
        let spot = |(slot, who): (&ofm_rules::Slot, Option<u8>)| {
            let mut spot = Spot {
                side: slot.side,
                depth: slot.depth,
                place: position_text(slot.position).into(),
                player: Cell::new("—").tone(Tone::Muted),
                note: "place vide".into(),
                fixed: false,
                choices: Vec::new(),
            };
            let Some(off) = who else {
                return spot;
            };
            let line = &self.now.report.players[self.live.side * MAX_SQUAD + usize::from(off)];
            let energy = i32::from(line.energy / 10);
            let rating = line.rating.total();
            let leaving = self.now.pending.iter().find(|p| p.0 == off);
            spot.player = Cell::new(self.name(off))
                .open(Screen::Player(self.person(off)))
                .hint(deeds(line))
                .tone(grade(energy, 55, 75));
            spot.note = match leaving {
                Some((_, on)) => format!("sort pour {}", self.name(*on)),
                None => format!("{energy} % · {}", hundredths(rating)),
            };
            spot.fixed = leaving.is_some();
            if leaving.is_none() && self.stuck().is_none() {
                let fit = |on: u8| {
                    let of = &w.persons[self.person(on).index()];
                    (of.positions[slot.position as usize], of.ability(&w.rules))
                };
                let mut waiting = self.now.bench.waiting.clone();
                waiting.sort_by_key(|on| (std::cmp::Reverse(fit(*on)), *on));
                let stays = Act::open("Reste sur le terrain", Screen::Live(self.clock));
                let comes = waiting.into_iter().map(|on| Act {
                    label: self.on_the_bench(on),
                    ..self.decide(Call::Change { off, on })
                });
                spot.choices.push(Choice {
                    label: "Remplacer par".into(),
                    options: std::iter::once(stays).chain(comes).collect(),
                    chosen: 0,
                    hint: "Au prochain arrêt de jeu".into(),
                });
            }
            spot
        };
        places.map(spot).collect()
    }

    fn on_the_bench(&self, on: u8) -> String {
        let w = self.eye.w;
        let person = self.person(on);
        let of = &w.persons[person.index()];
        let sheet = &self.live.sheet.teams[self.live.side];
        format!(
            "{} ({}, {}, {} %)",
            person_name(w, person),
            position_text(of.best_position()),
            level_text(of.ability(&w.rules)),
            sheet.energy[usize::from(on)]
        )
    }

    fn orders(&self) -> Block {
        let mut all = order_choices(self.now.orders, &|orders: Orders| {
            self.decide(Call::Orders(orders))
        });
        let who = [("L'adjoint", true), ("Moi", false)];
        all.push(Choice {
            label: "Changements".into(),
            options: (who.into_iter())
                .map(|(label, yes)| Act {
                    label: label.into(),
                    ..self.decide(Call::Assistant(yes))
                })
                .collect(),
            chosen: usize::from(!self.now.assistant),
            hint: "Dès votre premier changement, l'adjoint vous laisse faire les autres".into(),
        });
        Block::Choices(all)
    }

    fn changes(&self) -> Block {
        let bench = &self.now.bench;
        let left = match self.stuck() {
            Some(why) => Cell::new(why).tone(Tone::Muted),
            None => {
                let changes = plural(bench.changes, "changement", "changements");
                let stops = if bench.rest {
                    "pendant la pause, ils ne prennent aucun arrêt de jeu".to_owned()
                } else {
                    format!(
                        "en {} au plus",
                        plural(bench.stops, "arrêt de jeu", "arrêts de jeu")
                    )
                };
                Cell::new(format!("Encore {changes}, {stops}"))
            }
        };
        let when = if bench.rest {
            "À la reprise"
        } else {
            "Au prochain arrêt"
        };
        let asked = self.now.pending.iter().map(|(off, on)| {
            Cell::new(format!(
                "{when} : {} remplace {}",
                self.name(*on),
                self.name(*off)
            ))
            .tone(Tone::Accent)
        });
        Block::Lines(std::iter::once(left).chain(asked).collect())
    }
}

pub(super) fn live(eye: &Eye, manager: usize, clock: u16) -> Page {
    let w = eye.w;
    let Some(live) = match_of_today(w, manager) else {
        let none = Cell::new("Aucun match à jouer aujourd'hui").tone(Tone::Muted);
        return Page::new("Match du jour", "", vec![Block::Lines(vec![none])]);
    };
    let f = &w.fixtures[live.sheet.fixture.index()];
    let title = format!("{} – {}", team_name(w, f.home), team_name(w, f.away));
    let note = continental::round_label(w, f) + &conditions(eye, &live.sheet);
    let show = film(w, f, &live.sheet, &live.replay, Some((live.side, clock)));
    let now = live.moment(w, clock);
    let figures = figures_table(&now.report);
    let bench = Bench {
        eye,
        live,
        now,
        clock,
    };
    let mut blocks = vec![Block::Film(show)];
    if bench.now.bench.over {
        blocks.extend([
            heading("Coup de sifflet final"),
            Block::Lines(vec![Cell::new(
                "« Fin du match » donne le compte rendu et les autres résultats du jour",
            )]),
            figures,
        ]);
    } else {
        let waiting = bench.now.bench.waiting.iter();
        let waiting = waiting
            .map(|&on| Cell::new(bench.on_the_bench(on)).open(Screen::Player(bench.person(on))));
        blocks.push(Block::Columns(vec![
            vec![heading("Sur le terrain"), Block::Pitch(bench.spots())],
            vec![
                heading("Consignes"),
                bench.orders(),
                heading("Changements"),
                bench.changes(),
                heading("Sur le banc"),
                Block::Lines(waiting.collect()),
                heading("Jusqu'ici"),
                figures,
            ],
        ]));
    }
    Page::new(title, note, blocks)
}

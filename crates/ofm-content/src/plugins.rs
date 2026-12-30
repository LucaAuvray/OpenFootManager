//! Scripts of the contents. They show screens and comment the news; they read what a person sees and change nothing:
//! the world depends on its seed, its rules and the intentions alone.

use std::cell::{Cell as Shared, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use ofm_core::Date;
use ofm_sim::{News, Simulation, news};
use ofm_view::life::own_club;
use ofm_view::view::{Block, Cell, Screen, Tone, View};
use ofm_view::{day_cell, view};
use ofm_world::World;
use rhai::packages::{
    ArithmeticPackage, BasicArrayPackage, BasicFnPackage, BasicIteratorPackage, BasicMapPackage,
    BasicMathPackage, BasicStringPackage, LogicPackage, MoreStringPackage, Package,
};
use rhai::{AST, CallFnOptions, Dynamic, Engine, EvalAltResult, FuncArgs, Scope};

use crate::api::{self, Desk};
use crate::blocks::{Reader, fields, text_of};
use crate::{Pack, Problem};

/// Of the functions scripts can call and of the blocks they give back.
pub const API_VERSION: u16 = 1;

/// Steps of one screen, and of one comment.
const OPERATIONS: u64 = 2_000_000;
const EVENT_OPERATIONS: u64 = 20_000;
/// Steps are not worth the same: whatever they are, a script never holds the game longer. What it gives depends on the
/// machine only then, and never reaches the world.
const LONGEST: Duration = Duration::from_secs(1);
/// Values read in the world by one screen, or by the comments of all the news.
const READS: usize = 500_000;
const SCRIPT_BYTES: usize = 256 << 10;
const SCREENS: usize = 20;
/// News commented at once.
const EVENTS: usize = 200;

/// A comment on a news.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub on: Date,
    pub text: String,
    pub tone: Tone,
    pub open: Option<Screen>,
    /// Worth stopping the days for.
    pub stop: bool,
}

pub struct Plugins {
    machine: Machine,
    scripts: Vec<Script>,
}

struct Script {
    pack: String,
    /// Shown under the title of its screens.
    pack_name: String,
    file: String,
    ast: AST,
    /// Id and title.
    screens: Vec<(String, String)>,
    events: bool,
    /// Why it no longer comments: a faulty script is not run again every day.
    failed: Option<String>,
}

/// The engine and what its functions read.
struct Machine {
    engine: Engine,
    desk: Rc<RefCell<Desk>>,
    until: Rc<Shared<Instant>>,
}

impl Machine {
    fn new() -> Machine {
        // Chosen packages rather than the standard ones: no pause, no exit, nothing outside.
        let mut engine = Engine::new_raw();
        ArithmeticPackage::new().register_into_engine(&mut engine);
        LogicPackage::new().register_into_engine(&mut engine);
        BasicMathPackage::new().register_into_engine(&mut engine);
        BasicStringPackage::new().register_into_engine(&mut engine);
        MoreStringPackage::new().register_into_engine(&mut engine);
        BasicIteratorPackage::new().register_into_engine(&mut engine);
        BasicFnPackage::new().register_into_engine(&mut engine);
        BasicArrayPackage::new().register_into_engine(&mut engine);
        BasicMapPackage::new().register_into_engine(&mut engine);
        engine
            .disable_symbol("eval")
            .set_strict_variables(true)
            .set_fail_on_invalid_map_property(true)
            .set_max_expr_depths(64, 32)
            .set_max_call_levels(16)
            .set_max_variables(50)
            .set_max_functions(200)
            // of a value, all that is inside included
            .set_max_string_size(512 << 10)
            .set_max_array_size(20_000)
            .set_max_map_size(200_000);
        let until = Rc::new(Shared::new(Instant::now()));
        let clock = until.clone();
        engine.on_progress(move |steps| {
            (steps % 256 == 0 && Instant::now() > clock.get()).then_some(Dynamic::UNIT)
        });
        let desk = Rc::default();
        api::register(&mut engine, &desk);
        Machine {
            engine,
            desk,
            until,
        }
    }

    /// Compiles a script and asks for its screens.
    fn script(&mut self, pack: &Pack, file: &str, text: &str) -> Result<Script, Problem> {
        let wrong = |say: &str| Problem::new(file, say);
        if text.len() > SCRIPT_BYTES {
            return Err(wrong("script trop long : 256 Kio au plus"));
        }
        let ast = self.engine.compile(text).map_err(|e| {
            let problem = wrong(&format!("syntaxe : {}", e.0));
            match e.1.line() {
                Some(line) => problem.at(line),
                None => problem,
            }
        })?;
        let has = |name: &str, params: usize| {
            (ast.iter_functions()).any(|f| f.name == name && f.params.len() == params)
        };
        let (events, screens, screen) = (has("on_event", 1), has("screens", 0), has("screen", 2));
        let mut script = Script {
            pack: pack.manifest.id.clone(),
            pack_name: pack.manifest.name.clone(),
            file: file.to_owned(),
            screens: Vec::new(),
            events,
            failed: None,
            ast,
        };
        if !screens {
            return if events {
                Ok(script)
            } else {
                Err(wrong("il faut fn screens() ou fn on_event(event)"))
            };
        }
        if !screen {
            return Err(wrong("il faut fn screen(id, arg) avec fn screens()"));
        }
        self.start(None, OPERATIONS);
        let made = self.call(&script, "screens", ())?;
        let list = made.into_array().ok().filter(|l| l.len() <= SCREENS);
        let shape = "screens() doit rendre une liste de #{ id: \"…\", title: \"…\" }, 20 au plus";
        for one in list.ok_or_else(|| wrong(shape))? {
            let get = |one: Dynamic| {
                let mut map = fields(one, "screens()", &["id", "title"])?;
                let mut text = |key: &str| {
                    let found = map.remove(key).and_then(|v| text_of(&v).ok());
                    let found = found.filter(|t| !t.is_empty());
                    found.ok_or_else(|| format!("screens() : {key} manque"))
                };
                Ok((text("id")?, text("title")?))
            };
            let one: Result<_, String> = get(one);
            script.screens.push(one.map_err(|say| wrong(&say))?);
        }
        Ok(script)
    }

    /// What the next calls may read and use.
    fn start(&mut self, manager: Option<usize>, operations: u64) {
        self.engine.set_max_operations(operations);
        self.until.set(Instant::now() + LONGEST);
        let mut desk = self.desk.borrow_mut();
        desk.manager = manager;
        desk.left = READS;
    }

    /// Gives the world to the functions of the engine, for the time of `run`.
    fn with<R>(&self, world: &Rc<World>, run: impl FnOnce(&Machine) -> R) -> R {
        self.desk.borrow_mut().world = Some(world.clone());
        let out = run(self);
        self.desk.borrow_mut().world = None;
        out
    }

    fn call(&self, script: &Script, name: &str, args: impl FuncArgs) -> Result<Dynamic, Problem> {
        // what stands outside of functions does nothing
        let options = CallFnOptions::new().eval_ast(false);
        let scope = &mut Scope::new();
        (self.engine)
            .call_fn_with_options(options, scope, &script.ast, name, args)
            .map_err(|e| told(&script.file, &e))
    }
}

/// An error of a script, at its line.
fn told(file: &str, error: &EvalAltResult) -> Problem {
    use EvalAltResult as E;
    let inner = error.unwrap_inner();
    let say = match inner {
        E::ErrorTooManyOperations(_) | E::ErrorTerminated(..) => {
            "trop de calculs, le script est arrêté".into()
        }
        E::ErrorDataTooLarge(..) => "donnée trop volumineuse".into(),
        E::ErrorStackOverflow(_) => "trop d'appels de fonctions les uns dans les autres".into(),
        E::ErrorTooManyVariables(_) => "trop de variables".into(),
        E::ErrorFunctionNotFound(name, _) => format!("fonction inconnue : {name}"),
        E::ErrorVariableNotFound(name, _) => format!("variable inconnue : {name}"),
        E::ErrorPropertyNotFound(name, _) => format!("propriété inconnue : {name}"),
        E::ErrorArrayBounds(len, at, _) => format!("la liste a {len} éléments, pas de n° {at}"),
        E::ErrorArithmetic(what, _) => format!("calcul impossible : {what}"),
        E::ErrorMismatchDataType(wanted, found, _)
        | E::ErrorMismatchOutputType(wanted, found, _) => {
            format!("il faut un {wanted}, pas un {found}")
        }
        E::ErrorRuntime(value, _) => value.to_string(),
        other => other.to_string(),
    };
    let problem = Problem::new(file, say);
    match inner.position().line() {
        Some(line) => problem.at(line),
        None => problem,
    }
}

/// What is wrong with the scripts of a content.
pub(crate) fn check(pack: &Pack) -> Vec<Problem> {
    if pack.scripts.is_empty() {
        return Vec::new();
    }
    let manifest = |say: String| vec![Problem::new("pack.toml", say)];
    match pack.manifest.api {
        Some(API_VERSION) => {}
        None => {
            let say = format!("ce contenu a des greffons : il faut api = {API_VERSION}");
            return manifest(say);
        }
        Some(other) => {
            return manifest(format!(
                "api {other} : cette version du jeu a l'api {API_VERSION}"
            ));
        }
    }
    let mut machine = Machine::new();
    let mut problems = Vec::new();
    let mut known: Vec<String> = Vec::new();
    for (file, text) in &pack.scripts {
        match machine.script(pack, file, text) {
            Ok(script) => {
                for (id, _) in script.screens {
                    if known.contains(&id) {
                        let say = format!("l'écran « {id} » existe déjà");
                        problems.push(Problem::new(file, say));
                    }
                    known.push(id);
                }
            }
            Err(problem) => problems.push(problem),
        }
    }
    problems
}

impl Plugins {
    /// The scripts of contents already read, thus sound.
    pub fn load(packs: &[Pack]) -> Plugins {
        let mut machine = Machine::new();
        let mut scripts = Vec::new();
        for pack in packs {
            let all = pack.scripts.iter();
            scripts.extend(all.filter_map(|(file, text)| machine.script(pack, file, text).ok()));
        }
        Plugins { machine, scripts }
    }

    /// Their screens, by title.
    pub fn menu(&self) -> Vec<(String, Screen)> {
        let of = |s: &Script| {
            let screen = |(id, title): &(String, String)| {
                let screen = Screen::Plugin {
                    pack: s.pack.clone(),
                    id: id.clone(),
                    arg: String::new(),
                };
                (title.clone(), screen)
            };
            s.screens.iter().map(screen).collect::<Vec<_>>()
        };
        self.scripts.iter().flat_map(of).collect()
    }

    /// Draws a screen; one that is not of a script is drawn by the game.
    pub fn view(&mut self, sim: &mut Simulation, manager: Option<usize>, screen: &Screen) -> View {
        let plain = view(sim.world(), manager, screen);
        let Screen::Plugin { pack, id, arg } = screen else {
            return plain;
        };
        let found = self
            .scripts
            .iter()
            .filter(|s| s.pack == *pack)
            .find_map(|s| {
                let screen = s.screens.iter().find(|(own, _)| own == id);
                screen.map(|(_, title)| (s, title.clone()))
            });
        let Some((script, title)) = found else {
            return plain;
        };
        self.machine.start(manager, OPERATIONS);
        let made = sim.lend(|world| {
            self.machine.with(world, |machine| {
                let made = machine.call(script, "screen", (id.clone(), arg.clone()))?;
                let reader = Reader::new(world, &script.pack, id);
                (reader.blocks(made)).map_err(|say| Problem::new(&script.file, say))
            })
        });
        View {
            title,
            note: script.pack_name.clone(),
            blocks: made.unwrap_or_else(|problem| {
                let after = "Le jeu continue ; l'erreur est à signaler à l'auteur du contenu.";
                vec![
                    Block::Heading("Ce greffon s'est arrêté".into()),
                    Block::Lines(vec![
                        Cell::new(problem.to_string()).tone(Tone::Bad),
                        Cell::new(after).tone(Tone::Muted),
                    ]),
                ]
            }),
            ..plain
        }
    }

    /// The comments on some of his news.
    fn told(
        &mut self,
        sim: &mut Simulation,
        manager: Option<usize>,
        about: impl Fn(&World, &News) -> bool,
    ) -> Vec<Told> {
        if self.scripts.iter().all(|s| !s.events || s.failed.is_some()) {
            return Vec::new();
        }
        self.machine.start(manager, EVENT_OPERATIONS);
        let (machine, scripts) = (&self.machine, &mut self.scripts);
        sim.lend(|world| {
            let Some(club) = manager.and_then(|m| own_club(world, m)) else {
                return Vec::new();
            };
            let mut latest = news(world, club);
            latest.retain(|n| about(world, n));
            latest.truncate(EVENTS);
            let mut out = Vec::new();
            machine.with(world, |machine| {
                for script in scripts.iter_mut().filter(|s| s.events) {
                    for n in &latest {
                        if script.failed.is_some() {
                            break;
                        }
                        let event = api::event(world, n);
                        let made = machine.call(script, "on_event", (event,)).and_then(|made| {
                            let reader = Reader::new(world, &script.pack, "");
                            (reader.told(made, n.on)).map_err(|say| Problem::new(&script.file, say))
                        });
                        match made {
                            Ok(told) => out.extend(told),
                            Err(problem) => script.failed = Some(problem.to_string()),
                        }
                    }
                }
            });
            out
        })
    }

    /// The comments on the day just gone for which the days should stop.
    pub fn stops(&mut self, sim: &mut Simulation, manager: Option<usize>) -> Vec<Told> {
        let mut all = self.told(sim, manager, |w, n| n.on == w.meta.today.add_days(-1));
        all.retain(|t| t.stop);
        all
    }

    /// Adds the comments to the feed, each on its day. They are made again each time: nothing is kept.
    pub fn comment(&mut self, sim: &mut Simulation, manager: Option<usize>, feed: &mut View) {
        let Screen::News(group) = feed.screen else {
            return;
        };
        let all = self.told(sim, manager, |w, n| {
            group.is_none_or(|g| w.rules.news.story(n.story).group == g)
        });
        let Some(Block::Columns(columns)) = feed.blocks.first_mut() else {
            return; // no club, no news
        };
        let Some(days) = columns.first_mut() else {
            return;
        };
        for told in all {
            let day = day_cell(told.on).text;
            let at = days.iter().position(|b| *b == Block::Heading(day.clone()));
            if let Some(Block::Lines(lines)) = at.and_then(|at| days.get_mut(at + 1)) {
                lines.push(Cell {
                    tone: told.tone,
                    open: told.open,
                    ..Cell::new(told.text)
                });
            }
        }
        let failed = self.scripts.iter().filter_map(|s| s.failed.as_ref());
        let failed: Vec<Cell> = failed
            .map(|why| Cell::new(format!("Greffon arrêté : {why}")).tone(Tone::Bad))
            .collect();
        if !failed.is_empty() {
            days.insert(0, Block::Lines(failed));
        }
    }
}

//! The window: what is always there, and the way from one screen to the other.

use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;

use eframe::egui::{
    self, Align, Button, CentralPanel, Color32, Context, Frame, Key, Layout, Margin, Panel,
    RichText, ScrollArea, Sense, Stroke, Ui, vec2,
};
use ofm_play::{Answer, Ask, Desk, Head, Order, Said};
use ofm_view::view::{Act, Do, Screen, View};

use crate::draw::{self, Hand};
use crate::shared::Room;
use crate::start::{Start, Wish};
use crate::workshop::Workshop;
use crate::{folders, theme};

/// Screens remembered to go back to.
const HISTORY: usize = 100;

pub struct App {
    desk: Desk,
    start: Start,
    /// Open instead of the first screen.
    workshop: Option<Workshop>,
    data: PathBuf,
    head: Option<Head>,
    view: Option<Box<View>>,
    hand: Hand,
    /// Those who play too.
    room: Room,
    /// Screens seen, and which one is shown.
    seen: Vec<Screen>,
    at: usize,
    said: Vec<Said>,
    /// Orders not carried out yet.
    waiting: usize,
    /// The simulation has stopped for good.
    broken: bool,
}

impl App {
    /// `data` holds the rules, `saves` the games and, in `contenus`, what was installed.
    pub fn new(ctx: &Context, data: PathBuf, saves: PathBuf) -> App {
        theme::apply(ctx);
        let wake = ctx.clone();
        App {
            desk: Desk::open(data.clone(), move || wake.request_repaint()),
            start: Start::new(saves),
            workshop: None,
            data,
            head: None,
            view: None,
            hand: Hand::default(),
            room: Room::default(),
            seen: Vec::new(),
            at: 0,
            said: Vec::new(),
            waiting: 0,
            broken: false,
        }
    }

    /// Something is asked for, or days are going by.
    pub fn busy(&self) -> bool {
        self.waiting > 0 || self.head.as_ref().is_some_and(Head::running)
    }

    pub fn view(&self) -> Option<&View> {
        self.view.as_deref()
    }

    pub fn head(&self) -> Option<&Head> {
        self.head.as_ref()
    }

    pub fn said(&self) -> &[Said] {
        &self.said
    }

    /// Asks for something as a click would.
    pub fn order(&mut self, order: Order) {
        if self.desk.send(order) {
            self.waiting += 1;
        } else {
            self.broken = true;
        }
    }

    pub fn open(&mut self, screen: Screen) {
        self.order(Order::Ask(Ask::Look(screen)));
    }

    fn receive(&mut self) {
        loop {
            match self.desk.answers.try_recv() {
                Ok(answer) => self.take(answer),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.broken = true;
                    self.waiting = 0;
                    return;
                }
            }
        }
    }

    fn take(&mut self, answer: Answer) {
        if answer.done {
            self.waiting = self.waiting.saturating_sub(1);
        }
        if !answer.said.is_empty() {
            self.said = answer.said;
        }
        if answer.closed {
            (self.head, self.view, self.at) = (None, None, 0);
            self.seen.clear();
            self.hand.turn_page();
            self.room.close();
            self.start.refresh();
        }
        if answer.head.is_some() {
            self.head = answer.head;
        }
        let Some(view) = answer.view else {
            return;
        };
        let live = |s: Option<&Screen>| matches!(s, Some(Screen::Live(_)));
        if live(self.seen.get(self.at)) && live(Some(&view.screen)) {
            // the same match, further on
            self.seen[self.at] = view.screen.clone();
        } else if self.seen.get(self.at) != Some(&view.screen) {
            self.hand.turn_page();
            self.seen.truncate(self.at + 1);
            self.seen.push(view.screen.clone());
            if self.seen.len() > HISTORY {
                self.seen.remove(0);
            }
            self.at = self.seen.len() - 1;
        } else if self.view.as_ref().is_some_and(|v| v.date != view.date) {
            self.hand.refresh();
        }
        self.view = Some(view);
    }

    fn turn(&mut self, forward: bool) {
        let to = if forward {
            self.at + 1
        } else {
            self.at.wrapping_sub(1)
        };
        if let Some(screen) = self.seen.get(to).cloned() {
            self.at = to;
            self.hand.turn_page();
            self.open(screen);
        }
    }

    fn act(&mut self, what: Do) {
        match what {
            Do::Open(screen) => {
                self.said.clear();
                self.open(screen);
            }
            Do::Send(intent) => {
                self.said.clear();
                self.hand.refresh();
                self.order(Order::Ask(Ask::Send(intent)));
            }
            Do::Take(club) => {
                let name = match self.start.name.trim() {
                    "" => "Entraîneur".to_owned(), // a game made by the command line
                    name => name.to_owned(),
                };
                self.order(Order::Ask(Ask::Take(club, name)));
            }
        }
    }

    fn go_on(&mut self) {
        self.said.clear();
        let done = |h: &Head| h.going || h.away;
        self.order(Order::Ask(if self.head.as_ref().is_some_and(done) {
            Ask::Halt
        } else {
            Ask::Continue
        }));
    }

    fn top(&mut self, ui: &mut Ui, head: &Head) {
        ui.horizontal(|ui| {
            let back = ui.add_enabled(self.at > 0, Button::new("Retour"));
            let on = ui.add_enabled(self.at + 1 < self.seen.len(), Button::new("Suivant"));
            if back.clicked() {
                self.turn(false);
            }
            if on.clicked() {
                self.turn(true);
            }
            ui.add_space(12.0);
            if let Some(colors) = head.colors {
                let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                let color = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
                let (left, right) = rect.split_left_right_at_fraction(0.5);
                ui.painter().rect_filled(left, 0.0, color(colors[0]));
                ui.painter().rect_filled(right, 0.0, color(colors[1]));
                let edge = Stroke::new(1.0, theme::MUTED);
                ui.painter()
                    .rect_stroke(rect, 0.0, edge, egui::StrokeKind::Outside);
            }
            ui.label(RichText::new(&head.club).size(16.0).strong());
            ui.label(RichText::new(&head.next).color(theme::MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // there, the space bar stops the film
                let live = matches!(self.seen.get(self.at), Some(Screen::Live(_)));
                let live = live && head.match_day;
                let (label, hint) = match (head.going || head.away, head.match_day) {
                    (true, _) if head.running() => ("Arrêter", "Touche Espace"),
                    (true, _) if head.away => ("Reprendre", "Votre adjoint dirige sans vous"),
                    (true, _) => ("Reprendre", "Vous avez fini : la partie attend les autres"),
                    (false, true) if live => ("Fin du match", "Joue ce qui reste d'un coup"),
                    (false, true) => ("Jouer le match", "Touche Espace"),
                    (false, false) => ("Continuer", "Touche Espace"),
                };
                let text = RichText::new(label).strong().color(theme::BACK);
                let button = Button::new(text)
                    .fill(theme::ACCENT)
                    .min_size(vec2(130.0, 30.0));
                let button = ui.add(button).on_hover_text(hint);
                let asked = self.hand.confirm.is_some();
                let free = !live && !asked && ui.memory(|m| m.focused().is_none());
                if button.clicked() || free && ui.input(|i| i.key_pressed(Key::Space)) {
                    self.go_on();
                }
                ui.label(RichText::new(&head.date).strong());
                if self.busy() {
                    ui.spinner();
                } else if head.away {
                    ui.label(RichText::new("Votre adjoint dirige").color(theme::BAD));
                } else if let Some(first) = head.awaited().next().filter(|_| head.going) {
                    let text = match head.awaited().count() {
                        1 => format!("On attend {}", first.name),
                        n => format!("On attend {n} managers"),
                    };
                    ui.label(RichText::new(text).color(theme::MUTED));
                }
            });
        });
    }

    fn side(&mut self, ui: &mut Ui, head: &Head) {
        let now = self.seen.get(self.at).cloned();
        ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
            for (i, (name, screen)) in head.menu.iter().chain(&head.scripts).enumerate() {
                if i == head.menu.len() {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Greffons").color(theme::MUTED).small());
                }
                let here = now.as_ref() == Some(screen);
                let color = if here { Color32::WHITE } else { theme::TEXT };
                let fill = if here {
                    theme::RAISED
                } else {
                    Color32::TRANSPARENT
                };
                let button = Button::new(RichText::new(name).color(color)).fill(fill);
                let button = button.stroke(Stroke::NONE).min_size(vec2(0.0, 28.0));
                if ui.add(button).clicked() {
                    self.said.clear();
                    self.open(screen.clone());
                }
            }
        });
        ui.add_space(16.0);
        let order = self.room.side(ui, head, &self.start.name);
        order.into_iter().for_each(|o| self.order(o));
    }

    fn page(&mut self, ui: &mut Ui) {
        let Some(view) = self.view.take() else {
            return;
        };
        let salt = format!("{:?}", view.screen);
        ScrollArea::vertical()
            .id_salt(&salt)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.heading(&view.title);
                if !view.note.is_empty() {
                    ui.label(RichText::new(&view.note).color(theme::MUTED));
                }
                if !view.tabs.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        view.tabs
                            .iter()
                            .for_each(|a| tab(ui, a, &view.screen, &mut self.hand));
                    });
                }
                ui.add_space(4.0);
                ui.push_id(&salt, |ui| draw::blocks(ui, &view.blocks, &mut self.hand));
                ui.add_space(24.0);
            });
        self.view = Some(view);
    }

    fn confirm(&mut self, ctx: &Context) {
        let Some(act) = self.hand.confirm.clone() else {
            return;
        };
        let modal = egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.label(act.confirm.as_deref().unwrap_or_default());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Confirmer").clicked() {
                    self.hand.done.push(act.what.clone());
                    self.hand.confirm = None;
                }
                if ui.button("Annuler").clicked() {
                    self.hand.confirm = None;
                }
            });
        });
        if modal.should_close() {
            self.hand.confirm = None;
        }
    }

    fn told(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for s in &self.said {
                let color = if s.good { theme::GOOD } else { theme::BAD };
                ui.label(RichText::new(&s.text).color(color));
            }
            if ui.small_button("Fermer").clicked() {
                self.said.clear();
            }
        });
    }
}

fn tab(ui: &mut Ui, a: &Act, now: &Screen, hand: &mut Hand) {
    let here = matches!(&a.what, Do::Open(screen) if screen == now);
    if ui.selectable_label(here, &a.label).clicked() && !here {
        hand.done.push(a.what.clone());
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.receive();
        let pad = |fill| {
            Frame::new()
                .fill(fill)
                .inner_margin(Margin::symmetric(14, 9))
        };
        if let Some(head) = self.head.clone().filter(|_| self.view.is_some()) {
            Panel::top("top")
                .frame(pad(theme::PANEL))
                .show(ui, |ui| self.top(ui, &head));
            if !self.said.is_empty() {
                Panel::top("said")
                    .frame(pad(theme::RAISED))
                    .show(ui, |ui| self.told(ui));
            }
            let side = Panel::left("side").resizable(false).exact_size(168.0);
            side.frame(pad(theme::PANEL)).show(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.side(ui, &head));
            });
            CentralPanel::default()
                .frame(pad(theme::BACK))
                .show(ui, |ui| self.page(ui));
            if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1)) {
                self.turn(false);
            }
            if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra2)) {
                self.turn(true);
            }
        } else {
            CentralPanel::default()
                .frame(pad(theme::BACK))
                .show(ui, |ui| {
                    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        if self.waiting > 0 {
                            ui.add_space(24.0);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Le monde se prépare…");
                            });
                        } else if let Some(workshop) = &mut self.workshop {
                            if workshop.show(ui) {
                                self.workshop = None;
                                self.start.refresh();
                            }
                        } else {
                            match self.start.show(ui) {
                                Some(Wish::Play(order)) => {
                                    self.said.clear();
                                    self.order(order);
                                }
                                Some(Wish::Make(folder)) => {
                                    self.said.clear();
                                    self.workshop = Some(Workshop::new(folder, self.data.clone()));
                                }
                                None => {}
                            }
                        }
                        if !self.said.is_empty() {
                            self.told(ui);
                        }
                    });
                });
        }
        if self.broken {
            egui::Modal::new(egui::Id::unique("broken")).show(ui.ctx(), |ui| {
                ui.set_max_width(420.0);
                ui.label(
                    "Une erreur a arrêté la simulation. Votre partie est celle du dernier \
                     enregistrement : relancez le jeu pour la reprendre.",
                );
            });
        }
        let closing = ui.input(|i| i.viewport().close_requested());
        if closing && self.workshop.as_mut().is_some_and(|w| !w.may_close()) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.confirm(&ui.ctx().clone());
        if let Some(head) = self.head.clone()
            && let Some(order) = self.room.show(ui.ctx(), &head)
        {
            self.order(order);
        }
        for what in std::mem::take(&mut self.hand.done) {
            self.act(what);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.desk.close();
    }
}

/// Opens the window on the games of the user.
pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("OpenFootManager")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([800.0, 560.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "OpenFootManager",
        options,
        Box::new(|cc| {
            Ok(Box::new(App::new(
                &cc.egui_ctx,
                folders::data(),
                folders::saves(),
            )))
        }),
    )
}

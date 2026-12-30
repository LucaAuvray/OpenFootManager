//! A game shared with others: who plays in it, and what its host may do about it.

use eframe::egui::{Align, Button, Context, Id, Layout, Modal, RichText, TextEdit, Ui};
use ofm_play::{Head, Order, Other, Sharing, State};

use crate::theme;

#[derive(Default)]
pub struct Room {
    /// What lets others in is on screen.
    open: bool,
    /// Asked for, and to be confirmed.
    sure: Option<Sure>,
}

enum Sure {
    Free(String),
    Unshare,
}

impl Room {
    pub fn close(&mut self) {
        *self = Room::default();
    }

    /// Below the menu: the others, and the game as a file.
    pub fn side(&mut self, ui: &mut Ui, head: &Head, name: &str) -> Option<Order> {
        let mut order = None;
        if !head.others.is_empty() {
            ui.label(RichText::new("Managers").color(theme::MUTED).small());
            for o in &head.others {
                ui.label(&o.name).on_hover_text(&o.club);
                let (text, color) = state(o);
                ui.label(RichText::new(text).color(color).small());
            }
            ui.add_space(12.0);
        }
        ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
            if head.own && ui.button("Inviter").clicked() {
                self.open = true;
                if head.invite.is_none() {
                    order = Some(Order::Share(name.to_owned(), Sharing::default()));
                }
            }
            if head.own && ui.button("Enregistrer").clicked() {
                order = Some(Order::Save);
            }
            if ui.button("Quitter la partie").clicked() {
                order = Some(Order::Leave);
            }
        });
        order
    }

    /// Over the page, for the host.
    pub fn show(&mut self, ctx: &Context, head: &Head) -> Option<Order> {
        if let Some(sure) = &self.sure {
            let text = match sure {
                Sure::Free(name) => format!(
                    "Libérer la place de {name} ? Sa clé ne vaudra plus rien : quiconque a l'invitation pourra \
                     reprendre son club en donnant ce nom."
                ),
                Sure::Unshare => {
                    "Ne plus partager ? L'invitation ne vaudra plus rien et les autres managers \
                                  laisseront leur club à leur adjoint."
                        .to_owned()
                }
            };
            let mut answer = None;
            let modal = Modal::new(Id::unique("sure")).show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(text);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Confirmer").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Annuler").clicked() {
                        answer = Some(false);
                    }
                });
            });
            let answer = answer.or(modal.should_close().then_some(false))?;
            return match self.sure.take()? {
                _ if !answer => None,
                Sure::Free(name) => Some(Order::Free(name)),
                Sure::Unshare => {
                    self.open = false;
                    Some(Order::Unshare)
                }
            };
        }
        if !self.open {
            return None;
        }
        let mut order = None;
        let modal = Modal::new(Id::unique("room")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.heading("Partie partagée");
            match &head.invite {
                Some(invite) => {
                    let mut text = invite.to_string();
                    ui.label("Envoyez cette invitation à ceux qui doivent jouer, et à eux seuls :");
                    ui.horizontal(|ui| {
                        ui.add(TextEdit::singleline(&mut text).desired_width(430.0));
                        if ui.button("Copier").clicked() {
                            ui.ctx().copy_text(text.clone());
                        }
                    });
                    let note = "L'adresse est celle de cet ordinateur sur son réseau. Pour jouer par Internet, \
                                remplacez-la par celle d'un VPN commun, ou par votre adresse publique après avoir \
                                ouvert ce port sur votre box. La partie n'est joignable que tant que cette fenêtre \
                                reste ouverte.";
                    ui.label(RichText::new(note).color(theme::MUTED));
                }
                None => {
                    ui.label("La partie n'est pas joignable.");
                }
            }
            for o in &head.others {
                ui.separator();
                ui.horizontal(|ui| {
                    let club = if o.club.is_empty() { "" } else { &o.club };
                    ui.label(format!("{} · {club}", o.name));
                    let (text, color) = state(o);
                    ui.label(RichText::new(text).color(color));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Libérer sa place").clicked() {
                            self.sure = Some(Sure::Free(o.name.clone()));
                        }
                        let late = o.state == State::Playing;
                        if ui.add_enabled(late, Button::new("Ne plus l'attendre")).clicked() {
                            order = Some(Order::Excuse(o.name.clone()));
                        }
                    });
                });
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Revenir à la partie").clicked() {
                    self.open = false;
                }
                if head.invite.is_some() && ui.button("Ne plus partager").clicked() {
                    self.sure = Some(Sure::Unshare);
                }
            });
        });
        self.open &= !modal.should_close() || self.sure.is_some();
        order
    }
}

fn state(o: &Other) -> (String, eframe::egui::Color32) {
    let (text, color) = match o.state {
        State::Playing => ("joue", theme::ACCENT),
        State::Done => ("a fini", theme::GOOD),
        State::Away => ("absent, son adjoint dirige", theme::MUTED),
    };
    let away = if o.here { "" } else { ", hors ligne" };
    (format!("{text}{away}"), color)
}

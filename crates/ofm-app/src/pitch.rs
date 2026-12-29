//! The pitch: its lines, and a team laid out on it.

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    self, Align2, Button, Color32, FontId, Painter, Pos2, Rect, RichText, Sense, Stroke, Ui,
    UiBuilder, pos2, vec2,
};
use ofm_view::view::{Do, Spot};

use crate::draw::{Hand, choice};
use crate::theme;

/// Metres.
const LENGTH: f32 = 105.0;
const WIDTH: f32 = 68.0;

/// Where a point given in metres, along the length then the width, is on the screen.
pub struct Ground {
    pub rect: Rect,
    /// The length goes up the screen rather than to the right.
    pub upright: bool,
}

impl Ground {
    pub fn at(&self, x: f32, y: f32) -> Pos2 {
        let r = self.rect;
        let (along, across) = (x / LENGTH, y / WIDTH);
        if self.upright {
            pos2(
                r.left() + across * r.width(),
                r.bottom() - along * r.height(),
            )
        } else {
            pos2(r.left() + along * r.width(), r.top() + across * r.height())
        }
    }

    /// Screen points per metre.
    pub fn scale(&self) -> f32 {
        if self.upright {
            self.rect.height() / LENGTH
        } else {
            self.rect.width() / LENGTH
        }
    }

    pub fn paint(&self, painter: &Painter) {
        let line = Stroke::new(1.5, theme::CHALK);
        painter.rect_filled(self.rect, 4.0, theme::GRASS);
        let inside = |x0: f32, y0: f32, x1: f32, y1: f32| {
            let r = Rect::from_two_pos(self.at(x0, y0), self.at(x1, y1));
            painter.rect_stroke(r, 0.0, line, egui::StrokeKind::Middle);
        };
        inside(0.0, 0.0, LENGTH, WIDTH);
        inside(0.0, 0.0, LENGTH / 2.0, WIDTH);
        for goal in [0.0, LENGTH] {
            let into = |d: f32| (goal - d).abs();
            inside(goal, WIDTH / 2.0 - 20.15, into(16.5), WIDTH / 2.0 + 20.15);
            inside(goal, WIDTH / 2.0 - 9.15, into(5.5), WIDTH / 2.0 + 9.15);
            painter.circle_filled(self.at(into(11.0), WIDTH / 2.0), 2.0, theme::CHALK);
        }
        let centre = self.at(LENGTH / 2.0, WIDTH / 2.0);
        painter.circle_stroke(centre, 9.15 * self.scale(), line);
        painter.circle_filled(centre, 2.0, theme::CHALK);
    }
}

/// Where to write each player, from the side and the depth of his place, the goalkeeper first.
fn cards(places: &[(u8, u8)], ground: &Ground) -> Vec<Rect> {
    let room = ground.rect.shrink(3.0);
    // five side by side at most
    let size = vec2(room.width() / 5.2, 58.0);
    let half = size / 2.0;
    let clamp = |c: Pos2| {
        pos2(
            c.x.clamp(room.left() + half.x, room.right() - half.x),
            c.y.clamp(room.top() + half.y, room.bottom() - half.y),
        )
    };
    let centres = places.iter().enumerate().map(|(i, &(side, depth))| {
        // the depth of a formation goes from the last defender to the striker
        let along = if i == 0 {
            7.0
        } else {
            24.0 + f32::from(depth) * 0.68
        };
        clamp(ground.at(along, 4.0 + f32::from(side) * 0.60))
    });
    let mut centres: Vec<Pos2> = centres.collect();
    // two players who are close step aside, as many times as it takes
    let apart = size + vec2(4.0, 4.0);
    for _ in 0..60 {
        let mut moved = false;
        for i in 0..centres.len() {
            for j in i + 1..centres.len() {
                let gap = centres[j] - centres[i];
                let over = apart - gap.abs();
                if over.x <= 0.1 || over.y <= 0.1 {
                    continue;
                }
                let step = if over.x < room.width() / 3.0 && gap.x != 0.0 {
                    vec2(over.x / 2.0 * gap.x.signum(), 0.0)
                } else {
                    let up = if gap.y == 0.0 { 1.0 } else { gap.y.signum() };
                    vec2(0.0, over.y / 2.0 * up)
                };
                centres[i] = clamp(centres[i] - step);
                centres[j] = clamp(centres[j] + step);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    centres
        .into_iter()
        .map(|c| Rect::from_center_size(c, size))
        .collect()
}

/// His team, seen from behind his goal: each place opens what can be changed about it.
pub fn team(ui: &mut Ui, spots: &[Spot], hand: &mut Hand) {
    let width = ui.available_width().min(560.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, width * 1.18), Sense::hover());
    let ground = Ground {
        rect,
        upright: true,
    };
    ground.paint(ui.painter());
    let places: Vec<(u8, u8)> = spots.iter().map(|s| (s.side, s.depth)).collect();
    let cards = cards(&places, &ground);
    for (i, (s, card)) in spots.iter().zip(cards).enumerate() {
        let size = card.size();
        ui.scope_builder(UiBuilder::new().id_salt(i).max_rect(card), |ui| {
            let edge = if s.fixed { theme::ACCENT } else { theme::LINE };
            let name = RichText::new(&s.player.text)
                .color(theme::tone(s.player.tone))
                .strong();
            // read aloud with its place, not only a name
            let button = Button::new("")
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.5, edge));
            let response = ui.add_sized(size, button);
            let label = format!("{} : {}", s.place, s.player.text);
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
            let painter = ui.painter().with_clip_rect(card.shrink(3.0));
            let small = FontId::proportional(11.0);
            let line = |y: f32, text: &str, font: FontId, color: Color32| {
                let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
                job.wrap = TextWrapping::truncate_at_width(card.width() - 10.0);
                let galley = painter.layout_job(job);
                let at = pos2(card.center().x, card.top() + y);
                let rect = Align2::CENTER_CENTER.anchor_size(at, galley.size());
                painter.galley(rect.min, galley, color);
            };
            line(12.0, &s.place, small.clone(), theme::MUTED);
            line(
                29.0,
                name.text(),
                FontId::proportional(14.0),
                theme::tone(s.player.tone),
            );
            line(46.0, &s.note, small, theme::MUTED);
            let more = if s.player.hint.is_empty() {
                s.place.clone()
            } else {
                format!("{}\n{}", s.place, s.player.hint)
            };
            let response = response.on_hover_text(more);
            if response.clicked() {
                hand.spot = if hand.spot == Some(i) { None } else { Some(i) };
            }
            // egui remembers one open popup and the lists inside this one need it
            let mut open = hand.spot == Some(i);
            egui::Popup::from_response(&response)
                .open_bool(&mut open)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_min_width(300.0);
                    egui::Grid::new("spot").num_columns(2).show(ui, |ui| {
                        for c in &s.choices {
                            choice(ui, c, hand);
                            ui.end_row();
                        }
                    });
                    if let Some(screen) = &s.player.open
                        && ui.button("Voir sa page").clicked()
                    {
                        hand.done.push(Do::Open(screen.clone()));
                    }
                });
            if !open && hand.spot == Some(i) && !response.clicked() {
                hand.spot = None;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ofm_rules::RuleSet;

    use super::*;

    #[test]
    fn no_player_hides_another_in_any_formation() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let rules = RuleSet::load_dir(&data).unwrap();
        for width in [360.0, 460.0, 560.0] {
            let ground = Ground {
                rect: Rect::from_min_size(pos2(200.0, 100.0), vec2(width, width * 1.18)),
                upright: true,
            };
            for f in &rules.tactics.formations {
                let places: Vec<_> = f.slots.iter().map(|s| (s.side, s.depth)).collect();
                let cards = cards(&places, &ground);
                assert_eq!(cards.len(), places.len());
                for (i, a) in cards.iter().enumerate() {
                    assert!(ground.rect.contains_rect(*a), "{} at {width}: {i}", f.name);
                    for (j, b) in cards.iter().enumerate().skip(i + 1) {
                        let clear = !a.shrink(0.5).intersects(b.shrink(0.5));
                        assert!(clear, "{} at {width}: {i} and {j}", f.name);
                    }
                }
            }
        }
    }
}

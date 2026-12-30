//! Draws any screen: one function per kind of block.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::BTreeMap;

use eframe::egui::{
    self, Align, Button, Color32, ComboBox, DragValue, Grid, Label, Layout, ProgressBar, RichText,
    ScrollArea, Sense, TextEdit, TextWrapMode, Ui,
};
use egui_extras::{Column, TableBuilder};
use ofm_view::market::money;
use ofm_view::view::{Act, Bar, Block, Cell, Choice, Do, Form, Screen, Search, Table, Tone, Unit};

use crate::film::Projector;
use crate::{pitch, theme};

const ROW: f32 = 24.0;
/// Texts measured to size a column.
const MEASURED: usize = 40;
/// Under this width, columns go one under the other.
const NARROW: f32 = 380.0;

/// What the person does on the screens, kept from one frame to the next.
#[derive(Default)]
pub struct Hand {
    /// Column each table is sorted by, and whether from the highest.
    sorts: BTreeMap<Cow<'static, str>, (usize, bool)>,
    /// Numbers typed in the forms of this screen.
    forms: BTreeMap<String, Vec<i64>>,
    /// Text of the search being typed.
    look: Option<String>,
    pub film: Projector,
    /// The player being changed on the pitch.
    pub spot: Option<usize>,
    /// What he just asked for.
    pub done: Vec<Do>,
    /// What he has to confirm first.
    pub confirm: Option<Act>,
}

impl Hand {
    /// Another screen: what was typed on the last one goes.
    pub fn turn_page(&mut self) {
        self.forms.clear();
        self.look = None;
        self.spot = None;
        self.film = Projector::default();
    }

    /// The screen has new figures: what was typed for an offer must not hide them.
    pub fn refresh(&mut self) {
        self.forms.clear();
    }

    fn act(&mut self, act: &Act) {
        if act.confirm.is_some() {
            self.confirm = Some(act.clone());
        } else {
            self.done.push(act.what.clone());
        }
    }
}

pub fn blocks(ui: &mut Ui, blocks: &[Block], hand: &mut Hand) {
    for (i, b) in blocks.iter().enumerate() {
        ui.push_id(i, |ui| block(ui, b, hand));
        if matches!(b, Block::Film(f) if hand.film.hides(f)) {
            return;
        }
    }
}

fn block(ui: &mut Ui, b: &Block, hand: &mut Hand) {
    match b {
        Block::Heading(text) => {
            ui.add_space(8.0);
            ui.label(
                RichText::new(text)
                    .size(16.0)
                    .strong()
                    .color(Color32::WHITE),
            );
        }
        Block::Lines(lines) => lines.iter().for_each(|c| cell(ui, c, hand, true)),
        Block::Listing(lines) => {
            ScrollArea::horizontal().show(ui, |ui| {
                for line in lines {
                    let text = RichText::new(line).monospace();
                    ui.add(Label::new(text).wrap_mode(TextWrapMode::Extend));
                }
            });
        }
        Block::Facts(facts) => {
            Grid::new("facts")
                .num_columns(2)
                .spacing([14.0, 5.0])
                .show(ui, |ui| {
                    for (label, value) in facts {
                        ui.label(RichText::new(label.as_ref()).color(theme::MUTED));
                        cell(ui, value, hand, true);
                        ui.end_row();
                    }
                });
        }
        Block::Bars(bars) => bars.iter().for_each(|b| bar(ui, b)),
        Block::Table(t) => table(ui, t, hand),
        Block::Acts(acts) => {
            ui.horizontal_wrapped(|ui| acts.iter().for_each(|a| button(ui, a, hand)));
        }
        Block::Choices(choices) => {
            Grid::new("choices")
                .num_columns(2)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for c in choices {
                        choice(ui, c, hand);
                        ui.end_row();
                    }
                });
        }
        Block::Form(f) => form(ui, f, hand),
        Block::Look(s) => look(ui, s, hand),
        Block::Pitch(spots) => pitch::team(ui, spots, hand),
        Block::Film(f) => {
            if let Some(clock) = hand.film.show(ui, f) {
                hand.done.push(Do::Open(Screen::Live(clock)));
            }
        }
        Block::Columns(columns) => {
            let fits = ui.available_width() / columns.len() as f32 > NARROW;
            if fits {
                ui.columns(columns.len(), |uis| {
                    for (i, (ui, c)) in uis.iter_mut().zip(columns).enumerate() {
                        // the columns of egui stretch what they hold
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.push_id(i, |ui| blocks(ui, c, hand));
                        });
                    }
                });
            } else {
                for (i, c) in columns.iter().enumerate() {
                    ui.push_id(i, |ui| blocks(ui, c, hand));
                }
            }
        }
    }
}

fn cell(ui: &mut Ui, c: &Cell, hand: &mut Hand, wrap: bool) {
    if c.text.is_empty() {
        return;
    }
    let mut text = RichText::new(&c.text).color(theme::tone(c.tone));
    let mode = if wrap {
        TextWrapMode::Wrap
    } else {
        TextWrapMode::Extend
    };
    let response = if let Some(screen) = &c.open {
        if c.tone == Tone::Plain {
            text = text.color(theme::ACCENT);
        }
        let link = ui.add(
            Label::new(text)
                .sense(Sense::click())
                .selectable(false)
                .wrap_mode(mode),
        );
        let link = link.on_hover_cursor(egui::CursorIcon::PointingHand);
        if link.clicked() {
            hand.done.push(Do::Open(screen.clone()));
        }
        link
    } else {
        ui.add(Label::new(text).wrap_mode(mode))
    };
    if !c.hint.is_empty() {
        response.on_hover_text(&c.hint);
    }
}

pub fn button(ui: &mut Ui, a: &Act, hand: &mut Hand) {
    let response = ui.add_enabled(a.blocked.is_none(), Button::new(&a.label));
    if response.clicked() {
        hand.act(a);
    }
    let response = match &a.blocked {
        Some(why) => response.on_disabled_hover_text(why),
        None => response,
    };
    if !a.hint.is_empty() {
        response.on_hover_text(&a.hint);
    }
    if let Some(why) = &a.blocked {
        ui.label(RichText::new(why).color(theme::MUTED));
    }
}

pub fn choice(ui: &mut Ui, c: &Choice, hand: &mut Hand) {
    let label = ui.label(RichText::new(&c.label).color(theme::MUTED));
    let shown = c.options.get(c.chosen).map_or("", |a| &a.label);
    let combo = ComboBox::from_id_salt(&c.label)
        .width(190.0)
        .selected_text(shown);
    let response = combo.show_ui(ui, |ui| {
        for (i, a) in c.options.iter().enumerate() {
            if ui.selectable_label(i == c.chosen, &a.label).clicked() && i != c.chosen {
                hand.act(a);
            }
        }
    });
    let response = response.response.labelled_by(label.id);
    if !c.hint.is_empty() {
        label.on_hover_text(&c.hint);
        response.on_hover_text(&c.hint);
    }
}

fn bar(ui: &mut Ui, b: &Bar) {
    let response = ui.horizontal(|ui| {
        let width = 150.0f32.min(ui.available_width() * 0.5);
        ui.allocate_ui_with_layout(
            egui::vec2(width, 18.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(width);
                ui.label(RichText::new(&b.label).color(theme::MUTED));
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(44.0, 18.0),
            Layout::right_to_left(Align::Center),
            |ui| ui.label(RichText::new(&b.text).strong().color(theme::tone(b.tone))),
        );
        let share = |n: i32| n as f32 / b.max.max(1) as f32;
        let color = theme::tone(b.tone);
        let most = if b.sure < b.value { 0.3 } else { 0.75 };
        let bar = ProgressBar::new(share(b.value)).fill(color.gamma_multiply(most));
        let mut rect = ui.add(bar.desired_height(7.0).corner_radius(2.0)).rect;
        if b.sure < b.value {
            rect.set_width(rect.width() * share(b.sure));
            ui.painter()
                .rect_filled(rect, 2.0, color.gamma_multiply(0.75));
        }
    });
    if !b.hint.is_empty() {
        response.response.on_hover_text(&b.hint);
    }
}

/// The rows in the order asked for: as they come when nothing is.
fn sorted(t: &Table, sort: Option<(usize, bool)>) -> Vec<usize> {
    let mut order: Vec<usize> = (0..t.rows.len()).collect();
    if let Some((column, down)) = sort.filter(|(c, _)| *c < t.columns.len()) {
        order.sort_by(|&a, &b| {
            let (a, b) = (&t.rows[a][column], &t.rows[b][column]);
            let by = match (a.key, b.key) {
                (Some(a), Some(b)) => a.cmp(&b),
                // what has no figure stays last whichever way
                (Some(_), None) => return Ordering::Less,
                (None, Some(_)) => return Ordering::Greater,
                (None, None) => a.text.to_lowercase().cmp(&b.text.to_lowercase()),
            };
            if down { by.reverse() } else { by }
        });
    }
    order
}

/// Room for the widest text of a column. Only its longest texts are measured: the others are
/// narrower, or nearly so.
fn width(ui: &Ui, t: &Table, column: usize) -> f32 {
    let title = &t.columns[column].title;
    let longest = t.rows.iter().map(|r| r[column].text.chars().count()).max();
    let longest = longest.unwrap_or(0);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let measure = |text: &str| {
        let text = text.to_owned();
        let galley = ui
            .painter()
            .layout_no_wrap(text, font.clone(), Color32::WHITE);
        galley.size().x
    };
    let long = t.rows.iter().map(|r| &r[column].text);
    let long = long
        .filter(|text| text.chars().count() + 2 >= longest)
        .take(MEASURED);
    // the arrow of the sort goes after the title
    let title = if title.is_empty() {
        0.0
    } else {
        measure(title) + 16.0
    };
    long.map(|text| measure(text)).fold(title, f32::max) + 10.0
}

fn table(ui: &mut Ui, t: &Table, hand: &mut Hand) {
    if t.rows.is_empty() {
        ui.label(RichText::new("Rien à afficher").color(theme::MUTED));
        return;
    }
    let mut sort = hand.sorts.get(&t.name).copied();
    let order = sorted(t, sort);
    let widths: Vec<f32> = (0..t.columns.len()).map(|i| width(ui, t, i)).collect();
    ScrollArea::horizontal().id_salt(&t.name).show(ui, |ui| {
        let mut builder = TableBuilder::new(ui)
            .id_salt(&t.name)
            .striped(true)
            .vscroll(false)
            .cell_layout(Layout::left_to_right(Align::Center));
        for width in widths {
            builder = builder.column(Column::exact(width));
        }
        let header = builder.header(ROW + 2.0, |mut header| {
            for (i, c) in t.columns.iter().enumerate() {
                header.col(|ui| {
                    if c.title.is_empty() {
                        return;
                    }
                    let arrow = match sort {
                        Some((at, true)) if at == i => " ▼",
                        Some((at, false)) if at == i => " ▲",
                        _ => "",
                    };
                    let text = RichText::new(format!("{}{arrow}", c.title)).color(theme::MUTED);
                    let title = Label::new(text).sense(Sense::click()).selectable(false);
                    let add = |ui: &mut Ui| ui.add(title.wrap_mode(TextWrapMode::Extend));
                    let response = if c.number { right(ui, add) } else { add(ui) };
                    if response.clicked() {
                        sort = Some(match sort {
                            Some((at, down)) if at == i => (i, !down),
                            _ => (i, c.number),
                        });
                    }
                    if !c.hint.is_empty() {
                        response.on_hover_text(c.hint.as_ref());
                    }
                });
            }
        });
        header.body(|body| {
            body.rows(ROW, order.len(), |mut row| {
                let at = order[row.index()];
                row.set_selected(t.marked.contains(&at));
                for (c, column) in t.rows[at].iter().zip(&t.columns) {
                    row.col(|ui| {
                        if column.number {
                            right(ui, |ui| cell(ui, c, hand, false));
                        } else {
                            cell(ui, c, hand, false);
                        }
                    });
                }
            });
        });
    });
    if let Some(sort) = sort {
        hand.sorts.insert(t.name.clone(), sort);
    }
}

fn right<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_layout(Layout::right_to_left(Align::Center), add)
        .inner
}

fn form(ui: &mut Ui, f: &Form, hand: &mut Hand) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(RichText::new(&f.title).strong());
        let start = || f.fields.iter().map(|f| f.value).collect();
        let values = hand
            .forms
            .entry(format!("{:?}", f.make))
            .or_insert_with(start);
        Grid::new("form").num_columns(3).show(ui, |ui| {
            for (field, value) in f.fields.iter().zip(values.iter_mut()) {
                let label = ui.label(RichText::new(field.label.as_ref()).color(theme::MUTED));
                let speed = match field.unit {
                    Unit::Money => (*value as f64 / 100.0).max(1.0),
                    Unit::Seasons => 0.05,
                };
                let drag = DragValue::new(value)
                    .range(field.min..=field.max)
                    .speed(speed);
                ui.add(drag).labelled_by(label.id);
                if field.unit == Unit::Money {
                    ui.label(RichText::new(money(*value)).color(theme::MUTED));
                }
                ui.end_row();
            }
        });
        let intent = f.make.intent(values);
        let act = Act::send(f.submit.clone(), intent).blocked(f.blocked.clone());
        ui.horizontal(|ui| button(ui, &act, hand));
    });
}

fn look(ui: &mut Ui, s: &Search, hand: &mut Hand) {
    let mut text = hand.look.clone().unwrap_or_else(|| s.text.clone());
    ui.horizontal(|ui| {
        let label = ui.label(RichText::new("Nom").color(theme::MUTED));
        let edit = TextEdit::singleline(&mut text)
            .hint_text("joueur ou club")
            .desired_width(260.0);
        let response = ui.add(edit).labelled_by(label.id);
        let entered = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ui.button("Chercher").clicked() || entered {
            let next = Search {
                text: text.trim().to_owned(),
                ..s.clone()
            };
            hand.done.push(Do::Open(Screen::Search(next)));
        }
    });
    hand.look = Some(text);
}

#[cfg(test)]
mod tests {
    use ofm_view::view::Column;

    use super::*;

    #[test]
    fn a_table_sorts_figures_by_value_and_keeps_the_empty_ones_last() {
        let row = |key: Option<i64>, text: &str| {
            vec![Cell {
                key,
                ..Cell::new(text)
            }]
        };
        let t = Table {
            name: "t".into(),
            columns: vec![Column::number("n")],
            rows: vec![
                row(Some(9), "9"),
                row(None, "—"),
                row(Some(100), "100"),
                row(Some(-1), "−1"),
            ],
            marked: Vec::new(),
        };
        assert_eq!(sorted(&t, None), [0, 1, 2, 3]);
        assert_eq!(sorted(&t, Some((0, true))), [2, 0, 3, 1]);
        assert_eq!(sorted(&t, Some((0, false))), [3, 0, 2, 1]);
        assert_eq!(sorted(&t, Some((4, false))), [0, 1, 2, 3]);
    }
}

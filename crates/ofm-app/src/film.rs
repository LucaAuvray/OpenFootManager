//! Shows a match from above: the ball where the trace has it, the players around their places.

use eframe::egui::{
    self, Align2, Button, Color32, FontId, Key, RichText, ScrollArea, Sense, Slider, Stroke, Ui,
    vec2,
};
use ofm_view::view::{Film, Frame};

use crate::pitch::Ground;
use crate::theme;

/// Half-seconds shown around what matters, when only that is shown.
const LEAD: f32 = 24.0;
const TAIL: f32 = 10.0;
const SPEEDS: [(f32, &str); 4] = [(4.0, "×2"), (10.0, "×5"), (30.0, "×15"), (120.0, "×60")];

pub struct Projector {
    /// Half-seconds since the kick-off; none until the film is shown.
    clock: Option<f32>,
    playing: bool,
    speed: usize,
    /// Only what matters.
    brief: bool,
}

impl Default for Projector {
    fn default() -> Projector {
        Projector {
            clock: None,
            playing: false,
            speed: 1,
            brief: true,
        }
    }
}

impl Projector {
    /// The next moment shown from `clock`: itself, or the start of the next thing that matters.
    fn next(&self, film: &Film, clock: f32) -> f32 {
        if !self.brief {
            return clock;
        }
        let ahead = film.frames.iter().filter(|f| f.big).map(|f| f.clock as f32);
        let end = film.frames.last().map_or(0.0, |f| f.clock as f32);
        ahead
            .into_iter()
            .find(|t| t + TAIL >= clock)
            .map_or(end, |t| clock.max(t - LEAD))
    }

    /// What is under the film is about another moment than the one it shows.
    pub fn hides(&self, film: &Film) -> bool {
        let stands = self.clock.unwrap_or(0.0) as u32;
        (film.live).is_some_and(|live| self.playing || u32::from(live) != stands)
    }

    /// Goes on for `by` half-seconds, up to the next moment left to the coach.
    fn advance(&mut self, film: &Film, from: f32, by: f32, end: f32) -> f32 {
        let to = self.next(film, from + by).min(end);
        let mut stops = film.frames.iter().filter(|f| f.pause);
        let stop = stops
            .find(|f| f.clock as f32 > from)
            .map_or(end, |f| f.clock as f32);
        self.playing = to < stop;
        to.min(stop)
    }

    /// Gives the moment a match being played has just stopped at.
    pub fn show(&mut self, ui: &mut Ui, film: &Film) -> Option<u16> {
        let end = film.frames.last()?.clock as f32;
        let mut clock = (self.clock).unwrap_or(film.live.map_or(0.0, f32::from));
        let was_playing = self.playing;
        if self.playing {
            let step = ui.input(|i| i.stable_dt).min(0.1) * SPEEDS[self.speed].0;
            clock = self.advance(film, clock, step, end);
            ui.ctx().request_repaint();
        }
        let live = film.live.is_some();
        let free = ui.memory(|m| m.focused().is_none());
        let mut toggled = live && free && ui.input(|i| i.key_pressed(Key::Space));
        let seen = film.frames.partition_point(|f| f.clock as f32 <= clock);
        // at a pause, what the coach decides comes first
        let paused = (film.frames.iter()).position(|f| f.pause && f.clock as f32 == clock);
        let at = paused.unwrap_or(seen.max(1) - 1);
        let now = &film.frames[at];
        ui.horizontal(|ui| {
            let over = clock >= end && !film.more;
            let label = match (self.playing, over) {
                (true, _) => "Pause",
                (false, true) if live => "Match terminé",
                (false, true) => "Revoir",
                (false, false) if live && clock > 0.0 => "Voir la suite",
                (false, false) => "Voir le match",
            };
            let button = ui.add_enabled(!(live && over), Button::new(label));
            toggled |= button.clicked();
            if toggled && !(live && over) {
                if over {
                    clock = 0.0;
                }
                self.playing = !self.playing;
            }
            for (i, (_, name)) in SPEEDS.iter().enumerate() {
                ui.selectable_value(&mut self.speed, i, *name);
            }
            theme::check(ui, &mut self.brief, "Temps forts seulement");
            if !live {
                let slider = Slider::new(&mut clock, 0.0..=end).show_value(false);
                ui.add(slider).on_hover_text("Moment du match");
            }
            ui.label(RichText::new(&now.minute).color(theme::MUTED));
        });
        let score = format!(
            "{}  {} - {}  {}",
            film.teams[0], now.score.0, now.score.1, film.teams[1]
        );
        let wide = ui.available_width() > 900.0;
        let pitch = if wide {
            ui.available_width() * 0.62
        } else {
            ui.available_width()
        };
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(pitch, pitch * 0.62), Sense::hover());
            paint(ui, film, at, clock, rect);
            if wide {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&score).size(18.0).strong());
                    commentary(ui, film, at, pitch * 0.62 - 34.0);
                });
            }
        });
        if !wide {
            ui.label(RichText::new(&score).size(18.0).strong());
            commentary(ui, film, at, 120.0);
        }
        if live && !self.playing {
            clock = clock.floor();
        }
        self.clock = Some(clock);
        (live && was_playing && !self.playing).then_some(clock as u16)
    }
}

fn paint(ui: &Ui, film: &Film, at: usize, clock: f32, rect: egui::Rect) {
    let ground = Ground {
        rect,
        upright: false,
    };
    let painter = ui.painter().with_clip_rect(rect);
    ground.paint(&painter);
    let now = &film.frames[at];
    let ball = ball(film, at, clock);
    let radius = (ground.scale() * 1.5).max(5.0);
    for (side, places) in film.places.iter().enumerate() {
        let [r, g, b] = film.colors[side];
        let shirt = Color32::from_rgb(r, g, b);
        for (i, &(x, y)) in places.iter().enumerate() {
            // the block follows the ball, the goalkeeper hardly
            let pull = if i == 0 { 0.04 } else { 0.42 };
            let mut x = f32::from(x) / 2.0 + (ball.0 - 52.5) * pull;
            let mut y = f32::from(y) / 2.0 + (ball.1 - 34.0) * pull * 0.6;
            let has_it = usize::from(now.team) == side && usize::from(now.actor) == i;
            if has_it {
                (x, y) = (f32::from(now.from.0) / 2.0, f32::from(now.from.1) / 2.0);
            }
            let centre = ground.at(x.clamp(1.0, 104.0), y.clamp(1.0, 67.0));
            painter.circle(centre, radius, shirt, Stroke::new(1.0, Color32::BLACK));
            if has_it {
                let name = centre - vec2(0.0, radius + 8.0);
                let font = FontId::proportional(13.0);
                painter.text(name, Align2::CENTER_CENTER, &now.name, font, Color32::WHITE);
            }
        }
    }
    let ball = ground.at(ball.0, ball.1);
    painter.circle(
        ball,
        radius * 0.45,
        Color32::WHITE,
        Stroke::new(1.0, Color32::BLACK),
    );
}

/// Where the ball is, in metres: on its way from one event to the next.
fn ball(film: &Film, at: usize, clock: f32) -> (f32, f32) {
    let now = &film.frames[at];
    let until = film.frames.get(at + 1).map_or(now.clock + 2, |f| f.clock) as f32;
    let start = now.clock as f32;
    let gone = ((clock - start) / (until - start).max(1.0)).clamp(0.0, 1.0);
    let mid = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * gone) / 2.0;
    (mid(now.from.0, now.to.0), mid(now.from.1, now.to.1))
}

fn commentary(ui: &mut Ui, film: &Film, at: usize, height: f32) {
    let told = |f: &&Frame| f.text.is_some();
    ScrollArea::vertical()
        .id_salt("told")
        .max_height(height)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for f in film.frames[..=at].iter().rev().filter(told).take(40) {
                let text = format!("{}  {}", f.minute, f.text.as_deref().unwrap_or_default());
                let color = if f.big { theme::TEXT } else { theme::MUTED };
                ui.label(RichText::new(text).color(color));
            }
        });
}

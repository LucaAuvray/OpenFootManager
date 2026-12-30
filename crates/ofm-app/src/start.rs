//! The first screen: take up a game again, or begin one.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::{ComboBox, Grid, RichText, TextEdit, Ui};
use ofm_content::{Found, installed};
use ofm_play::{CONTENTS, Invite, LINK, Order};
use ofm_world::WorldSize;

use crate::theme;

/// Mistakes of a content shown under it.
const MISTAKES: usize = 3;

/// What is asked for on the first screen.
pub enum Wish {
    Play(Order),
    /// The workshop, on this folder of contents.
    Make(PathBuf),
}

const SIZES: [(WorldSize, &str, &str); 3] = [
    (
        WorldSize::Demo,
        "Petit",
        "1 nation, 24 clubs : pour essayer",
    ),
    (WorldSize::Standard, "Normal", "8 nations, 500 clubs"),
    (
        WorldSize::Full,
        "Complet",
        "40 nations, 6 000 clubs : demande une bonne machine",
    ),
];

pub struct Start {
    folder: PathBuf,
    /// The games found, the latest first.
    games: Vec<(PathBuf, String)>,
    pub name: String,
    size: usize,
    seed: String,
    /// To join the game of someone else.
    invite: String,
    contents: Vec<Found>,
    /// The ids of those the new game is made with.
    chosen: BTreeSet<String>,
}

impl Start {
    pub fn new(folder: PathBuf) -> Start {
        let mut start = Start {
            folder,
            games: Vec::new(),
            name: String::new(),
            size: 1,
            seed: String::new(),
            invite: String::new(),
            contents: Vec::new(),
            chosen: BTreeSet::new(),
        };
        start.refresh();
        start
    }

    pub fn refresh(&mut self) {
        let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
        // the folder does not exist before the first game
        for entry in std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "ofm" || e == LINK) {
                let on = entry.metadata().and_then(|m| m.modified());
                found.push((on.unwrap_or(UNIX_EPOCH), path));
            }
        }
        found.sort_by(|a, b| b.cmp(a));
        let name = |p: &PathBuf| {
            p.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        self.games = found
            .into_iter()
            .map(|(_, p)| (p.clone(), name(&p)))
            .collect();
        self.contents = installed(&self.folder.join(CONTENTS));
        let ids = || (self.contents.iter()).filter_map(|c| c.pack.as_ref().ok());
        (self.chosen).retain(|id| ids().any(|p| p.manifest.id == *id));
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<Wish> {
        let mut wish = None;
        ui.add_space(24.0);
        ui.label(RichText::new("OpenFootManager").size(34.0).strong());
        ui.label(RichText::new("Jeu de gestion de football libre").color(theme::MUTED));
        ui.add_space(18.0);
        if !self.games.is_empty() {
            ui.label(RichText::new("Reprendre").size(18.0).strong());
            for (path, name) in &self.games {
                if ui.button(name).clicked() {
                    wish = Some(Wish::Play(Order::Load(path.clone())));
                }
            }
            ui.add_space(18.0);
        }
        ui.horizontal(|ui| {
            let label = ui.label("Votre nom");
            let edit = TextEdit::singleline(&mut self.name).hint_text("Prénom Nom");
            ui.add(edit).labelled_by(label.id);
        });
        ui.add_space(18.0);
        ui.label(RichText::new("Nouvelle partie").size(18.0).strong());
        Grid::new("new")
            .num_columns(2)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                let label = ui.label("Monde");
                let (_, name, what) = SIZES[self.size];
                let combo = ComboBox::from_id_salt("size")
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        for (i, (_, name, what)) in SIZES.iter().enumerate() {
                            ui.selectable_value(&mut self.size, i, *name)
                                .on_hover_text(*what);
                        }
                    });
                combo.response.labelled_by(label.id);
                ui.end_row();
                ui.label("");
                ui.label(RichText::new(what).color(theme::MUTED));
                ui.end_row();
                let label = ui.label("Graine");
                let edit = TextEdit::singleline(&mut self.seed).hint_text("au hasard");
                ui.add(edit)
                    .labelled_by(label.id)
                    .on_hover_text("La même graine donne le même monde");
                ui.end_row();
            });
        ui.add_space(8.0);
        if self.contents(ui) {
            wish = Some(Wish::Make(self.folder.join(CONTENTS)));
        }
        ui.add_space(8.0);
        let seed = match self.seed.trim() {
            "" => Ok(SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as u64)),
            typed => typed
                .parse::<u64>()
                .map_err(|_| "La graine est un nombre entier"),
        };
        let ready = match (&seed, self.name.trim()) {
            (Err(why), _) => Err(*why),
            (_, "") => Err("Donnez votre nom"),
            (Ok(seed), _) => Ok(*seed),
        };
        let button = ui.add_enabled(ready.is_ok(), eframe::egui::Button::new("Commencer"));
        if let Err(why) = ready {
            ui.label(RichText::new(why).color(theme::MUTED));
        }
        if button.clicked()
            && let Ok(seed) = ready
        {
            let contents = self.contents.iter().filter_map(|c| c.pack.as_ref().ok());
            let chosen = contents.filter(|p| self.chosen.contains(&p.manifest.id));
            wish = Some(Wish::Play(Order::New {
                size: SIZES[self.size].0,
                seed,
                file: free_file(&self.folder, &self.name, "ofm"),
                contents: chosen.cloned().collect(),
            }));
        }
        ui.add_space(18.0);
        self.join(ui).or(wish)
    }

    /// The game of someone else.
    fn join(&mut self, ui: &mut Ui) -> Option<Wish> {
        ui.label(RichText::new("Rejoindre une partie").size(18.0).strong());
        let join = ui.horizontal(|ui| {
            let label = ui.label("Invitation");
            let edit = TextEdit::singleline(&mut self.invite)
                .hint_text("adresse:port/clé, envoyée par l'hôte")
                .desired_width(460.0);
            ui.add(edit).labelled_by(label.id);
            ui.button("Rejoindre").clicked()
        });
        let invite = self.invite.parse::<Invite>();
        let why = match &invite {
            _ if self.invite.trim().is_empty() => return None,
            Err(why) => why,
            Ok(_) if self.name.trim().is_empty() => "Donnez votre nom",
            Ok(_) => "",
        };
        if !why.is_empty() {
            ui.label(RichText::new(why).color(theme::MUTED));
        }
        let ready = join.inner && why.is_empty();
        let invite = invite.ok().filter(|_| ready)?;
        self.invite.clear();
        let online = format!("{} en ligne", self.name);
        Some(Wish::Play(Order::Join {
            invite,
            name: self.name.clone(),
            file: free_file(&self.folder, &online, LINK),
        }))
    }

    /// What was installed, to be ticked; true when the workshop is asked for.
    fn contents(&mut self, ui: &mut Ui) -> bool {
        ui.label(RichText::new("Contenus").strong());
        let mut again = false;
        for found in &self.contents {
            match &found.pack {
                Ok(pack) => {
                    let m = &pack.manifest;
                    let mut on = self.chosen.contains(&m.id);
                    let text = format!("{} {}", m.name, m.version);
                    let ticked = theme::check(ui, &mut on, &text).on_hover_text(&m.description);
                    if ticked.changed() && on {
                        self.chosen.insert(m.id.clone());
                    } else if ticked.changed() {
                        self.chosen.remove(&m.id);
                    }
                }
                Err(problems) => {
                    let name = found.path.file_name().unwrap_or_default();
                    let count = problems.len();
                    let text = format!("{} : {count} erreur(s)", name.to_string_lossy());
                    ui.label(RichText::new(text).color(theme::BAD));
                    for p in problems.iter().take(MISTAKES) {
                        ui.label(RichText::new(p.to_string()).color(theme::MUTED));
                    }
                }
            }
        }
        if self.contents.is_empty() {
            let folder = self.folder.join(CONTENTS);
            let text = format!("Aucun : ils se posent dans {}", folder.display());
            ui.label(RichText::new(text).color(theme::MUTED));
        }
        let make = ui.horizontal(|ui| {
            again = ui.button("Actualiser").clicked();
            ui.button("Ouvrir l'atelier").clicked()
        });
        if again {
            self.refresh();
        }
        make.inner
    }
}

/// A file named after him that is not another game.
fn free_file(folder: &Path, name: &str, kind: &str) -> PathBuf {
    let plain = |c: char| if c.is_alphanumeric() { c } else { ' ' };
    let words: String = name.chars().map(plain).collect();
    let mut stem = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if stem.is_empty() {
        stem = "Partie".into();
    }
    let named = |n: u32| match n {
        1 => folder.join(format!("{stem}.{kind}")),
        n => folder.join(format!("{stem} {n}.{kind}")),
    };
    (1..)
        .map(named)
        .find(|p| !p.exists())
        .expect("some number is free")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_game_never_takes_the_file_of_another() {
        let folder = std::env::temp_dir().join(format!("ofm-app-names-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let first = free_file(&folder, "Zoé ../ L'Été", "ofm");
        assert_eq!(first, folder.join("Zoé L Été.ofm"));
        std::fs::write(&first, "").unwrap();
        assert_eq!(
            free_file(&folder, "Zoé L Été", "ofm"),
            folder.join("Zoé L Été 2.ofm")
        );
        assert_eq!(free_file(&folder, "...", "ofm"), folder.join("Partie.ofm"));
        let mut start = Start::new(folder.clone());
        assert_eq!(start.games.len(), 1);
        std::fs::remove_file(&first).unwrap();
        start.refresh();
        assert!(start.games.is_empty());
        std::fs::remove_dir(&folder).unwrap();
    }
}

//! The workshop: where contents are made and changed. It works on a draft; only « Enregistrer » writes.

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Button, ComboBox, DragValue, Grid, Layout, Response, RichText, ScrollArea,
    TextEdit, Ui,
};
use egui_extras::{Column, TableBuilder};
use ofm_content::{
    API_VERSION, DivisionFile, Draft, Files, NationFile, Pack, Problem, Sheet, archive, attributes,
    find, plain, read, write_dir,
};
use ofm_view::person::attr_text;

use crate::theme;

/// The folder of the files to give to others, under that of the contents.
const SHARED: &str = "partage";
/// Problems shown at once: the first ones often cause the others.
const PROBLEMS: usize = 50;
const ROW: f32 = 24.0;

const POSITIONS: [(&str, &str); 9] = [
    ("goalkeeper", "Gardien"),
    ("centre_back", "Défenseur central"),
    ("full_back", "Latéral"),
    ("defensive_mid", "Milieu défensif"),
    ("central_mid", "Milieu central"),
    ("wide_mid", "Milieu latéral"),
    ("attacking_mid", "Milieu offensif"),
    ("winger", "Ailier"),
    ("striker", "Buteur"),
];
const TEAMS: [(&str, &str); 2] = [("", "Première"), ("under19", "Moins de 19 ans")];
const FEET: [(&str, &str); 4] = [
    ("", INVENTED),
    ("right", "Droit"),
    ("left", "Gauche"),
    ("both", "Les deux"),
];

const SCRIPT: &str = r#"// Les fonctions qu'un greffon peut appeler sont décrites dans docs/CONTENT-FORMAT.md.

fn screens() {
    [#{ id: "ecran", title: "Mon écran" }]
}

fn screen(id, arg) {
    [
        #{ heading: "Bonjour" },
        #{ lines: ["Nous sommes le " + date_text(today()) + "."] },
    ]
}
"#;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Content,
    Nations,
    Clubs,
    Players,
    Rules,
    Scripts,
}

const TABS: [(Tab, &str); 6] = [
    (Tab::Content, "Contenu"),
    (Tab::Nations, "Pays"),
    (Tab::Clubs, "Clubs"),
    (Tab::Players, "Joueurs"),
    (Tab::Rules, "Règles"),
    (Tab::Scripts, "Greffons"),
];

/// A content of the folder, by what can be done with it.
enum Item {
    /// A folder, and its name.
    Change(PathBuf, String),
    /// One file: it has to be unpacked first.
    Unpack(PathBuf, String),
    Broken(PathBuf, Vec<Problem>),
}

pub struct Workshop {
    folder: PathBuf,
    data: PathBuf,
    /// The rules of the game, by path in a content.
    rules: Files,
    items: Vec<Item>,
    name: String,
    open: Option<Open>,
    said: Vec<(bool, String)>,
}

/// A content being changed.
struct Open {
    home: PathBuf,
    draft: Draft,
    tab: Tab,
    /// The row shown under each table.
    nation: usize,
    club: usize,
    player: usize,
    /// Text looked for in the tables.
    filter: String,
    /// Files shown in their tabs.
    rule: String,
    script: String,
    /// The name of the next file.
    new_name: String,
    problems: Vec<Problem>,
    /// Asked to leave with changes not saved.
    leaving: bool,
}

impl Workshop {
    pub fn new(folder: PathBuf, data: PathBuf) -> Workshop {
        let rules = read(&data).unwrap_or_default().into_iter();
        let rules = rules.map(|(path, text)| (format!("rules/{path}"), text));
        let mut workshop = Workshop {
            rules: rules.collect(),
            folder,
            data,
            items: Vec::new(),
            name: String::new(),
            open: None,
            said: Vec::new(),
        };
        workshop.refresh();
        workshop
    }

    fn refresh(&mut self) {
        let item = |path: PathBuf, pack: Result<Pack, Vec<Problem>>| {
            if path.is_dir() {
                // one with mistakes opens all the same, as long as a form can show it
                let files = read(&path).map_err(|p| vec![p]);
                match files.and_then(Draft::open) {
                    Ok(draft) => Item::Change(path, draft.manifest.name),
                    Err(problems) => Item::Broken(path, problems),
                }
            } else {
                match pack {
                    Ok(pack) => Item::Unpack(path, pack.manifest.name),
                    Err(problems) => Item::Broken(path, problems),
                }
            }
        };
        let found = find(&self.folder).into_iter();
        self.items = found.map(|f| item(f.path, f.pack)).collect();
    }

    /// True when he leaves the workshop.
    pub fn show(&mut self, ui: &mut Ui) -> bool {
        let quit = if self.open.is_some() {
            self.content(ui);
            false
        } else {
            self.list(ui)
        };
        self.leave(ui);
        quit
    }

    /// Whether the window may be closed now; asks him what to do of his changes otherwise.
    pub fn may_close(&mut self) -> bool {
        match &mut self.open {
            Some(open) if !open.draft.is_saved() => {
                open.leaving = true;
                false
            }
            _ => true,
        }
    }

    fn told(&self, ui: &mut Ui) {
        for (good, text) in &self.said {
            let color = if *good { theme::GOOD } else { theme::BAD };
            ui.label(RichText::new(text).color(color));
        }
    }

    fn list(&mut self, ui: &mut Ui) -> bool {
        ui.add_space(24.0);
        ui.label(RichText::new("Atelier").size(28.0).strong());
        let what = "Un contenu ajoute des pays, des clubs, des joueurs, des règles ou des écrans. \
                    Ce que vous ne dites pas, le jeu l'invente.";
        ui.label(RichText::new(what).color(theme::MUTED));
        ui.add_space(12.0);
        let (mut change, mut unpack) = (None, None);
        for item in &self.items {
            match item {
                Item::Change(path, name) => {
                    if ui.button(format!("Modifier {name}")).clicked() {
                        change = Some(path.clone());
                    }
                }
                Item::Unpack(path, name) => {
                    let button = ui.button(format!("Déballer {name}"));
                    let hint = "En fait un dossier, que l'on peut modifier";
                    if button.on_hover_text(hint).clicked() {
                        unpack = Some(path.clone());
                    }
                }
                Item::Broken(path, problems) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let text = format!("{name} ne s'ouvre pas :");
                    ui.label(RichText::new(text).color(theme::BAD));
                    for p in problems.iter().take(PROBLEMS) {
                        ui.label(RichText::new(p.to_string()).color(theme::MUTED));
                    }
                }
            }
        }
        if let Some(path) = change {
            self.change(path);
        }
        if let Some(path) = unpack {
            self.unpack(&path);
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            field(ui, "Nouveau contenu", &mut self.name, "son nom");
            let ready = !self.name.trim().is_empty();
            if ui.add_enabled(ready, Button::new("Créer")).clicked() {
                self.create();
            }
        });
        self.told(ui);
        ui.add_space(18.0);
        ui.button("Quitter l'atelier").clicked()
    }

    fn change(&mut self, home: PathBuf) {
        self.said.clear();
        let files = read(&home).map_err(|p| vec![p]);
        match files.and_then(Draft::open) {
            Ok(draft) => self.open = Some(Open::new(home, draft)),
            Err(problems) => {
                let told = problems.iter().map(|p| (false, p.to_string()));
                self.said = told.collect();
                self.refresh();
            }
        }
    }

    /// A folder of its own for a content, unless something is already there.
    fn home(&mut self, name: &str) -> Option<PathBuf> {
        let home = self.folder.join(plain(name));
        if home.exists() {
            let text = format!("{} existe déjà", home.display());
            self.said = vec![(false, text)];
            return None;
        }
        Some(home)
    }

    fn create(&mut self) {
        let name = self.name.trim().to_owned();
        if let Some(home) = self.home(&name) {
            self.said.clear();
            self.name.clear();
            self.open = Some(Open::new(home, Draft::new(&name)));
        }
    }

    fn unpack(&mut self, path: &Path) {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let Some(home) = self.home(&stem) else {
            return;
        };
        let written = read(path).and_then(|files| write_dir(&home, &Files::new(), &files));
        self.said = vec![match written {
            Ok(()) => (true, format!("Déballé dans {}", home.display())),
            Err(problem) => (false, problem.to_string()),
        }];
        self.refresh();
    }

    fn content(&mut self, ui: &mut Ui) {
        let Some(open) = &mut self.open else {
            return;
        };
        let mut said = None;
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&open.draft.manifest.name).size(22.0).strong());
            ui.add_space(12.0);
            if ui.button("Vérifier").clicked() {
                open.problems = open.draft.check(&self.data);
                said = Some(match open.problems.len() {
                    0 => (true, "Aucune erreur : le contenu est prêt à jouer".into()),
                    n => (false, format!("{n} erreur(s) à corriger")),
                });
            }
            if ui.button("Enregistrer").clicked() {
                said = Some(open.save());
            }
            let hint = "En fait un seul fichier, à donner à d'autres";
            if ui.button("Partager").on_hover_text(hint).clicked() {
                said = Some(open.share(&self.folder.join(SHARED), &self.data));
            }
            close = ui.button("Fermer le contenu").clicked();
        });
        ui.horizontal_wrapped(|ui| {
            for (tab, name) in TABS {
                if ui.selectable_label(open.tab == tab, name).clicked() {
                    open.tab = tab;
                    open.filter.clear();
                    open.new_name.clear();
                }
            }
        });
        ui.separator();
        match open.tab {
            Tab::Content => open.manifest(ui),
            Tab::Nations => open.nations(ui, &self.rules),
            Tab::Clubs => open.clubs(ui),
            Tab::Players => open.players(ui),
            Tab::Rules => open.rules(ui, &self.rules),
            Tab::Scripts => open.scripts(ui),
        }
        ui.add_space(12.0);
        if let Some(said) = said {
            self.said = vec![said];
        }
        self.told(ui);
        if let Some(open) = &self.open {
            for p in open.problems.iter().take(PROBLEMS) {
                ui.label(RichText::new(p.to_string()).color(theme::BAD));
            }
        }
        if close && self.may_close() {
            self.close();
        }
    }

    fn close(&mut self) {
        self.open = None;
        self.said.clear();
        self.refresh();
    }

    /// Asks what to do of the changes that are not saved.
    fn leave(&mut self, ui: &mut Ui) {
        let Some(open) = self.open.as_mut().filter(|o| o.leaving) else {
            return;
        };
        let text = format!("« {} » n'est pas enregistré.", open.draft.manifest.name);
        let (mut stay, mut drop, mut save) = (false, false, false);
        let modal = egui::Modal::new(egui::Id::unique("leave")).show(ui.ctx(), |ui| {
            ui.set_max_width(460.0);
            ui.label(text);
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                save = ui.button("Enregistrer et fermer").clicked();
                drop = ui.button("Abandonner les changements").clicked();
                stay = ui.button("Continuer à modifier").clicked();
            });
        });
        open.leaving = !(stay || drop || save || modal.should_close());
        let saved = save.then(|| open.save());
        if drop || saved.as_ref().is_some_and(|(good, _)| *good) {
            self.close();
        } else if let Some(said) = saved {
            self.said = vec![said];
        }
    }
}

impl Open {
    fn new(home: PathBuf, draft: Draft) -> Open {
        Open {
            home,
            draft,
            tab: Tab::Content,
            nation: 0,
            club: 0,
            player: 0,
            filter: String::new(),
            rule: String::new(),
            script: String::new(),
            new_name: String::new(),
            problems: Vec::new(),
            leaving: false,
        }
    }

    fn save(&mut self) -> (bool, String) {
        match self.draft.save(&self.home) {
            Ok(()) => (true, format!("Enregistré dans {}", self.home.display())),
            Err(problem) => (false, problem.to_string()),
        }
    }

    fn share(&mut self, folder: &Path, data: &Path) -> (bool, String) {
        self.problems = self.draft.check(data);
        if !self.problems.is_empty() {
            let text = "Un contenu avec des erreurs ne se partage pas";
            return (false, text.into());
        }
        let file = folder.join(format!("{}.ofmpack", self.draft.manifest.id));
        let bytes = archive(&self.draft.files());
        let written = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&file, bytes));
        match written {
            Ok(()) => (true, format!("Fichier à donner : {}", file.display())),
            Err(e) => (false, format!("{} : {e}", file.display())),
        }
    }

    fn manifest(&mut self, ui: &mut Ui) {
        let m = &mut self.draft.manifest;
        form(ui, "manifest", |ui| {
            row(ui, "Nom", &mut m.name, "");
            row(
                ui,
                "Identifiant",
                &mut m.id,
                "minuscules, chiffres et tirets",
            )
            .on_hover_text("Le sien parmi tous les contenus : à ne plus changer ensuite");
            row(ui, "Version", &mut m.version, "1.0");
            let mut authors = m.authors.join(", ");
            if row(ui, "Auteurs", &mut authors, "séparés par des virgules").changed() {
                m.authors = authors.split(", ").map(str::to_owned).collect();
            }
            row(ui, "Licence", &mut m.license, "");
            let label = ui.label(muted("Description"));
            let text = TextEdit::multiline(&mut m.description).desired_rows(3);
            ui.add(text.desired_width(420.0)).labelled_by(label.id);
            ui.end_row();
        });
        let place = format!("Dossier : {}", self.home.display());
        ui.label(muted(&place));
    }

    fn nations(&mut self, ui: &mut Ui, base: &Files) {
        let nations = &mut self.draft.nations;
        ui.horizontal_wrapped(|ui| {
            for (i, (_, n)) in nations.iter().enumerate() {
                let name = if n.name.is_empty() {
                    "Sans nom"
                } else {
                    &n.name
                };
                if ui.selectable_label(self.nation == i, name).clicked() {
                    self.nation = i;
                }
            }
            if ui.button("Ajouter un pays").clicked() {
                let file = |n: &usize| format!("nations/pays-{n}.toml");
                let free = |n: &usize| nations.iter().all(|(f, _)| *f != file(n));
                let n = (1..).find(free).expect("some number is free");
                let division = |name: &str| DivisionFile {
                    name: name.into(),
                    clubs: 12,
                };
                let nation = NationFile {
                    profile: "compact".into(),
                    calendar: "autumn-spring-break".into(),
                    divisions: vec![division("Division 1"), division("Division 2")],
                    ..NationFile::default()
                };
                nations.push((file(&n), nation));
                self.nation = nations.len() - 1;
            }
        });
        let Some((_, n)) = nations.get_mut(self.nation) else {
            ui.label(muted("Aucun pays : le contenu se joue dans ceux du jeu."));
            return;
        };
        let own = &self.draft.rules;
        let names = |folder: &str| rule_names(base, own, folder);
        form(ui, "nation", |ui| {
            row(ui, "Nom", &mut n.name, "");
            if row(ui, "Code", &mut n.code, "trois lettres").changed() {
                n.code = n.code.to_uppercase();
            }
            pick(ui, "Profil de règles", &mut n.profile, || names("nations"));
            pick(ui, "Calendrier", &mut n.calendar, || names("calendars"));
            ui.label(muted("Force"));
            ui.horizontal(|ui| {
                let mut given = n.strength.is_some();
                let hint = "1 pour le pays le plus fort du monde";
                if theme::check(ui, &mut given, "Donner sa place")
                    .on_hover_text(hint)
                    .changed()
                {
                    n.strength = given.then_some(1);
                }
                if let Some(strength) = &mut n.strength {
                    ui.add(DragValue::new(strength).range(1..=200));
                }
            });
            ui.end_row();
            optional(ui, "Coupe", &mut n.cup);
            optional(ui, "Supercoupe", &mut n.supercup);
            optional(ui, "Coupe de la ligue", &mut n.league_cup);
        });
        ui.label(RichText::new("Divisions, la plus haute d'abord").strong());
        let mut gone = None;
        for (i, d) in n.divisions.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let at = i + 1;
                field(ui, &format!("Division {at}"), &mut d.name, "");
                let label = ui.label(muted("Clubs"));
                ui.add(DragValue::new(&mut d.clubs).range(2..=100))
                    .labelled_by(label.id);
                if ui.button(format!("Retirer la division {at}")).clicked() {
                    gone = Some(i);
                }
            });
        }
        if let Some(i) = gone {
            n.divisions.remove(i);
        }
        if ui.button("Ajouter une division").clicked() {
            n.divisions.push(DivisionFile {
                name: format!("Division {}", n.divisions.len() + 1),
                clubs: 12,
            });
        }
        ui.label(RichText::new("Noms des habitants, un par ligne").strong());
        ui.label(muted("Laissés vides, ils sont inventés."));
        ui.horizontal(|ui| {
            for (title, list) in [
                ("Prénoms", &mut n.first_names),
                ("Noms de famille", &mut n.last_names),
            ] {
                ui.vertical(|ui| {
                    let label = ui.label(muted(title));
                    let mut text = list.join("\n");
                    ScrollArea::vertical()
                        .id_salt(title)
                        .max_height(160.0)
                        .min_scrolled_height(160.0)
                        .show(ui, |ui| {
                            let edit = TextEdit::multiline(&mut text).desired_rows(6);
                            if ui
                                .add(edit.desired_width(240.0))
                                .labelled_by(label.id)
                                .changed()
                            {
                                *list = text.split('\n').map(str::to_owned).collect();
                            }
                        });
                });
            }
        });
        ui.add_space(8.0);
        if ui.button("Retirer ce pays").clicked() {
            nations.remove(self.nation);
            self.nation = 0;
        }
    }

    fn clubs(&mut self, ui: &mut Ui) {
        const SHOWN: [(&str, &str, f32); 6] = [
            ("name", "Nom", 220.0),
            ("nation", "Pays", 60.0),
            ("division", "Division", 70.0),
            ("city", "Ville", 160.0),
            ("capacity", "Places", 80.0),
            ("reputation", "Réputation", 90.0),
        ];
        let sheet = &mut self.draft.clubs;
        if sheet_head(ui, "Ajouter un club", sheet, &mut self.filter) {
            self.club = sheet.add();
            let nation = self.draft.nations.first().map_or("", |(_, n)| &n.code);
            sheet.set(self.club, "nation", nation);
            sheet.set(self.club, "division", "1");
        }
        sheet_table(ui, "clubs", sheet, &SHOWN, &self.filter, &mut self.club);
        let at = self.club;
        if at >= sheet.rows.len() {
            ui.label(muted("Aucun club : ils sont tous inventés."));
            return;
        }
        form(ui, "club", |ui| {
            for (column, label, hint) in [
                ("nation", "Pays (code)", ""),
                ("division", "Division", "1 pour la plus haute"),
                ("name", "Nom", ""),
                ("city", "Ville", INVENTED),
                ("population", "Habitants de la ville", INVENTED),
                ("stadium", "Stade", INVENTED),
                ("capacity", "Places du stade", INVENTED),
                ("reputation", "Réputation", "1 à 10000, inventée"),
                ("color1", "Couleur", "#1a2b3c, inventée"),
                ("color2", "Seconde couleur", "#1a2b3c, inventée"),
            ] {
                value(ui, sheet, at, column, label, hint);
            }
        });
        if ui.button("Retirer ce club").clicked() {
            sheet.rows.remove(at);
        }
    }

    fn players(&mut self, ui: &mut Ui) {
        const SHOWN: [(&str, &str, f32); 7] = [
            ("last_name", "Nom", 170.0),
            ("first_name", "Prénom", 130.0),
            ("nation", "Pays", 60.0),
            ("club", "Club", 200.0),
            ("birth", "Naissance", 100.0),
            ("position", "Poste", 120.0),
            ("level", "Niveau", 70.0),
        ];
        let sheet = &mut self.draft.players;
        if sheet_head(ui, "Ajouter un joueur", sheet, &mut self.filter) {
            // most often of the club being filled
            let (last, clubs) = (sheet.rows.len().checked_sub(1), &self.draft.clubs);
            let first = |column| {
                if clubs.rows.is_empty() {
                    ""
                } else {
                    clubs.get(0, column)
                }
            };
            let of = last.map_or([first("nation"), first("name")], |l| {
                [sheet.get(l, "nation"), sheet.get(l, "club")]
            });
            let of = of.map(str::to_owned);
            self.player = sheet.add();
            sheet.set(self.player, "nation", &of[0]);
            sheet.set(self.player, "club", &of[1]);
        }
        sheet_table(ui, "players", sheet, &SHOWN, &self.filter, &mut self.player);
        let at = self.player;
        if at >= sheet.rows.len() {
            ui.label(muted("Aucun joueur : ils sont tous inventés."));
            return;
        }
        form(ui, "player", |ui| {
            value(ui, sheet, at, "nation", "Pays (code)", "");
            value(ui, sheet, at, "club", "Club", "");
            value(ui, sheet, at, "first_name", "Prénom", "");
            value(ui, sheet, at, "last_name", "Nom", "");
            value(ui, sheet, at, "birth", "Naissance", "AAAA-MM-JJ");
            named(ui, sheet, at, "position", "Poste", &POSITIONS);
            named(ui, sheet, at, "team", "Équipe", &TEAMS);
            value(ui, sheet, at, "level", "Niveau", "1 à 20, inventé");
            value(ui, sheet, at, "potential", "Potentiel", "1 à 20, inventé");
            named(ui, sheet, at, "foot", "Pied", &FEET);
            value(ui, sheet, at, "height", "Taille (cm)", INVENTED);
            value(ui, sheet, at, "weight", "Poids (kg)", INVENTED);
            value(
                ui,
                sheet,
                at,
                "nationality",
                "Nationalité (code)",
                "celle du club",
            );
            value(
                ui,
                sheet,
                at,
                "also",
                "Autres postes",
                "winger:15 striker:12",
            );
        });
        ui.collapsing("Attributs, de 1 à 20", |ui| {
            ui.label(muted("Un attribut laissé vide suit le niveau."));
            form(ui, "attributes", |ui| {
                for (column, attr) in attributes() {
                    value(ui, sheet, at, &column, attr_text(attr), INVENTED);
                }
            });
        });
        if ui.button("Retirer ce joueur").clicked() {
            sheet.rows.remove(at);
        }
    }

    fn rules(&mut self, ui: &mut Ui, base: &Files) {
        ui.label(muted(
            "À droite, écrivez seulement les clés que vous changez : le reste vient du jeu.",
        ));
        let own = &mut self.draft.rules;
        if self.rule.is_empty() {
            let first = own.first().map(|r| &r.0).or(base.keys().next());
            self.rule = first.cloned().unwrap_or_default();
        }
        let mut files: Vec<String> = base.keys().cloned().collect();
        files.extend(
            own.iter()
                .map(|r| r.0.clone())
                .filter(|f| !base.contains_key(f)),
        );
        ui.horizontal(|ui| {
            choose(ui, "Fichier", &mut self.rule, &files, |f| {
                own.iter()
                    .any(|(o, text)| o == f && !text.trim().is_empty())
            });
            let folder = self.rule.rsplit_once('/').map_or("", |(folder, _)| folder);
            if !["rules/nations", "rules/calendars"].contains(&folder) {
                return;
            }
            field(ui, "Le copier sous le nom", &mut self.new_name, "");
            let name = plain(&self.new_name);
            let file = format!("{folder}/{name}.toml");
            let ready = !self.new_name.trim().is_empty() && !files.contains(&file);
            if ui.add_enabled(ready, Button::new("Ajouter")).clicked() {
                let made = own.iter().find(|r| r.0 == self.rule).map(|r| &r.1);
                let text = base.get(&self.rule).or(made).cloned().unwrap_or_default();
                let renamed = text.lines().map(|line| match line.split('=').next() {
                    Some(key) if key.trim() == "name" => format!("name = \"{name}\""),
                    _ => line.to_owned(),
                });
                let text = renamed.collect::<Vec<_>>().join("\n") + "\n";
                own.push((file.clone(), text));
                self.rule = file;
                self.new_name.clear();
            }
        });
        let original = base.get(&self.rule).map(String::as_str);
        let at = own.iter().position(|(file, _)| *file == self.rule);
        let mut text = at.map_or(String::new(), |at| own[at].1.clone());
        ui.columns(2, |sides| {
            let ui = &mut sides[0];
            let label = ui.label(RichText::new("Le jeu").strong());
            let mut shown = original.unwrap_or("Ce fichier n'est que dans votre contenu.");
            code(ui, "original", &mut shown, label.id);
            let ui = &mut sides[1];
            let label = ui.label(RichText::new("Votre contenu").strong());
            if code(ui, "own", &mut text, label.id).changed() {
                match at {
                    Some(at) => own[at].1 = text,
                    None => own.push((self.rule.clone(), text)),
                }
            }
        });
    }

    fn scripts(&mut self, ui: &mut Ui) {
        let scripts = &mut self.draft.scripts;
        let files: Vec<String> = scripts.iter().map(|s| s.0.clone()).collect();
        if !files.contains(&self.script) {
            self.script = files.first().cloned().unwrap_or_default();
        }
        ui.horizontal(|ui| {
            choose(ui, "Greffon", &mut self.script, &files, |_| false);
            field(ui, "Nouveau greffon", &mut self.new_name, "son nom");
            let file = format!("scripts/{}.rhai", plain(&self.new_name));
            let ready = !self.new_name.trim().is_empty() && !files.contains(&file);
            if ui.add_enabled(ready, Button::new("Ajouter")).clicked() {
                scripts.push((file.clone(), SCRIPT.into()));
                self.draft.manifest.api.get_or_insert(API_VERSION);
                self.script = file;
                self.new_name.clear();
            }
        });
        let Some(at) = scripts.iter().position(|(file, _)| *file == self.script) else {
            ui.label(muted(
                "Un greffon est un petit script qui ajoute un écran au jeu ou commente les actualités.",
            ));
            return;
        };
        let label = ui.label(muted(&scripts[at].0.clone()));
        code(ui, "script", &mut scripts[at].1, label.id);
        if ui.button("Retirer ce greffon").clicked() {
            scripts.remove(at);
        }
    }
}

const INVENTED: &str = "inventé";

fn muted(text: &str) -> RichText {
    RichText::new(text).color(theme::MUTED)
}

/// A label and its text field, side by side.
fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str) -> Response {
    let label = ui.label(muted(label));
    let edit = TextEdit::singleline(text).hint_text(hint);
    ui.add(edit.desired_width(220.0)).labelled_by(label.id)
}

/// The same, as a row of a form.
fn row(ui: &mut Ui, label: &str, text: &mut String, hint: &str) -> Response {
    let response = field(ui, label, text, hint);
    ui.end_row();
    response
}

fn form(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    Grid::new(id)
        .num_columns(2)
        .spacing([14.0, 6.0])
        .show(ui, add);
}

fn optional(ui: &mut Ui, label: &str, name: &mut Option<String>) {
    let mut text = name.clone().unwrap_or_default();
    if row(ui, label, &mut text, INVENTED).changed() {
        *name = Some(text).filter(|t| !t.is_empty());
    }
}

/// One of some names, read only when the list is opened.
fn pick(ui: &mut Ui, label: &str, name: &mut String, all: impl Fn() -> Vec<String>) {
    let title = ui.label(muted(label));
    let combo = ComboBox::from_id_salt(label).selected_text(name.as_str());
    let combo = combo.width(220.0).show_ui(ui, |ui| {
        for one in all() {
            ui.selectable_value(name, one.clone(), one);
        }
    });
    combo.response.labelled_by(title.id);
    ui.end_row();
}

/// A file among others; those that `marked` tells apart have a star.
fn choose(
    ui: &mut Ui,
    label: &str,
    file: &mut String,
    all: &[String],
    marked: impl Fn(&str) -> bool,
) {
    let title = ui.label(muted(label));
    let text = if file.is_empty() {
        "—"
    } else {
        file.as_str()
    };
    let combo = ComboBox::from_id_salt(label)
        .selected_text(text)
        .width(260.0);
    let combo = combo.show_ui(ui, |ui| {
        for one in all {
            let star = if marked(one) { " *" } else { "" };
            ui.selectable_value(file, one.clone(), format!("{one}{star}"));
        }
    });
    combo.response.labelled_by(title.id);
}

fn code(ui: &mut Ui, id: &str, text: &mut dyn egui::TextBuffer, label: egui::Id) -> Response {
    let area = ScrollArea::both().id_salt(id).max_height(440.0);
    let shown = area.show(ui, |ui| {
        let edit = TextEdit::multiline(text).code_editor().desired_rows(20);
        ui.add(edit.desired_width(f32::INFINITY)).labelled_by(label)
    });
    shown.inner
}

/// A value of a row, as text.
fn value(ui: &mut Ui, sheet: &mut Sheet, at: usize, column: &str, label: &str, hint: &str) {
    let mut text = sheet.get(at, column).to_owned();
    if row(ui, label, &mut text, hint).changed() {
        sheet.set(at, column, &text);
    }
}

/// A value that has no name is shown as it is written.
fn name_of<'a>(all: &[(&'a str, &'a str)], value: &'a str) -> &'a str {
    let known = all.iter().find(|(v, _)| *v == value);
    known.map_or(value, |(_, name)| name)
}

/// A value of a row among some, by their names.
fn named(
    ui: &mut Ui,
    sheet: &mut Sheet,
    at: usize,
    column: &str,
    label: &str,
    all: &[(&str, &str)],
) {
    let now = sheet.get(at, column).to_owned();
    let shown = name_of(all, &now);
    let title = ui.label(muted(label));
    let combo = ComboBox::from_id_salt(label)
        .selected_text(shown)
        .width(220.0)
        .height(320.0);
    let combo = combo.show_ui(ui, |ui| {
        for (value, name) in all {
            if ui.selectable_label(*value == now, *name).clicked() {
                sheet.set(at, column, value);
            }
        }
    });
    combo.response.labelled_by(title.id);
    ui.end_row();
}

/// The number of rows, the text looked for, and the button that adds a row.
fn sheet_head(ui: &mut Ui, add: &str, sheet: &Sheet, filter: &mut String) -> bool {
    let row = ui.horizontal(|ui| {
        field(ui, "Chercher", filter, "");
        ui.label(muted(&format!("{} au total", sheet.rows.len())));
        ui.button(add).clicked()
    });
    row.inner
}

/// The rows that have the text looked for; the first column picks the one shown under the table.
fn sheet_table(
    ui: &mut Ui,
    id: &str,
    sheet: &Sheet,
    columns: &[(&str, &str, f32)],
    filter: &str,
    chosen: &mut usize,
) {
    let looked = filter.trim().to_lowercase();
    let has = |at: &usize| {
        let mut values = columns
            .iter()
            .map(|(c, ..)| sheet.get(*at, c).to_lowercase());
        looked.is_empty() || values.any(|v| v.contains(&looked))
    };
    // shortcut: every row is looked at on each frame of a search, fine to some ten thousand rows
    let rows: Vec<usize> = (0..sheet.rows.len()).filter(has).collect();
    if rows.is_empty() {
        return;
    }
    ui.push_id(id, |ui| {
        ScrollArea::horizontal().show(ui, |ui| {
            let mut table = TableBuilder::new(ui)
                .striped(true)
                .max_scroll_height(240.0)
                .cell_layout(Layout::left_to_right(Align::Center));
            for (.., width) in columns {
                table = table.column(Column::exact(*width));
            }
            let table = table.header(ROW, |mut header| {
                for (_, title, _) in columns {
                    header.col(|ui| {
                        ui.label(muted(title));
                    });
                }
            });
            table.body(|body| {
                body.rows(ROW, rows.len(), |mut row| {
                    let at = rows[row.index()];
                    for (i, (column, ..)) in columns.iter().enumerate() {
                        let text = name_of(&POSITIONS, sheet.get(at, column));
                        row.col(|ui| {
                            if i > 0 {
                                ui.label(text);
                                return;
                            }
                            let text = if text.is_empty() { "Sans nom" } else { text };
                            if ui.selectable_label(*chosen == at, text).clicked() {
                                *chosen = at;
                            }
                        });
                    }
                });
            });
        });
    });
    ui.add_space(8.0);
}

/// The names given by the rules of a folder, those of the game first.
fn rule_names(base: &Files, own: &[(String, String)], folder: &str) -> Vec<String> {
    let inside = |file: &str| file.starts_with(&format!("rules/{folder}/"));
    let texts = base.iter().chain(own.iter().map(|(f, t)| (f, t)));
    let name = |text: &String| {
        let table: toml::Table = text.parse().ok()?;
        Some(table.get("name")?.as_str()?.to_owned())
    };
    let mut names = Vec::new();
    for found in texts
        .filter(|(f, _)| inside(f))
        .filter_map(|(_, text)| name(text))
    {
        if !names.contains(&found) {
            names.push(found);
        }
    }
    names
}

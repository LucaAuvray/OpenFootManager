# Jalon 1b — Coupes continentales : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** chaque saison, trois coupes continentales et une supercoupe se jouent comme le système européen réel actuel (qualification par rang de nation, tours d'été, phase de ligue de 36, phase finale à tableau fixe, coefficients), sans intervention, de façon reproductible et expliquée.

**Architecture:** `ofm-rules` gagne les règles continentales en données et les algorithmes purs (dates, barèmes, attribution des places, plan des tours, tirage de la phase de ligue, tableau final, critères de classement). `ofm-world` gagne les saisons et compétitions sans nation, les tables de qualification, de plans et de coefficients, le niveau des nations et l'historique inventé. `ofm-sim` ouvre, tire, joue et clôt la saison continentale, et décale les matchs nationaux pour garder le repos.

**Tech Stack:** Rust stable, édition 2024 ; dépendances existantes uniquement (`serde`, `postcard`, `lz4_flex`, `crc32fast`, `toml`).

**Spec:** `docs/superpowers/specs/2026-12-14-jalon-1b-coupes-continentales-design.md` (lire en entier, annexes A et B comprises), `CLAUDE.md`, `docs/SAVE-FORMAT.md`, et pour le contexte la conception du 1a (`2026-12-10-jalon-1a-saison-nationale-design.md`).

## Global Constraints

- Charte clean-room (`PROVENANCE.md`) : ne rien lire hors du dépôt ; aucun nom réel de compétition, de confédération ou de marque dans le code, les données ou les docs. Noms livrés : C1 « Coupe des Étoiles », C2 « Coupe Continentale », C3 « Trophée Continental », supercoupe « Supercoupe Continentale », confédération « Confédération Continentale ».
- Aucune nouvelle dépendance. Crates de simulation sans dépendance graphique, réseau ou plateforme ; aucun flottant ; aucun aléa hors de `ofm_core::Rng`.
- Aucune itération sur `HashMap`/`HashSet` dans du code qui influe sur le résultat.
- Flux RNG existants, jamais renumérotés. Clés nouvelles : tirage continental `Stream::Draw`, clé `(edition << 8) | stage` ; répartition des jours `Stream::Calendar`, clé `(1 << 40) | (edition << 8) | stage` ; génération `Stream::WorldGen` avec les nouveaux `KIND_STRENGTH = 6`, `KIND_CONTINENTAL = 7`.
- Coefficients en **millièmes entiers** (`u32`), tronqués comme dans la réalité.
- Repos minimum `defaults.min_rest_days = 3` entre deux matchs d'une équipe, **toutes compétitions confondues**, vérifié par test.
- Une ligne de table n'est jamais supprimée ; les tables grandissent par `World::add_*`, qui tiennent les index à jour. L'agenda et les index ne sont jamais sauvegardés : `Simulation::new` reconstruit exactement l'agenda vivant.
- Sauvegarde : `FORMAT_VERSION = 4`, sans migration.
- Budgets (`--release`, échec si dépassement) : journée la plus chargée du monde complet < 1 s (y compris un soir de phase de ligue) ; sauvegarde < 2 s et < 50 Mo, chargement < 2 s.
- Code, identifiants, commentaires, clés TOML en anglais ; messages CLI, erreurs, docs en français. Commentaire `// shortcut: <limite>, <quand le lever>` sur tout raccourci.
- Chaque commit passe `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Messages de commit en français terminés par `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Branche : `jalon-1b`.
- Les données livrées sont des valeurs initiales : si un test de faisabilité échoue, on corrige les données (dates), jamais l'algorithme pour une donnée.

## Review Focus

1. Un club qui a droit à deux places (vainqueur de coupe et tenant du titre, ou éliminé de C1 repêché alors qu'il a déjà une place en C2) → il joue une seule compétition à la fois, et la place qu'il n'utilise pas passe au suivant ou se rééquilibre. Tests : Task 4 `club_takes_only_its_best_berth`, Task 13 `dropped_club_is_never_in_two_editions_at_once`.
2. Un match national décalé pour le repos ne tombe jamais dans le passé, dans une pause internationale, hors de sa saison ni sur un jour continental. Si aucun jour ne convient, le moteur s'arrête avec un message clair au lieu de violer le repos. Tests : Task 11 `moved_fixture_respects_every_constraint`, `no_day_left_is_a_clear_panic`.
3. Partie sauvegardée entre un tirage et ses matchs, ou en pleine phase de ligue, puis rechargée → l'agenda reconstruit est identique, la suite aussi. Tests : Task 12 `rebuilt_agenda_includes_continental_dues`, Task 18 `reload_mid_continental_season_continues_identically`.
4. Monde trop petit ou trop grand (1 nation, 8 nations, plus de 55 nations, règles sans fichier continental) → pas de panique : compétitions réduites ou non jouées, refus clair au-delà de 55 nations. Tests : Task 5 `small_worlds_shrink_or_skip`, Task 12 `more_nations_than_ranks_is_refused`, `no_continental_rules_means_no_continental_play`.
5. Nation sur l'année civile, en pleine saison à l'ouverture de la mi-juin → qualifiée par son année précédente, jamais par la saison en cours. Test : Task 12 `calendar_year_nation_qualifies_from_last_finished_season`.

---

## Structure des fichiers

```
data/continental/confederation.toml   ouverture, barèmes de nation, historique inventé, supercoupe, liste d'accès
data/continental/c1.toml c2.toml c3.toml   compétition : nom, rang, phase de ligue, départages, bonus, tours (voies, dates)
data/calendars/*.toml                 continental_weeks supprimé ; dates de coupe et de supercoupe réancrées
data/balance.toml                     + nation_level
crates/ofm-core/src/agenda.rs         + Agenda::remove
crates/ofm-rules/src/continental.rs   Stage, Path, Leg, StageRules, LeaguePhase, Bonus, ContinentalCompetition,
                                      AccessLine, LoserSource, History, ContinentalSupercup, Confederation ;
                                      validation ; leg_days, continental_weeks, check_continental
crates/ofm-rules/src/coefficient.rs   barèmes de coefficient
crates/ofm-rules/src/access.rs        Berth, Via, Allocated, domestic_berths, allocate
crates/ofm-rules/src/stage_plan.rs    StageCount, PlanInput, CompetitionPlan, plan_competition, winners_path
crates/ofm-rules/src/league_phase.rs  LpTeam, LpMatch, LpDraw, draw_league_phase
crates/ofm-rules/src/bracket.rs       bracket_size, knockout_stages, playoff_pairs, draw_playoffs, draw_bracket
crates/ofm-rules/src/ranking.rs       + critères OpponentsPoints, OpponentsGoalDifference, OpponentsGoalsFor,
                                      Discipline, Coefficient ; rank reçoit les coefficients
crates/ofm-rules/src/calendar.rs      plan_league reçoit les semaines continentales
crates/ofm-rules/src/rules.rs         RuleSet::continental, Balance::nation_level, chargement
crates/ofm-world/src/model.rs         nation optionnelle, CompetitionKind continental, Nation::strength,
                                      Fixture::moved_from, Qualification, ContinentalEdition, coefficients
crates/ofm-world/src/continental.rs   add_*, index et requêtes des tables continentales, move_fixture
crates/ofm-world/src/generate/continental.rs   compétitions continentales et historique inventé
crates/ofm-world/src/save.rs          FORMAT_VERSION 4, sections QUAL, CEDT, NCOE, CCOE
crates/ofm-sim/src/rest.rs            ensure_rest : décalage des rencontres nationales
crates/ofm-sim/src/continental/mod.rs        progress, pending_draws, draw (aiguillage par tour)
crates/ofm-sim/src/continental/open.rs       ouverture : qualification, plans, éditions, supercoupe
crates/ofm-sim/src/continental/qualifying.rs tours préliminaires et repêchages
crates/ofm-sim/src/continental/league.rs     phase de ligue
crates/ofm-sim/src/continental/knockout.rs   phase finale, finale, supercoupe
crates/ofm-sim/src/continental/coefficient.rs points d'une saison, coefficients, classement des nations, clôture
crates/ofm-cli/src/main.rs            classement, calendrier, palmares, coefficients, qualification, info
crates/ofm-sim/tests/milestone1b.rs   critère de sortie, calibrage, budgets, rechargement
docs : CLAUDE.md, docs/SAVE-FORMAT.md, design (valeurs calibrées)
```

Numérotation des tours, partagée par les règles et les rencontres (`Fixture::round`, `Entry::round`) :
`Q1 = 1, Q2 = 2, Q3 = 3, Playoff = 4, League = 5, KnockoutPlayoff = 6, Last16 = 7, Quarter = 8, Semi = 9, Final = 10`.
`Fixture::leg` vaut 1 ou 2 pour un aller-retour, le numéro de journée (1 à 8) en phase de ligue, 1 pour la finale.

---

### Task 1: Règles continentales en données, dates

**Files:**
- Create: `crates/ofm-rules/src/continental.rs`, `data/continental/confederation.toml`, `data/continental/c1.toml`, `data/continental/c2.toml`, `data/continental/c3.toml`
- Modify: `crates/ofm-rules/src/rules.rs` (champ `RuleSet::continental`, chargement, validation), `crates/ofm-rules/src/lib.rs` (réexports)

**Interfaces:**
- Produces (toutes `Clone, Debug, PartialEq, Eq, Serialize, Deserialize`, `#[serde(deny_unknown_fields)]` pour les structures) :
  - `#[repr(u8)] enum Stage { Q1 = 1, Q2, Q3, Playoff, League, KnockoutPlayoff, Last16, Quarter, Semi, Final }` (`Copy, Ord`, TOML `snake_case` : `q1`, `playoff`, `league`, `knockout_playoff`, `last16`…) avec `Stage::round(self) -> u8`, `Stage::from_round(u8) -> Option<Stage>`, `Stage::is_qualifying(self) -> bool` (`<= Playoff`), `Stage::next(self) -> Option<Stage>`.
  - `enum Path { Champions, Main }` (`Copy, Ord`, TOML `champions` / `main`).
  - `struct Leg { start: DateRule, #[serde(default = "one")] weights: Vec<u8> }` : jours consécutifs à partir de `start`, `weights[i]` pour `start + i`.
  - `struct StageRules { stage: Stage, #[serde(default)] paths: Vec<Path>, legs: Vec<Leg> }`.
  - `struct LeaguePhase { size: u16, pots: u8, per_pot: u8 }` ; `LeaguePhase::matchdays(&self) -> u8 = pots * per_pot`.
  - `struct Bonus { participation: u32, step_low: u32, step_high: u32, knockout_round: u32, #[serde(default)] minimum: u32, #[serde(default)] qualifying_exit: Vec<u32> }` (millièmes ; `qualifying_exit[i]` pour l'élimination en Q1, Q2, Q3, barrage).
  - `struct ContinentalCompetition { #[serde(default)] key: String, name: String, tier: u8, league_phase: LeaguePhase, tie_breakers: Vec<Criterion>, bonus: Bonus, stages: Vec<StageRules> }` ; `stage(&self, s: Stage) -> Option<&StageRules>`.
  - `struct LoserSource { competition: String, stage: Stage, #[serde(default)] path: Option<Path> }`.
  - `struct AccessLine { competition: String, stage: Stage, #[serde(default)] path: Option<Path>, #[serde(default)] ranks: Option<[u8; 2]>, #[serde(default)] place: Option<u8>, #[serde(default)] cup: bool, #[serde(default)] titleholder: Option<String>, #[serde(default)] performance: Option<u8>, #[serde(default)] losers: Option<LoserSource> }`.
  - `struct History { best: u32, decay_permille: u16, noise_percent: u8 }`.
  - `struct ContinentalSupercup { name: String, date: Leg }`.
  - `struct Confederation { name: String, ranks: u8, open: DateRule, min_size: u16, win: u32, draw: u32, seasons: u8, access_delay: u8, club_share_permille: u16, supercup: ContinentalSupercup, history: History, access: Vec<AccessLine>, #[serde(default)] competitions: Vec<ContinentalCompetition> }` ; `competition_index(&self, key: &str) -> Option<usize>`.
  - `RuleSet { …, #[serde(default)] continental: Option<Confederation> }`.
  - `pub fn leg_days(c: &ContinentalCompetition, stage: Stage, leg: usize, year: i32) -> Vec<(Date, u8)>`
  - `pub fn continental_weeks(conf: &Confederation, year: i32) -> Vec<(Date, Date)>` : pour la saison continentale qui commence en `year`, une plage par jambe (compétitions et supercoupe) : du mardi au jeudi de sa semaine si tous ses jours tombent du mardi au jeudi, sinon ses seuls jours ; triées, fusionnées.
  - `pub fn check_continental(conf: &Confederation, defaults: &Defaults, first_year: i32, seasons: u32) -> Result<(), String>`

**Données** (`data/continental/`). `confederation.toml` : `name = "Confédération Continentale"`, `ranks = 55`, `open = { month = 6, day = 16 }`, `min_size = 12`, `win = 2000`, `draw = 1000`, `seasons = 5`, `access_delay = 2`, `club_share_permille = 200`, `supercup = { name = "Supercoupe Continentale", date = { start = { month = 8, day = 12, weekday = "wed" } } }`, `history = { best = 22000, decay_permille = 950, noise_percent = 15 }` (valeurs initiales, calibrées en Task 18), puis la liste d'accès de l'annexe B de la conception, ligne par ligne. Exemples :

```toml
[[access]]
competition = "c1"
stage = "league"
ranks = [1, 10]
place = 1
[[access]]
competition = "c1"
stage = "league"
titleholder = "c1"
[[access]]
competition = "c1"
stage = "league"
performance = 2
[[access]]
competition = "c2"
stage = "q3"
path = "champions"
losers = { competition = "c1", stage = "q2", path = "champions" }
```

Annexe B telle que corrigée : le rang 55 n'a que sa place de coupe (champions de C1 en Q1 : rangs 23 à 54 ; deuxièmes de C3 en Q1 : 34 à 54 ; troisièmes de C3 en Q1 : 30 à 49). Ainsi, avec 55 nations, chaque tour a un nombre pair et chaque phase de ligue reçoit exactement 36 clubs.

Fichiers de compétition (`key` = nom du fichier) : `tier`, `name`, `league_phase` (C1, C2 : `{ size = 36, pots = 4, per_pot = 2 }` ; C3 : `{ size = 36, pots = 6, per_pot = 1 }`), `tie_breakers = ["goal_difference", "goals_for", "away_goals_for", "wins", "away_wins"]` (Task 7 ajoute à la suite `"opponents_points", "opponents_goal_difference", "opponents_goals_for", "discipline", "coefficient"` dans les trois fichiers), `bonus` (C1 : `participation = 6000, step_low = 250, step_high = 250, knockout_round = 1500` ; C2 : `0, 250, 250, 1000, minimum = 3000` ; C3 : `0, 125, 250, 500, minimum = 2500, qualifying_exit = [1000, 1500, 2000, 2500]`), et `stages` :

| Compétition | Voies des tours | Dates 2026-27 que les règles doivent donner (`year = 2026`) |
|---|---|---|
| C1 (mar-mer, `weights = [1, 1]`) | Q1 `[champions]`, Q2 Q3 barrage `[champions, main]` | Q1 7/14 juil., Q2 21/28 juil., Q3 4/11 août, barrage 18/25 août ; ligue J1 8-10 sept. (`[1,1,1]`), J2 13 oct., J3 20 oct., J4 3 nov., J5 24 nov., J6 8 déc., J7 19 janv., J8 27 janv. (mercredi seul) ; barrages 16/23 févr. ; 8es 9/16 mars ; quarts 6/13 avril ; demies 27 avril/4 mai ; finale samedi 5 juin 2027 |
| C2 (jeudi) | Q1 Q2 `[main]`, Q3 `[champions, main]`, barrage `[main]` | Q1 9/16 juil., Q2 23/30 juil., Q3 6/13 août, barrage 20/27 août ; J1 16-17 sept. (mer-jeu `[1, 2]`), J2 15 oct., J3 22 oct., J4 5 nov., J5 26 nov., J6 10 déc., J7 21 janv., J8 28 janv. ; barrages 18/25 févr. ; 8es 11/18 mars ; quarts 8/15 avril ; demies 29 avril/6 mai ; finale mercredi 26 mai 2027 |
| C3 (Q1, Q2 mar-jeu `[1,1,1]`, puis jeudi) | Q1 `[main]`, Q2 Q3 barrage `[champions, main]` | Q1 7/14 juil., Q2 21/28 juil., Q3 6/13 août, barrage 20/27 août ; J1 15 oct., J2 22 oct., J3 5 nov., J4 26 nov., J5 10 déc., J6 17 déc. ; phase finale aux dates de C2 ; finale mercredi 2 juin 2027 |

Règles de date robustes aux pauses internationales de `defaults.toml` sur 28 saisons (à vérifier par `check_continental`) : J4 de C1 = mardi le plus proche du 30 octobre ; J4 de C2 et J3 de C3 = jeudi le plus proche du 2 novembre ; J1 de C2 = mercredi le plus proche du 13 septembre ; retour des 8es = mardi (C1) ou jeudi (C2, C3) à partir du 10 / 12 mars, aller une semaine plus tôt ; finale de C1 = samedi à partir du 30 mai ; finale de C2 = mercredi à partir du 20 mai ; finale de C3 = mercredi à partir du 27 mai. Les autres : « jour de la semaine à partir du » de la date 2026 du tableau.

- [ ] **Step 1: Write the failing tests** (`continental.rs`, module `tests`)

```rust
#[test]
fn shipped_continental_rules_load() {
    let rules = shipped(); // RuleSet::load_dir(data_dir())
    let conf = rules.continental.as_ref().unwrap();
    assert_eq!(conf.ranks, 55);
    let tiers: Vec<(String, u8)> = conf.competitions.iter().map(|c| (c.key.clone(), c.tier)).collect();
    assert_eq!(tiers, [("c1".into(), 1), ("c2".into(), 2), ("c3".into(), 3)]);
    assert_eq!(conf.competitions[2].league_phase.matchdays(), 6);
}

#[test]
fn access_list_counts_match_the_real_default() {
    // teams declared by domestic lines (place or cup) for 55 ranks, per (competition, stage, path)
    let counts = domestic_counts(shipped().continental.as_ref().unwrap(), 55);
    assert_eq!(counts[&("c1".into(), Stage::League, None)], 25);
    assert_eq!(counts[&("c1".into(), Stage::Q1, Some(Path::Champions))], 32);
    assert_eq!(counts[&("c1".into(), Stage::Q3, Some(Path::Main))], 5);
    assert_eq!(counts[&("c2".into(), Stage::League, None)], 12);
    assert_eq!(counts[&("c2".into(), Stage::Q1, Some(Path::Main))], 18);
    assert_eq!(counts[&("c3".into(), Stage::Q1, Some(Path::Main))], 58);
    assert_eq!(counts[&("c3".into(), Stage::Playoff, Some(Path::Main))], 5);
}

#[test]
fn dates_resolve_to_the_real_2026_27_calendar() {
    let conf = shipped().continental.unwrap();
    let day = |c: usize, s: Stage, leg: usize| leg_days(&conf.competitions[c], s, leg, 2026)[0].0;
    assert_eq!(day(0, Stage::Q1, 0), d(2026, 7, 7));
    assert_eq!(day(0, Stage::League, 0), d(2026, 9, 8));
    assert_eq!(leg_days(&conf.competitions[0], Stage::League, 0, 2026).len(), 3);
    assert_eq!(day(0, Stage::League, 3), d(2026, 11, 3));
    assert_eq!(day(0, Stage::League, 7), d(2027, 1, 27));
    assert_eq!(day(0, Stage::Last16, 1), d(2027, 3, 16));
    assert_eq!(day(0, Stage::Final, 0), d(2027, 6, 5));
    assert_eq!(day(1, Stage::League, 0), d(2026, 9, 16));
    assert_eq!(day(1, Stage::Final, 0), d(2027, 5, 26));
    assert_eq!(day(2, Stage::League, 5), d(2026, 12, 17));
    assert_eq!(day(2, Stage::Final, 0), d(2027, 6, 2));
}

#[test]
fn shipped_dates_hold_for_28_seasons() {
    let rules = shipped();
    assert_eq!(check_continental(rules.continental.as_ref().unwrap(), &rules.defaults, 2026, 28), Ok(()));
}

#[test]
fn continental_weeks_cover_tuesday_to_thursday() {
    let conf = shipped().continental.unwrap();
    let weeks = continental_weeks(&conf, 2026);
    assert!(weeks.contains(&(d(2026, 9, 8), d(2026, 9, 10))));
    assert!(weeks.contains(&(d(2026, 10, 13), d(2026, 10, 15)))); // C1 mar-mer, C2 jeu : même semaine
    assert!(weeks.contains(&(d(2027, 6, 5), d(2027, 6, 5)))); // finale du samedi
}

#[test]
fn bad_access_line_names_file_and_key() {
    // a line with both `place` and `titleholder` is refused
    let err = from_continental_texts(CONF_WITH_DOUBLE_LINE, &[("c1.toml", C1)]).unwrap_err();
    assert_eq!(err.file, "continental/confederation.toml");
    assert!(err.key.starts_with("access[0]"), "{err}");
}
```

`check_continental` refuse, avec la saison et la date : un jour de jambe dans une pause internationale (fenêtres de `defaults` résolues pour `year` et `year + 1`) ; deux jambes successives d'une compétition (ordre des tours puis des jambes) à moins de `min_rest_days` ; une jambe de tour alimenté par des repêchés (`losers`) qui commence moins de `min_rest_days + 1` jours après le dernier jour de la jambe 2 du tour source ; la supercoupe à moins de `min_rest_days` d'une jambe de C1. La validation statique (`Confederation::check`) refuse : rangs hors `1..=ranks` ou inversés ; ligne qui n'a pas exactement une source (`place`/`cup` avec `ranks`, `titleholder`, `performance`, `losers`) ; compétition, tour ou voie inconnus ; tour qualificatif sans voie ou phase de ligue avec voie ; `size` non multiple de `pots`, `size < min_size`, `per_pot` hors `{1, 2}` ; nombre de jambes de la phase de ligue différent de `matchdays()`, d'un tour qualificatif ou de phase finale différent de 2, de la finale différent de 1 ; pas de tour `Playoff` avec la voie `main` ; `weights` vide ou de plus de 3 jours ; rangs de compétition non consécutifs à partir de 1.

- [ ] **Step 2: Run** `cargo test -p ofm-rules continental` → échec (module absent).
- [ ] **Step 3: Implement** les types, `Confederation::check`, le chargement (`RuleSet::load_dir` lit `continental/confederation.toml` s'il existe, puis les autres `continental/*.toml` triés, `key` = nom sans extension, compétitions triées par `tier` ; erreurs nommées `continental/<fichier>.toml`), `leg_days`, `continental_weeks`, `check_continental`, et les quatre fichiers de données.
- [ ] **Step 4: Run** `cargo test -p ofm-rules` → tout passe.
- [ ] **Step 5: Commit** `feat(rules): règles continentales en données, liste d'accès réelle et dates 2026-27`

---

### Task 2: Calendriers nationaux autour des semaines continentales

**Files:**
- Modify: `crates/ofm-rules/src/rules.rs` (retirer `CalendarModel::continental_weeks`), `crates/ofm-rules/src/calendar.rs` (`plan_league`), `crates/ofm-sim/src/plan.rs` (`plan_season`, `check_feasibility`, `specials`), `data/calendars/*.toml`

**Interfaces:**
- Consumes: `continental_weeks` (Task 1).
- Produces: `pub fn plan_league(model: &CalendarModel, defaults: &Defaults, year: i32, rounds: usize, specials: &[Date], continental: &[(Date, Date)]) -> Result<Vec<RoundSlot>, PlanError>` ; `pub fn national_continental_weeks(rules: &RuleSet, start: Date, end: Date) -> Vec<(Date, Date)>` dans `plan.rs` (réexportée, lue par le test de Task 18) : union des `continental_weeks(conf, y)` pour `y` de `start.year − 1` à `end.year`, restreinte à `[start, end]` ; vide sans règles continentales.

- [ ] **Step 1: Write the failing tests**

```rust
// calendar.rs
#[test]
fn midweek_rounds_avoid_continental_weeks() {
    let weeks = [(d(2026, 9, 15), d(2026, 9, 17))];
    let slots = plan_league(&model, &defaults, 2026, 38, &[], &weeks).unwrap();
    assert!(slots.iter().all(|s| !(d(2026, 9, 15)..=d(2026, 9, 17)).contains(&s.date)));
}

#[test]
fn special_date_in_a_continental_week_is_refused() {
    let err = plan_league(&model, &defaults, 2026, 38, &[d(2026, 9, 16)], &[(d(2026, 9, 15), d(2026, 9, 17))]).unwrap_err();
    assert!(err.to_string().contains("semaine continentale"), "{err}");
}

// plan.rs
#[test]
fn shipped_calendars_leave_continental_weeks_free() {
    // pour chaque calendrier livré et chaque année 2026..2054 : aucun jour réservé (coupe, supercoupe,
    // barrages, match d'appui) dans national_continental_weeks
}
```

Le test de bout en bout (aucun match national du mardi au jeudi d'une semaine continentale, sauf s'il a été décalé) est en Task 18.

- [ ] **Step 2: Run** `cargo test -p ofm-rules calendar` et `cargo test -p ofm-sim plan` → échec de compilation (signature).
- [ ] **Step 3: Implement.** `plan_league` remplace `model.continental_weeks` par `continental`. `plan_season` et `check_feasibility` passent `national_continental_weeks(rules, saison.start, saison.end)`. Réancrer les données jusqu'à ce que `check_feasibility` passe pour toutes les combinaisons profil × calendrier sur 28 saisons : la liste complète des ancres à déplacer vient de `check_feasibility` et du test `shipped_calendars_leave_continental_weeks_free`. Conflits déjà vérifiés pour 2026 : `autumn-spring-*`, coupe des mercredis 19 août et 7 avril ; `calendar-year`, coupe des jeudis 30 juillet, 20 août et 15 octobre, supercoupe du mercredi 15 juillet. Au printemps, ses jeudis tombent aussi pendant les demies et la finale de C2 de la saison continentale précédente. Aucune semaine d'août n'est libre en milieu de semaine : le premier tour de coupe d'août passe au samedi (seules les divisions qui y entrent perdent ce week-end, règle du 1a). Garder l'espacement d'au moins 14 jours entre ancres de coupe et mettre à jour les commentaires des fichiers.
- [ ] **Step 4: Run** `cargo test --workspace` → tout passe (les tests de faisabilité du 1a compris).
- [ ] **Step 5: Commit** `feat(rules,sim): calendriers nationaux libres pendant les semaines continentales`

---

### Task 3: Barèmes de coefficient

**Files:**
- Create: `crates/ofm-rules/src/coefficient.rs`

**Interfaces:**
- Consumes: `Confederation`, `ContinentalCompetition`, `Stage` (Task 1).
- Produces :
  - `pub fn nation_match_points(conf: &Confederation, stage: Stage, goals_for: u8, goals_against: u8) -> u32` : buts prolongation comprise ; `win`/`draw`, divisés par 2 si `stage.is_qualifying()`.
  - `pub fn club_match_points(conf: &Confederation, stage: Stage, goals_for: u8, goals_against: u8) -> u32` : 0 en tour qualificatif.
  - `pub fn league_phase_bonus(c: &ContinentalCompetition, rank: u16, size: u16) -> u32` : `participation` + bonus de place (`size` = taille jouée de la phase de ligue).
  - `pub fn knockout_bonus(c: &ContinentalCompetition, stage: Stage) -> u32` : `knockout_round` pour `Last16..=Final`, 0 sinon.
  - `pub fn season_value(total: u64, clubs: u32) -> u32` : `total / clubs`, 0 si aucun club.
  - `pub fn club_coefficient(own: u32, nation: u32, share_permille: u16) -> u32` : `max(own, nation * share / 1000)`.

Bonus de place, pour une phase de ligue de 36 : rang ≥ 25 → 0 ; 9 à 24 → `(25 − rang) × step_low` ; 1 à 8 → `16 × step_low + (9 − rang) × step_high`. Pour une phase plus petite, le même barème sur les places de la phase finale réduite (Task 8 `bracket_size`) : rangs au-delà de `3·B/2` → 0 ; de `B/2 + 1` à `3·B/2` → `(3·B/2 + 1 − rang) × step_low` ; de 1 à `B/2` → `B × step_low + (B/2 + 1 − rang) × step_high`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn real_league_phase_bonuses() {
    let conf = shipped_conf();
    let (c1, c2, c3) = (&conf.competitions[0], &conf.competitions[1], &conf.competitions[2]);
    assert_eq!(league_phase_bonus(c1, 1, 36), 12_000);
    assert_eq!(league_phase_bonus(c1, 8, 36), 10_250);
    assert_eq!(league_phase_bonus(c1, 9, 36), 10_000);
    assert_eq!(league_phase_bonus(c1, 24, 36), 6_250);
    assert_eq!(league_phase_bonus(c1, 25, 36), 6_000);
    assert_eq!(league_phase_bonus(c2, 1, 36), 6_000);
    assert_eq!(league_phase_bonus(c3, 1, 36), 4_000);
    assert_eq!(league_phase_bonus(c3, 9, 36), 2_000);
    assert_eq!(league_phase_bonus(c3, 24, 36), 125);
}

#[test]
fn match_points_halve_in_qualifying() {
    let conf = shipped_conf();
    assert_eq!(nation_match_points(&conf, Stage::Q2, 2, 1), 1_000);
    assert_eq!(nation_match_points(&conf, Stage::Q2, 1, 1), 500);
    assert_eq!(nation_match_points(&conf, Stage::League, 3, 0), 2_000);
    assert_eq!(club_match_points(&conf, Stage::Q2, 2, 1), 0);
    assert_eq!(knockout_bonus(&conf.competitions[0], Stage::Quarter), 1_500);
    assert_eq!(knockout_bonus(&conf.competitions[0], Stage::KnockoutPlayoff), 0);
}

#[test]
fn season_value_truncates_and_club_floor_applies() {
    assert_eq!(season_value(8_000, 3), 2_666);
    assert_eq!(season_value(5_000, 0), 0);
    assert_eq!(club_coefficient(4_000, 30_000, 200), 6_000);
    assert_eq!(club_coefficient(9_000, 30_000, 200), 9_000);
}
```

- [ ] **Step 2: Run** `cargo test -p ofm-rules coefficient` → échec.
- [ ] **Step 3: Implement** dans `coefficient.rs`.
- [ ] **Step 4: Run** → passe.
- [ ] **Step 5: Commit** `feat(rules): barèmes de coefficient réels`

---

### Task 4: Attribution des places nationales

**Files:**
- Create: `crates/ofm-rules/src/access.rs`

**Interfaces:**
- Consumes: `Confederation`, `AccessLine`, `Stage`, `Path` (Task 1).
- Produces :
  - `#[derive(Copy, …, Ord, Serialize, Deserialize)] pub struct Berth { pub competition: u8, pub stage: Stage, pub path: Option<Path> }` (`competition` = index dans `conf.competitions`).
  - `pub fn berth_order(b: &Berth) -> (u8, u8)` : `(competition, 255 − stage.round())`, plus petit = meilleure place.
  - `#[derive(Copy, …, Serialize, Deserialize)] pub enum Via { League { position: u8 }, Cup, PassedDown { position: u8 }, Titleholder { competition: u8 }, Performance { position: u8 }, Dropped { competition: u8, stage: Stage } }`.
  - `pub struct Allocated { pub team: u32, pub berth: Berth, pub via: Via }`.
  - `pub fn domestic_berths(conf: &Confederation, rank: u8, performance: bool) -> Vec<(Berth, Option<u8>)>` : les places des lignes `place`/`cup` couvrant `rank` (`Some(position)` pour une place de championnat, `None` pour la coupe), plus une place de phase de ligue de C1 sans position si `performance`.
  - `pub fn allocate(conf: &Confederation, rank: u8, performance: bool, table: &[u32], cup: Option<u32>, holders: &[(u8, u32)]) -> (Vec<Allocated>, Vec<u8>)` : `table` = équipes d'élite par position finale (index 0 = champion), `cup` = vainqueur de coupe, `holders` = `(compétition détenue, équipe)` pour les tenants de cette nation ; renvoie les places attribuées et les compétitions dont la place de tenant est libérée.

Algorithme (conception §5.6) :
1. Places de tenant : pour chaque `(k, team)` de `holders`, la ligne `titleholder = conf.competitions[k].key` donne sa `Berth`.
2. Chaque club spécial (vainqueur de coupe, tenants) choisit la meilleure place parmi : sa place de championnat (si sa position a une ligne `place`), la place de coupe (s'il est vainqueur), ses places de tenant. À valeur égale : championnat, puis coupe, puis tenant. Une place de tenant non choisie est libérée (renvoyée). Une place de coupe non choisie va au pot commun.
3. Pot commun : toutes les autres places de `domestic_berths` (championnat, performance, coupe non prise), triées par `berth_order`, puis championnat (par position) avant performance avant coupe. Elles vont dans cet ordre aux équipes de `table`, dans l'ordre, qui n'ont encore rien. `Via` : `League` si la `Berth` reçue égale celle de sa propre position, `Performance` si c'est la place de performance, sinon `PassedDown`.
4. Une table plus courte que les places laisse les places restantes vides.
5. Résultat trié par `berth_order`, puis par équipe.

- [ ] **Step 1: Write the failing tests** (nation de rang 1 avec les lignes livrées : C1 phase de ligue 1er-4e, C2 phase de ligue coupe et 5e, C3 barrage voie principale 6e ; équipes 1 à 20 = positions)

```rust
fn ids(a: &[Allocated]) -> Vec<(u32, u8, Via)> {
    let mut v: Vec<_> = a.iter().map(|x| (x.team, x.berth.competition, x.via)).collect();
    v.sort_by_key(|x| x.0);
    v
}

#[test]
fn plain_season_gives_each_place_to_its_position() {
    let (got, vacated) = allocate(&conf(), 1, false, &table(20), Some(9), &[]);
    assert!(vacated.is_empty());
    assert_eq!(ids(&got), [(1, 0, League { position: 1 }), (2, 0, League { position: 2 }),
        (3, 0, League { position: 3 }), (4, 0, League { position: 4 }),
        (5, 1, League { position: 5 }), (6, 2, League { position: 6 }), (9, 1, Cup)]);
}

#[test]
fn cup_winner_already_qualified_passes_its_place_down() {
    let (got, _) = allocate(&conf(), 1, false, &table(20), Some(3), &[]);
    assert!(ids(&got).contains(&(6, 1, PassedDown { position: 6 })));
    assert!(ids(&got).contains(&(7, 2, PassedDown { position: 7 })));
}

#[test]
fn performance_spot_goes_to_fifth() {
    let (got, _) = allocate(&conf(), 1, true, &table(20), Some(9), &[]);
    assert!(ids(&got).contains(&(5, 0, Performance { position: 5 })));
    assert!(ids(&got).contains(&(6, 1, PassedDown { position: 6 })));
}

#[test]
fn club_takes_only_its_best_berth() {
    // tenant de C1, 2e de son championnat : place de tenant libérée, places nationales inchangées
    let (got, vacated) = allocate(&conf(), 1, false, &table(20), Some(9), &[(0, 2)]);
    assert_eq!(vacated, [0]);
    assert_eq!(got.iter().filter(|a| a.team == 2).count(), 1);
    // tenant de C1, 8e : il prend la place de tenant, les places nationales ne bougent pas
    let (got, vacated) = allocate(&conf(), 1, false, &table(20), Some(9), &[(0, 8)]);
    assert!(vacated.is_empty());
    assert!(ids(&got).contains(&(8, 0, Titleholder { competition: 0 })));
}

#[test]
fn short_table_leaves_places_empty() {
    let (got, _) = allocate(&conf(), 1, false, &table(3), None, &[]);
    assert_eq!(got.len(), 3);
}
```

- [ ] **Step 2: Run** `cargo test -p ofm-rules access` → échec.
- [ ] **Step 3: Implement** `access.rs`.
- [ ] **Step 4: Run** → passe.
- [ ] **Step 5: Commit** `feat(rules): attribution des places continentales d'une nation`

---

### Task 5: Plan des tours et rééquilibrage

**Files:**
- Create: `crates/ofm-rules/src/stage_plan.rs`

**Interfaces:**
- Consumes: `ContinentalCompetition`, `Confederation`, `Stage`, `Path` (Task 1) ; `Berth`, `domestic_berths` (Task 4).
- Produces :
  - `#[derive(Clone, Copy, …, Serialize, Deserialize)] pub struct StageCount { pub stage: Stage, pub path: Path, pub present: u32, pub ties: u32 }` ; `exempt() = present − 2·ties`.
  - `pub struct PlanInput { pub declared: Vec<(Stage, Path, u32)>, pub direct: u32, pub movable: u32 }` : clubs qui entrent à chaque tour qualificatif (places nationales et repêchés comptés) ; entrants directs en phase de ligue (places, tenants, performance, repêchés en phase de ligue) ; parmi eux, ceux qui peuvent descendre au barrage (places nationales et de performance : connus à l'ouverture, jamais un tenant ni un repêché).
  - `pub struct CompetitionPlan { pub held: bool, pub size: u32, pub direct: u32, pub moved_down: u32, pub refused: u32, pub stages: Vec<StageCount> }` ; `ties(&self, stage, path) -> u32` (0 si absent).
  - `pub fn winners_path(c: &ContinentalCompetition, from: Stage, path: Path) -> Option<Path>` : `None` si le tour suivant est la phase de ligue ; sinon `path` si le tour suivant la déclare, sinon `Main`.
  - `pub fn plan_competition(c: &ContinentalCompetition, conf: &Confederation, input: &PlanInput) -> CompetitionPlan`
  - `pub fn plan_all(conf: &Confederation, filled: &BTreeMap<Berth, u32>, movable: &[u32]) -> Vec<CompetitionPlan>` : `filled` = places nationales, de performance et de tenant réellement occupées ; `movable[k]` = celles de la compétition k qui peuvent descendre. Compétitions dans l'ordre des rangs ; chaque ligne `losers` ajoute à sa place cible les `ties` du tour source dans le plan déjà calculé (0 si la compétition source n'est pas jouée). Utilisé par l'ouverture (Task 12) et par la validation.
  - `pub fn default_filled(conf: &Confederation, nations: u8, vacated: &[u8]) -> (BTreeMap<Berth, u32>, Vec<u32>)` : tables pleines pour les rangs 1..=`nations`, performance pour les rangs 1 et 2, places de tenant sauf celles de `vacated`.
  - `Confederation::check` (Task 1) appelle aussi `check_plans` : pour `nations` de 1 à `ranks` et chaque sous-ensemble des places de tenant libérées, `plan_all(default_filled(…))` ne refuse aucun club ; sinon `RulesError` sur `continental/confederation.toml`, clé `access`, avec le nombre de nations.

Algorithme (code de référence, à suivre) :

```text
total = direct + Σ declared
size  = min(total, lp.size) / lp.pots * lp.pots
if size < conf.min_size { return not held }
ties(s, p) = floor(present(s, p) / 2), tour par tour du bas vers le haut ;
  present(s, p) = declared(s, p) + Σ (sortants des (s−1, q) dont winners_path(s−1, q) = p)
  sortants(s, p) = present − ties
arrivals = direct + Σ sortants(Playoff, *)
while arrivals > size && movable > 0:   // petit monde seulement (voir annexe B)
    direct -= 1; movable -= 1; moved_down += 1; declared(Playoff, Main) += 1; recalculer ties = floor(present/2)
if arrivals > size:                      // aucun entrant direct ne peut plus descendre
    refused = arrivals - size; direct -= refused
    // shortcut: les repêchés en trop rentrent chez eux ; check_plans garantit que cela n'arrive pas avec les règles livrées, à revoir si un mod le déclenche
while arrivals < size:                   // rangs vides, place de tenant libérée, nombre impair
    (s, p) = tour le plus haut ayant ties > 0, Champions avant Main
    ties(s, p) -= 1                      // deux clubs de plus montent sans jouer
    recalculer present et sortants avec les ties fixés
```

Chaque conversion ajoute exactement un club à l'arrivée, et convertir tous les matchs ferait arriver `total ≥ size` clubs : la seconde boucle se termine toujours. `stages` liste chaque `(stage, path)` déclaré par la compétition, du bas vers le haut, même à 0.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn real_counts_give_the_real_plan() {
    let conf = shipped_conf();
    let c1 = plan_competition(&conf.competitions[0], &conf, &PlanInput {
        declared: vec![(Q1, Champions, 32), (Q2, Champions, 8), (Q2, Main, 6), (Q3, Main, 5), (Playoff, Champions, 4)],
        direct: 29,
    });
    assert!(c1.held);
    assert_eq!(c1.size, 36);
    let got: Vec<(Stage, Path, u32, u32)> = c1.stages.iter().map(|s| (s.stage, s.path, s.present, s.ties)).collect();
    assert_eq!(got, [(Q1, Champions, 32, 16), (Q2, Champions, 24, 12), (Q2, Main, 6, 3),
        (Q3, Champions, 12, 6), (Q3, Main, 8, 4), (Playoff, Champions, 10, 5), (Playoff, Main, 4, 2)]);
    let c2 = plan_competition(&conf.competitions[1], &conf, &PlanInput {
        declared: vec![(Q1, Main, 18), (Q2, Main, 7), (Q3, Champions, 12), (Q3, Main, 6), (Playoff, Main, 11)],
        direct: 24,
    });
    assert_eq!((c2.ties(Q3, Champions), c2.ties(Playoff, Main), c2.size), (6, 12, 36));
    let c3 = plan_competition(&conf.competitions[2], &conf, &PlanInput {
        declared: vec![(Q1, Main, 58), (Q2, Champions, 16), (Q2, Main, 59), (Q3, Main, 8),
            (Playoff, Champions, 6), (Playoff, Main, 12)],
        direct: 12,
    });
    assert_eq!((c3.ties(Q2, Main), c3.ties(Q3, Main), c3.ties(Playoff, Main), c3.size), (44, 26, 19, 36));
}

#[test]
fn forty_nations_fill_the_league_phase() {
    let conf = shipped_conf();
    let c1 = plan_competition(&conf.competitions[0], &conf, &PlanInput {
        declared: vec![(Q1, Champions, 18), (Q2, Champions, 8), (Q2, Main, 6), (Q3, Main, 5), (Playoff, Champions, 4)],
        direct: 29,
    });
    assert_eq!((c1.size, c1.ties(Q1, Champions), c1.ties(Playoff, Champions)), (36, 9, 4));
}

#[test]
fn vacated_titleholder_berth_becomes_an_exemption() {
    let conf = shipped_conf();
    let c1 = plan_competition(&conf.competitions[0], &conf, &PlanInput {
        declared: vec![(Q1, Champions, 32), (Q2, Champions, 8), (Q2, Main, 6), (Q3, Main, 5), (Playoff, Champions, 4)],
        direct: 28,
    });
    assert_eq!(c1.ties(Playoff, Champions), 4);
    assert_eq!(c1.stages.iter().find(|s| s.stage == Playoff && s.path == Champions).unwrap().exempt(), 2);
}

#[test]
fn small_worlds_shrink_or_skip() {
    let conf = shipped_conf();
    let c1 = plan_competition(&conf.competitions[0], &conf, &PlanInput {
        declared: vec![(Q3, Main, 4)], direct: 25,
    });
    assert_eq!((c1.held, c1.size), (true, 28));
    let c3 = plan_competition(&conf.competitions[2], &conf, &PlanInput {
        declared: vec![(Playoff, Main, 5), (Q2, Main, 3)], direct: 2,
    });
    assert!(!c3.held);
}

#[test]
fn arrivals_always_equal_size() {
    // pour toutes les entrées tirées au hasard (graine fixe, 2 000 cas : declared 0..=60 par tour, direct 0..=36,
    // movable 0..=direct) : held ⇒ direct + Σ sortants(Playoff) == size, size % pots == 0, ties ≤ present / 2
}

#[test]
fn shipped_access_list_balances_for_every_world_size() {
    let conf = shipped_conf();
    let (filled, movable) = default_filled(&conf, 55, &[]);
    let plans = plan_all(&conf, &filled, &movable);
    assert!(plans.iter().all(|p| p.held && p.size == 36 && p.moved_down == 0 && p.refused == 0));
    assert!(plans.iter().all(|p| p.stages.iter().all(|s| s.present % 2 == 0 && s.exempt() == 0)));
    for n in 1..=55 {
        for vacated in [&[][..], &[0], &[1], &[2], &[0, 1], &[0, 2], &[1, 2], &[0, 1, 2]] {
            let (filled, movable) = default_filled(&conf, n, vacated);
            for p in plan_all(&conf, &filled, &movable) {
                assert_eq!(p.refused, 0, "{n} nations, tenants libérés {vacated:?}");
                assert!(p.size < 36 || p.moved_down == 0, "{n} nations : surplus en régime complet");
            }
        }
    }
}
```

- [ ] **Step 2: Run** `cargo test -p ofm-rules stage_plan` → échec.
- [ ] **Step 3: Implement** `stage_plan.rs`.
- [ ] **Step 4: Run** → passe.
- [ ] **Step 5: Commit** `feat(rules): plan des tours préliminaires avec rééquilibrage`

---

### Task 6: Tirage et journées de la phase de ligue

**Files:**
- Create: `crates/ofm-rules/src/league_phase.rs`

**Interfaces:**
- Consumes: `LeaguePhase` (Task 1), `ofm_core::Rng`.
- Produces :
  - `pub struct LpTeam { pub id: u32, pub nation: u32 }` ; l'appelant les donne **dans l'ordre des chapeaux** (chapeau 1 = les `size / pots` premiers).
  - `pub struct LpMatch { pub home: u32, pub away: u32, pub matchday: u8 }` (journées 1..=`matchdays`).
  - `pub struct LpDraw { pub matches: Vec<LpMatch>, pub relaxed: u8 }` : 0 = toutes les contraintes, 1 = jusqu'à 3 adversaires d'une même nation, 2 = sa propre nation permise.
  - `pub fn draw_league_phase(teams: &[LpTeam], phase: &LeaguePhase, rng: &mut Rng) -> LpDraw`

Contraintes : `per_pot = 2` → pour chaque club et chaque chapeau, exactement un adversaire reçu et un adversaire visité dans ce chapeau, distincts ; `per_pot = 1` → un adversaire par chapeau, et `matchdays / 2` matchs à domicile ; jamais deux fois le même adversaire ; niveau 0 : pas d'adversaire de sa nation, au plus 2 d'une même nation ; chaque club joue une fois par journée ; jamais trois matchs de suite à domicile ou à l'extérieur. Méthode libre (retour arrière aléatoire pour les adversaires, puis découpage en journées par recherche avec redémarrages ; nouveau tirage des adversaires si le découpage échoue), pourvu qu'elle soit déterministe pour un `rng` donné et bornée : après 200 tentatives au niveau 0, passer au niveau 1, puis au niveau 2 ; si le niveau 2 échoue, `panic!("tirage de phase de ligue impossible : …")`.

- [ ] **Step 1: Write the failing tests**

```rust
fn check(draw: &LpDraw, teams: &[LpTeam], phase: &LeaguePhase) { /* toutes les contraintes du niveau draw.relaxed */ }

#[test]
fn real_sizes_draw_cleanly() {
    for (size, pots, per_pot) in [(36, 4, 2), (36, 6, 1), (28, 4, 2), (16, 4, 2), (12, 4, 2), (12, 6, 1)] {
        let phase = LeaguePhase { size, pots, per_pot };
        for seed in 0..100 {
            let teams = spread(size, 16, seed); // 16 nations, au plus 5 clubs par nation, répartis dans les chapeaux
            let draw = draw_league_phase(&teams, &phase, &mut Rng::substream(seed, Stream::Draw, 0));
            assert_eq!(draw.relaxed, 0, "{size}/{pots}/{per_pot} graine {seed}");
            assert_eq!(draw.matches.len(), usize::from(size) * usize::from(phase.matchdays()) / 2);
            check(&draw, &teams, &phase);
        }
    }
}

#[test]
fn same_rng_same_draw() { /* deux appels avec la même graine → matches identiques */ }

#[test]
fn impossible_nations_relax_in_order() {
    // 12 clubs de 2 nations : niveau 0 impossible → relaxed > 0, structure (chapeaux, journées) toujours respectée
}
```

- [ ] **Step 2: Run** `cargo test -p ofm-rules league_phase` → échec.
- [ ] **Step 3: Implement** `league_phase.rs`.
- [ ] **Step 4: Run** en `--release` aussi (`cargo test -p ofm-rules --release league_phase`) : le test des 600 tirages doit rester sous quelques secondes.
- [ ] **Step 5: Commit** `feat(rules): tirage et journées de la phase de ligue sous contraintes`

---

### Task 7: Critères de classement de la phase de ligue

**Files:**
- Modify: `crates/ofm-rules/src/rules.rs` (`Criterion`), `crates/ofm-rules/src/ranking.rs`, `crates/ofm-sim/src/league.rs` (appel)

**Interfaces:**
- Produces : variantes `Criterion::{OpponentsPoints, OpponentsGoalDifference, OpponentsGoalsFor, Discipline, Coefficient}` (TOML `opponents_points`…) ; `pub fn rank(teams: &[u32], played: &[Played], points: Points, criteria: &[Criterion], decided: &[(u32, u32)], coefficients: &[(u32, u32)], rng: &mut Rng) -> Ranking`. Valeurs : somme des points / de la différence / des buts des adversaires rencontrés (comptés sur tout le classement) ; `Discipline` vaut 0 pour tous (`// shortcut: pas de cartons avant le moteur de match, jalon 2`) ; `Coefficient` = valeur de `coefficients` (0 si absent), plus grand d'abord. Les appels existants passent `&[]`.

- [ ] **Step 1: Write the failing tests** (`ranking.rs`)

```rust
#[test]
fn opponents_points_split_a_tie() {
    // 1 et 2 à égalité sur tout sauf la force de leurs adversaires : 1 a battu 3 (fort), 2 a battu 4 (faible)
    let r = rank(&[1, 2, 3, 4], &games, POINTS, &[Criterion::OpponentsPoints], &[], &[], &mut rng());
    assert_eq!(r.rows[..2].iter().map(|x| x.team).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(r.splits[0].by, Separator::Criterion(Criterion::OpponentsPoints));
}

#[test]
fn coefficient_splits_a_perfect_tie() {
    let r = rank(&[1, 2], &[], POINTS, &[Criterion::Discipline, Criterion::Coefficient], &[], &[(1, 500), (2, 900)], &mut rng());
    assert_eq!(r.rows[0].team, 2);
    assert_eq!(r.splits[0].values, (900, 500));
}
```

- [ ] **Step 2: Run** `cargo test -p ofm-rules ranking` → échec.
- [ ] **Step 3: Implement** ; compléter `tie_breakers` dans `data/continental/c1.toml`, `c2.toml`, `c3.toml` ; mettre à jour `league_ranking` et la CLI (`separator_text` : libellés « points des adversaires », « différence de buts des adversaires », « buts des adversaires », « discipline », « coefficient »).
- [ ] **Step 4: Run** `cargo test --workspace` → passe.
- [ ] **Step 5: Commit** `feat(rules): critères de départage de la phase de ligue`

---

### Task 8: Tableau de la phase finale

**Files:**
- Create: `crates/ofm-rules/src/bracket.rs`

**Interfaces:**
- Produces :
  - `pub fn bracket_size(league_size: u32) -> u32` : 16 si ≥ 24, 8 si ≥ 12, 0 sinon.
  - `pub fn knockout_stages(b: u32) -> Vec<Stage>` : B = 16 → `[KnockoutPlayoff, Last16, Quarter, Semi, Final]` ; B = 8 → `[KnockoutPlayoff, Quarter, Semi, Final]`.
  - `pub fn playoff_pairs(b: u32) -> Vec<((u16, u16), (u16, u16))>` : paire j (1..=B/4) = places `(B/2 + 2j − 1, B/2 + 2j)` contre `(3B/2 − 2j + 1, 3B/2 − 2j + 2)`.
  - `pub fn draw_playoffs(b: u32, rng: &mut Rng) -> Vec<(u16, u16)>` : `(place tête de série, place non tête de série)`, dans l'ordre des paires.
  - `pub fn draw_bracket(b: u32, rng: &mut Rng) -> Vec<(u16, u16)>` : les B/2 matchs du premier tour du tableau, dans l'**ordre du tableau** (matchs 2k et 2k+1 se retrouvent au tour suivant), chacun `(place directe, place tête de série du barrage dont le vainqueur vient)`. Paire directe i (places 2i − 1, 2i) contre les barrages de la paire `B/4 − i + 1` ; le tirage dit qui des deux affronte quel barrage ; chaque moitié reçoit un club de chaque paire directe ; ordre dans une moitié pour B = 16 : paires `[1, 4, 2, 3]`, pour B = 8 : `[1, 2]`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn real_playoff_pairs() {
    assert_eq!(playoff_pairs(16), [((9, 10), (23, 24)), ((11, 12), (21, 22)), ((13, 14), (19, 20)), ((15, 16), (17, 18))]);
    assert_eq!(playoff_pairs(8), [((5, 6), (11, 12)), ((7, 8), (9, 10))]);
}

#[test]
fn bracket_splits_each_pair_between_halves() {
    for seed in 0..50 {
        let b = draw_bracket(16, &mut Rng::substream(seed, Stream::Draw, 1));
        let (top, bottom) = b.split_at(4);
        for pair in [(1, 2), (3, 4), (5, 6), (7, 8)] {
            assert!(top.iter().any(|m| m.0 == pair.0 || m.0 == pair.1));
            assert!(bottom.iter().any(|m| m.0 == pair.0 || m.0 == pair.1));
        }
        // 1 ou 2 affronte le vainqueur du barrage de la paire 15/16
        assert!(b.iter().filter(|m| m.0 <= 2).all(|m| m.1 == 15 || m.1 == 16));
        // dans une moitié : 1/2, puis 7/8, puis 3/4, puis 5/6
        assert_eq!(top.iter().map(|m| (m.0 + 1) / 2).collect::<Vec<_>>(), [1, 4, 2, 3]);
    }
}
```

- [ ] **Step 2: Run** `cargo test -p ofm-rules bracket` → échec.
- [ ] **Step 3: Implement** `bracket.rs`.
- [ ] **Step 4: Run** → passe.
- [ ] **Step 5: Commit** `feat(rules): tableau fixe de la phase finale`

---

### Task 9: Modèle du monde, tables continentales, sauvegarde v4

**Files:**
- Modify: `crates/ofm-world/src/model.rs`, `crates/ofm-world/src/world.rs` (index, `validate`, `rebuild_indexes`, `approx_heap_bytes`), `crates/ofm-world/src/competition.rs`, `crates/ofm-world/src/save.rs`, `docs/SAVE-FORMAT.md`, et tous les sites qui lisent `Season::nation` ou `Competition::nation` (`ofm-sim`, `ofm-cli`, générateur)
- Create: `crates/ofm-world/src/continental.rs`

**Interfaces:**
- Produces :
  - `Competition::nation: Option<NationId>`, `Season::nation: Option<NationId>` (`None` = continental).
  - `CompetitionKind::{Continental, ContinentalSupercup}` ; `Competition::tier` = 1..=3 pour `Continental`.
  - `Nation::strength: u8` (1 = la plus forte).
  - `Fixture::moved_from: Option<Date>`.
  - `pub struct Qualification { pub entry: EntryId, pub path: Option<Path>, pub via: Via, pub nation_rank: u8 }`.
  - `pub struct ContinentalEdition { pub edition: EditionId, pub final_venue: StadiumId, pub size: u16, pub stages: Vec<StageCount> }` (`size` = 0 pour la supercoupe).
  - `pub struct NationCoefficient { pub nation: NationId, pub year: i32, pub points: u32, pub clubs: u16, pub synthetic: bool }` ; `pub struct ClubCoefficient { pub team: TeamId, pub year: i32, pub points: u32, pub synthetic: bool }` (`year` = année de début de la saison continentale, `points` = valeur de la saison en millièmes).
  - `World` : `qualifications`, `continental_editions`, `nation_coefficients`, `club_coefficients` (`Vec`).
  - Méthodes (`continental.rs`) : `add_qualification(&mut self, Qualification)`, `qualification_of(&self, EntryId) -> Option<&Qualification>`, `add_continental_edition(&mut self, ContinentalEdition)`, `continental_edition(&self, EditionId) -> Option<&ContinentalEdition>`, `continental_seasons(&self) -> &[SeasonId]`, `continental_competitions(&self) -> &[CompetitionId]`, `fixtures_of_team(&self, TeamId) -> &[FixtureId]`, `move_fixture(&mut self, FixtureId, Date)` (pose `moved_from` au premier déplacement seulement), `add_nation_coefficient`, `add_club_coefficient`.
  - `World::national_stadium(nation)` inchangé ; `seasons_of(nation)` et `competitions_of(nation)` ignorent les lignes sans nation.
  - Sauvegarde : `FORMAT_VERSION = 4`, sections `QUAL`, `CEDT`, `NCOE`, `CCOE` après `OUTC`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn continental_tables_round_trip() {
    let mut w = demo_world();
    // une saison et une compétition sans nation, une édition, une entrée, sa qualification,
    // une ContinentalEdition, une ligne de chaque coefficient, une rencontre déplacée
    let w2 = from_bytes(&to_bytes(&w)).unwrap();
    assert_eq!(w2, w);
    assert_eq!(w2.validate(), Ok(()));
}

#[test]
fn validate_rejects_bad_continental_references() {
    // qualification vers une entrée absente ; ContinentalEdition d'une édition nationale ;
    // compétition continentale dans une saison nationale → Err avec la table nommée
}

#[test]
fn moving_a_fixture_keeps_its_first_date_and_index() {
    // move_fixture deux fois : moved_from = date d'origine, fixtures_of_team inchangé
}
```

- [ ] **Step 2: Run** `cargo test -p ofm-world` → échec.
- [ ] **Step 3: Implement.** Index dérivés : `fixtures_by_team` (rempli par `add_fixture` et `rebuild_indexes`), `qualification_by_entry: Vec<Option<u32>>`, `continental_by_edition: Vec<Option<u32>>`, `continental_seasons`, `continental_competitions`. `validate` : références des nouvelles tables ; une édition continentale appartient à une saison sans nation ; une `Qualification` par entrée d'édition `Continental` au plus. Mettre à jour `docs/SAVE-FORMAT.md` (version 4, nouvelles sections, champs ajoutés). Adapter tous les appelants (`ofm-sim`, `ofm-cli`) à `Option<NationId>`, sans changer leur comportement national.
- [ ] **Step 4: Run** `cargo test --workspace` → passe (le hash attendu de `demo_season_is_identical_on_every_platform` change avec le format : mettre à jour la constante, et le dire dans le message de commit).
- [ ] **Step 5: Commit** `feat(world): saisons et compétitions continentales, qualifications, coefficients, sauvegarde v4`

---

### Task 10: Génération : niveau des nations, compétitions continentales, historique inventé

**Files:**
- Modify: `crates/ofm-rules/src/rules.rs` (`Balance::nation_level`), `data/balance.toml`, `crates/ofm-world/src/generate/mod.rs`, `crates/ofm-world/src/generate/people.rs` (`ClubContext::nation_offset`), `crates/ofm-world/src/generate/seasons.rs` (classement d'élite complet)
- Create: `crates/ofm-world/src/generate/continental.rs`

**Interfaces:**
- Produces :
  - `pub struct NationLevel { pub best: i16, pub worst: i16, pub ranks: u8, pub reputation_per_tenth: u16 }` dans `Balance` (`Copy`) ; `data/balance.toml` : `nation_level = { best = 10, worst = -30, ranks = 55, reputation_per_tenth = 50 }` (initial, calibré en Task 18).
  - `pub fn nation_level_tenths(l: &NationLevel, strength: u8) -> i32` (rules) : `best + (worst − best) × (strength − 1) / (ranks − 1)`, `strength` borné à `ranks`.
  - Génération : `Nation::strength` = permutation de `1..=N` tirée par `stream(seed, KIND_STRENGTH, 0)` ; `club_level_tenths` ajoute `nation_level_tenths` ; la réputation des clubs est décalée de `nation_level_tenths × reputation_per_tenth`, bornée à l'intervalle de réputation existant (l'ordre des clubs dans une nation ne change pas).
  - `invent_previous_season` attribue une position à **toutes** les équipes d'élite (tirage par réputation sans remise), avec le vainqueur et le finaliste de coupe comme avant.
  - `pub(crate) fn add_continental(w: &mut World, seed: u64, first_year: i32, tops: &[Vec<TeamId>])` (si `rules.continental` existe) : une `Competition` par compétition continentale (`nation: None`, `kind: Continental`, `tier`, nom des données) et une `ContinentalSupercup` ; la saison continentale `first_year − 1` close et synthétique, avec pour chaque compétition une édition dont l'unique entrée a un bilan `Won` (tenants tirés par `draw_by_reputation` parmi tous les clubs d'élite, tous différents : la réputation décalée favorise les nations fortes) ; des `NationCoefficient` synthétiques pour `first_year − 6 ..= first_year − 1` : `best × (decay/1000)^(strength − 1)` en entiers, ±`noise_percent` tiré, `clubs = 4` ; des `ClubCoefficient` synthétiques pour les mêmes années : les 4 clubs d'élite les plus réputés de chaque nation reçoivent `valeur_nation × 2 × (4 − i) / 5` (i = 0..3). `first_year` = année de la saison continentale qui contient `params.start` (début au 1er juillet).

- [ ] **Step 1: Write the failing tests** (`generate/continental.rs`, `generate/mod.rs`)

```rust
#[test]
fn stronger_nations_have_stronger_elites() {
    let w = generate(&GenParams { nations: 8, ..GenParams::preset(WorldSize::Standard) }, &rules(), 42);
    // moyenne de team_strength-like (niveau moyen des joueurs d'élite) de la nation strength 1 > celle de strength 8
}

#[test]
fn continental_history_is_invented() {
    let w = generate(&GenParams::preset(WorldSize::Standard), &rules(), 42);
    assert_eq!(w.continental_competitions().len(), 4);
    let last = *w.continental_seasons().last().unwrap();
    assert!(w.seasons[last.index()].closed && w.seasons[last.index()].synthetic);
    for &e in w.editions_of_season(last) { assert_eq!(w.outcomes_of(e).len(), 1); }
    assert_eq!(w.nation_coefficients.len(), 8 * 6);
    // la nation de force 1 a le plus gros total sur 5 saisons dans au moins 9 graines sur 10
}

#[test]
fn previous_season_ranks_the_whole_top_division() { /* positions 1..=taille de l'élite, toutes distinctes */ }

#[test]
fn demo_world_without_continental_rules_still_generates() { /* rules.continental = None → aucune compétition continentale */ }
```

- [ ] **Step 2: Run** `cargo test -p ofm-world generate` → échec.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace` puis `cargo test -p ofm-sim --release calibration_targets_hold` : le calibrage national du 1a doit rester vert (le score ne dépend que des écarts). S'il échoue, réduire l'écart `best − worst` plutôt que toucher au modèle de score.
- [ ] **Step 5: Commit** `feat(world): niveau des nations et historique continental inventé`

---

### Task 11: Repos : décalage des rencontres nationales

**Files:**
- Modify: `crates/ofm-core/src/agenda.rs`, `crates/ofm-sim/src/lib.rs`, `crates/ofm-sim/src/plan.rs`, `crates/ofm-sim/src/knockout.rs` (`add_match`), `crates/ofm-sim/src/league.rs` (matchs d'appui)
- Create: `crates/ofm-sim/src/rest.rs`

**Interfaces:**
- Produces :
  - `Agenda::remove(&mut self, on: Date, item: &E) -> bool`.
  - `pub(crate) fn ensure_rest(sim: &mut Simulation, new: &[FixtureId])` : pour chaque nouvelle rencontre et chacune de ses deux équipes, chaque autre rencontre de l'équipe à moins de `min_rest_days` jours forme un conflit. Conflit entre une nationale et une continentale : la **nationale** est déplacée. Deux nationales ou deux continentales : `panic!` (défaut du moteur, message avec les deux rencontres). Déplacement : premier jour de `original ± 1, ± 2, ± 3` (dans cet ordre, `original` = `moved_from` ou la date) qui soit `> today`, dans la saison nationale de l'édition, hors `blocked_ranges` du calendrier de la nation, hors tout jour de jambe continentale (`leg_days` des saisons concernées), à au moins `min_rest_days` des jours réservés de la nation dans cette saison (`plan::reserved` : tours de coupe, supercoupe, barrages, match d'appui, sauf le jour d'origine de la rencontre déplacée), afin qu'une rencontre nationale créée plus tard ne la touche jamais, et où les deux équipes respectent le repos avec toutes leurs autres rencontres. Met à jour l'agenda (`remove` puis `push`) et `World::move_fixture`. Aucun jour : `panic!("repos impossible pour <rencontre> : …")`.
  - Appelé après `plan_season` (toutes les rencontres créées), dans `add_match` et partout où une rencontre naît.

- [ ] **Step 1: Write the failing tests** (`rest.rs`, rencontres posées à la main sur le monde démo, comme `a_fixture_is_played_on_its_day`)

```rust
#[test]
fn national_match_moves_away_from_a_continental_one() {
    // équipe A : championnat le samedi, rencontre continentale ajoutée le jeudi précédent → le championnat passe au dimanche
    assert_eq!(w.fixtures[league.index()].date, saturday.add_days(1));
    assert_eq!(w.fixtures[league.index()].moved_from, Some(saturday));
    assert_eq!(Simulation::new(w.clone()).agenda, sim.agenda);
}

#[test]
fn moved_fixture_respects_every_constraint() {
    // l'adversaire joue aussi le dimanche suivant en coupe : le match ne peut aller qu'au vendredi ;
    // jour d'une pause internationale exclu ; jamais <= today ; jamais hors saison
}

#[test]
#[should_panic(expected = "repos impossible")]
fn no_day_left_is_a_clear_panic() { /* rencontres de l'équipe tous les 3 jours autour */ }

#[test]
#[should_panic(expected = "deux rencontres nationales")]
fn national_conflict_is_an_engine_defect() {}
```

- [ ] **Step 2: Run** `cargo test -p ofm-sim rest` → échec.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace` → passe (aucun déplacement dans un monde sans rencontre continentale : les tests du 1a ne changent pas).
- [ ] **Step 5: Commit** `feat(sim): décalage des matchs nationaux pour garder trois jours de repos`

---

### Task 12: Ouverture de la saison continentale

**Files:**
- Create: `crates/ofm-sim/src/continental/mod.rs`, `crates/ofm-sim/src/continental/open.rs`, `crates/ofm-sim/src/continental/coefficient.rs` (lecture seulement à ce stade)
- Modify: `crates/ofm-sim/src/lib.rs` (`Due`, `Simulation::new`, `advance_day`, `new_game`, `advance_seasons`)

**Interfaces:**
- Consumes: Tasks 1, 3, 4, 5, 9, 10, 11.
- Produces :
  - `Due::ContinentalOpen(i32)` en **première** variante (avant `Draw`).
  - `pub(crate) fn open(sim: &mut Simulation, year: i32)` ; `pub(crate) fn pending(world: &World) -> Vec<(Date, Due)>` (ouverture à venir et tirages continentaux dus, voir ci-dessous) appelé par `Simulation::new`.
  - `coefficient.rs` : `pub fn nation_season_value(w: &World, nation: NationId, year: i32) -> u32` (ligne stockée, sinon calcul vivant de Task 16, 0 en attendant), `pub fn nation_coefficient(w, nation, last_year) -> u32` (somme `last_year − 4 ..= last_year`), `pub fn nation_ranking(w: &World, last_year: i32) -> Vec<NationId>` (total décroissant, puis la saison la plus récente, puis la précédente…, puis l'identifiant), `pub fn club_coefficient(w, team, last_year) -> u32`.
  - `new_game` refuse plus de `conf.ranks` nations : `NewGameError::Rules` avec le message « la confédération décrit 55 rangs : au plus 55 nations ».

Ouverture (`year` = année de début de la saison continentale) :
1. Rien si `rules.continental` est absent.
2. Rang de chaque nation : `nation_ranking(w, year − conf.access_delay)` ; places de performance : les 2 nations au plus grand `nation_season_value(·, year − 1)`.
3. Tenants : le vainqueur (`Reason::Won`) de chaque compétition continentale de la saison `year − 1`.
4. Pour chaque nation, sa dernière saison terminée : la plus récente dont l'élite a tous ses bilans et dont la coupe a son vainqueur ; `table` = équipes d'élite par position ; `allocate`.
5. Plans : `plan_all` sur les places occupées (Task 5). Les `moved_down` entrants directs mobiles les moins bien classés au coefficient de club entrent au barrage, voie principale (`Qualification.via` inchangé, `Entry.round` = barrage). Les `refused` repêchés en phase de ligue les moins bien classés n'entrent pas (Task 13 les ignore au moment du repêchage).
6. Saison sans nation (1er juillet `year` → 30 juin `year + 1`), une édition par compétition jouée, ses entrées (`round` = tour d'entrée, `seed` = rang de la nation), une `Qualification` par entrée, une `ContinentalEdition` (`final_venue` tiré par `Stream::Draw`, clé `(1 << 32) | edition`, parmi les 10 plus grands stades du monde hors de la nation de la dernière finale de cette compétition).
7. Supercoupe si les tenants de C1 et C2 existent et diffèrent : édition, deux entrées, une `ContinentalEdition` (`size = 0`), la rencontre à sa date sur son stade tiré, puis `ensure_rest`.
8. Agenda : `SeasonEnd` de la saison ; tirages dus aujourd'hui (Task 13) ; `ContinentalOpen(year + 1)` à sa date.

Agenda dérivé : `ContinentalOpen(last + 1)` à `max(open(last + 1), today)`, où `last` = année de la dernière saison continentale (synthétique comprise) ; tirages : voir Task 13.

- [ ] **Step 1: Write the failing tests** (`open.rs`)

```rust
#[test]
fn standard_world_opens_reduced_competitions() {
    let sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
    let w = sim.world();
    let season = *w.continental_seasons().last().unwrap();
    assert_eq!(w.seasons[season.index()].start, d(2026, 7, 1));
    let sizes: Vec<u16> = held_editions(w, season).iter().map(|e| w.continental_edition(*e).unwrap().size).collect();
    assert!(sizes[0] >= 24 && sizes[0] % 4 == 0);  // C1
    assert!(sizes[1] >= 12);                        // C2
    assert_eq!(sizes.len(), 3);                     // C1, C2, supercoupe : C3 non jouée
    for e in held_editions(w, season) { for &en in w.entries_of(e) { assert!(w.qualification_of(en).is_some()); } }
}

#[test]
fn calendar_year_nation_qualifies_from_last_finished_season() {
    // nation sur l'année civile : ses qualifiés viennent de sa saison 2025 (synthétique), pas de 2026 en cours
}

#[test]
fn more_nations_than_ranks_is_refused() {
    // 56 nations (GenParams réduits) → NewGameError dont le message contient "au plus 55 nations"
}

#[test]
fn no_continental_rules_means_no_continental_play() {
    // rules.continental = None → new_game passe, aucune saison continentale ouverte, saison démo identique au 1a
}

#[test]
fn rebuilt_agenda_includes_continental_dues() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
    sim.advance_until(d(2026, 7, 20));
    assert_eq!(Simulation::new(sim.world().clone()).agenda, sim.agenda);
}
```

- [ ] **Step 2: Run** `cargo test -p ofm-sim continental` → échec.
- [ ] **Step 3: Implement.** `advance_seasons` ne compte que les saisons nationales.
- [ ] **Step 4: Run** `cargo test --workspace` → passe.
- [ ] **Step 5: Commit** `feat(sim): ouverture de la saison continentale, qualification et plans`

---

### Task 13: Tours préliminaires et repêchages

**Files:**
- Create: `crates/ofm-sim/src/continental/qualifying.rs`
- Modify: `crates/ofm-sim/src/continental/mod.rs`, `crates/ofm-sim/src/knockout.rs` (`tie_rule`, `decisive_leg` : `Continental` → prolongation puis tirs au but, `ContinentalSupercup` → tirs au but ; jamais de « match décisif » pour un tour `League`), `crates/ofm-sim/src/lib.rs` (`advance_day` aiguille `Draw` et `progress` vers le continental)

**Interfaces:**
- Produces :
  - `pub(crate) fn alive(w: &World, edition: EditionId, stage: Stage) -> Vec<(TeamId, Option<Path>)>` : entrées dont le tour d'entrée ≤ `stage`, pas éliminées avant, avec leur voie à ce tour (`winners_path` appliqué depuis le tour d'entrée).
  - `pub(crate) fn draw(sim: &mut Simulation, edition: EditionId, stage: Stage)` : aiguillage (qualificatif ici, phase de ligue et phase finale en Tasks 14-15).
  - `pub(crate) fn progress(sim: &mut Simulation, edition: EditionId)` : après une journée de matchs.
  - `pub(crate) fn stage_complete(w: &World, edition: EditionId, stage: Stage) -> bool` et `pub(crate) fn feeders(w: &World, edition: EditionId, stage: Stage) -> Vec<(EditionId, Stage)>` (tour précédent de la même compétition + tours sources des lignes `losers` qui visent ce tour).

Tirage d'un tour qualificatif, par voie : les `exempt()` mieux classés au coefficient du club (`club_coefficient(w, t, year − 1)`) montent sans jouer ; les autres se répartissent en têtes de série (moitié haute) et non têtes de série, appariées au hasard sans deux clubs d'une même nation (retour arrière, puis sans la contrainte s'il n'y a pas de solution) ; l'ordre des matchs est tiré. Jambe 1 : jours `leg_days(stage, 0)` répartis selon les poids (`assign_days`) ; jambe 2 : même jour de semaine, jambe `leg_days(stage, 1)` ; deux clubs d'une même ville ne reçoivent pas le même jour (échange de jour entre deux matchs). Puis `ensure_rest`.

Fin d'un tour (tous ses matchs joués) : chaque perdant reçoit son bilan `Eliminated { round: stage, fixture }` ; s'il existe une ligne `losers` depuis `(compétition, stage, voie)` vers une compétition jouée, il y entre, sauf s'il fait partie des `refused` repêchés en phase de ligue les moins bien classés au coefficient de club (Task 5) (`Entry` au tour visé, `Qualification { via: Via::Dropped { competition, stage }, path }`). Puis, pour chaque tour de chaque édition continentale ouverte dont tous les `feeders` sont complets, qui a des matchs à tirer et pas encore de rencontre : `Due::Draw(edition, stage)` le **lendemain** (date dérivable : dernière rencontre des tours sources + 1 jour, ou date d'ouverture si aucun, jamais avant `today`). Un tour à 0 match est complet dès que ses sources le sont. `pending` (Task 12) dérive les mêmes tirages.

- [ ] **Step 1: Write the failing tests** (monde de 40 nations allégé : `GenParams { nations: 40, clubs: 960, persons: 960 * PERSONS_PER_CLUB, ..preset(Full) }`, une fonction `forty()` dans `test_support`)

```rust
#[test]
fn qualifying_rounds_follow_the_plan() {
    let mut sim = new_game(&forty(), rules(), 42).unwrap();
    sim.advance_until(d(2026, 8, 28));
    // pour chaque (édition, tour, voie) du plan : nombre de matchs = 2 × ties ; aucun club de la même nation face à face
    // (tirage sans relâchement sur cette graine) ; chaque club présent a joué ou est monté ; tours joués aux dates des données
}

#[test]
fn dropped_club_is_never_in_two_editions_at_once() {
    // tout perdant de Q2 de C1 (voie des champions) a un bilan Eliminated dans C1 et une entrée en Q3 de C2 ;
    // aucun club n'a deux entrées continentales sans bilan à la même date
}

#[test]
fn losers_of_an_unplayed_competition_go_home() {
    // monde standard : C3 non jouée → les perdants de C2 n'entrent nulle part, leur bilan existe
}

#[test]
fn reload_after_a_draw_continues_identically() {
    // advance jusqu'au lendemain du tirage de Q2, sauvegarde/chargement, même suite (hash) qu'en continu
}
```

- [ ] **Step 2: Run** `cargo test -p ofm-sim qualifying` → échec.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace` → passe.
- [ ] **Step 5: Commit** `feat(sim): tours préliminaires continentaux, exemptions et repêchages`

---

### Task 14: Phase de ligue

**Files:**
- Create: `crates/ofm-sim/src/continental/league.rs`

**Interfaces:**
- Consumes: `draw_league_phase` (Task 6), critères (Task 7), `alive`, `ensure_rest`.
- Produces :
  - `pub fn league_phase_ranking(w: &World, edition: EditionId) -> Ranking` (publique, pour la CLI) : rencontres du tour `League`, points de la confédération (3/1/0 de `defaults.points`), `tie_breakers` de la compétition, coefficients des clubs (`club_coefficient(·, year − 1)`), tirage au sort `Stream::Lots`, clé `edition`.
  - Tirage (`Due::Draw(edition, League)`) : présents = `alive(…, League)` ; leur nombre doit valoir `size` (sinon `panic!` avec les deux nombres) ; ordre des chapeaux : tenant de cette compétition d'abord (C1 seulement), puis coefficient décroissant, puis identifiant ; `draw_league_phase` avec `Stream::Draw` ; chaque journée j aux jours de `leg_days(League, j − 1)` répartis par poids, deux clubs d'une même ville jamais à domicile le même jour ; `ensure_rest`.
  - Fin de phase (toutes les rencontres jouées) : les clubs classés au-delà de `3·B/2` reçoivent `Eliminated { round: League, fixture: None }` ; le tirage des barrages est dû le lendemain.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn league_phase_is_drawn_and_played_as_in_reality() {
    let mut sim = new_game(&forty(), rules(), 42).unwrap();
    sim.advance_until(d(2027, 1, 29));
    // chaque édition : 36 clubs, 8 matchs chacun (6 en C3), 4 à domicile ; journées aux dates 2026-27 ;
    // C1 J1 sur trois jours, J8 un seul mercredi ; aucun adversaire de sa nation (relaxed = 0 sur cette graine) ;
    // league_phase_ranking : 36 lignes, 12 éliminés avec leur bilan
}

#[test]
fn same_city_clubs_never_host_the_same_day() {}
```

- [ ] **Step 2: Run** → échec.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace` → passe.
- [ ] **Step 5: Commit** `feat(sim): phase de ligue continentale`

---

### Task 15: Phase finale, finale et supercoupe

**Files:**
- Create: `crates/ofm-sim/src/continental/knockout.rs`

**Interfaces:**
- Consumes: `bracket_size`, `knockout_stages`, `playoff_pairs`, `draw_playoffs`, `draw_bracket` (Task 8) ; `league_phase_ranking`.
- Produces :
  - `pub(crate) fn held_seed(w: &World, edition: EditionId, team: TeamId) -> u16` : place de phase de ligue du club, ou la meilleure des places des clubs qu'il a éliminés en phase finale.
  - Barrages : `draw_playoffs`, rencontres dans l'ordre des paires ; la tête de série reçoit au retour.
  - Premier tour du tableau : `draw_bracket`, rencontres **créées dans l'ordre du tableau** ; le club direct reçoit au retour.
  - Tours suivants : à la fin d'un tour, les vainqueurs des matchs 2k et 2k+1 (ordre de création) se rencontrent ; le club au plus petit `held_seed` reçoit au retour.
  - Finale : un match sur `final_venue` à `leg_days(Final, 0)`, « recevant » le vainqueur de la première demie ; fin : bilans comme `knockout::finish` (1 vainqueur, 2 finaliste, 0 sinon).
  - Supercoupe continentale : bilans à la fin de son match unique (tirs au but directs).

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn knockout_follows_the_fixed_bracket() {
    let mut sim = new_game(&forty(), rules(), 42).unwrap();
    sim.advance_until(d(2027, 6, 6));
    // C1 : barrages 9-16 contre 17-24 selon les paires ; 1er et 2e dans deux moitiés ; retour chez le held_seed le plus petit ;
    // finale le 5 juin 2027 sur final_venue ; un bilan Won et un 2 par compétition ; toutes les entrées ont un bilan
}

#[test]
fn reduced_bracket_starts_at_quarter_finals() {
    // monde standard : C2 de 16 → barrages 5-12, quarts avec 1-4, pas de huitièmes
}

#[test]
fn supercup_is_played_in_august() {}
```

- [ ] **Step 2: Run** → échec.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace` → passe.
- [ ] **Step 5: Commit** `feat(sim): phase finale à tableau fixe, finales et supercoupe continentale`

---

### Task 16: Coefficients d'une saison et clôture

**Files:**
- Modify: `crates/ofm-sim/src/continental/coefficient.rs`, `crates/ofm-sim/src/season.rs` (`close_season` aiguille les saisons sans nation)

**Interfaces:**
- Produces :
  - `pub fn season_points(w: &World, season: SeasonId) -> (BTreeMap<NationId, (u64, u16)>, BTreeMap<TeamId, u64>)` : pour la saison continentale `season`, points de nation par nation (total, nombre de clubs distincts engagés dans C1, C2, C3) et points de club ; supercoupe exclue. Nation : `nation_match_points` de chaque rencontre (score prolongation comprise), `league_phase_bonus` selon le rang final, `knockout_bonus` de chaque tour de la phase finale atteint. Club : `club_match_points`, bonus de phase de ligue (en C2 et C3 : `max(points de match de phase de ligue, minimum) + bonus de place`), bonus des tours atteints, et pour un club éliminé en tour qualificatif de C3 `qualifying_exit[stage − 1]`.
  - `nation_season_value` et `club_coefficient` (Task 12) utilisent ce calcul vivant quand la saison n'a pas encore de ligne.
  - Clôture (`SeasonEnd` d'une saison sans nation, le 30 juin) : toutes les entrées ont un bilan (sinon `panic!` comme au 1a), une `NationCoefficient` par nation engagée et une `ClubCoefficient` par club engagé, `closed = true`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn season_points_follow_the_real_scale() {
    // saison fabriquée : un club de nation A qui gagne 2 matchs de Q1 (1 000 chacun), puis 1er de la phase de ligue de C1
    // avec 6 victoires, 2 nuls → nation : 2 000 + 6×2 000 + 2×1 000 + 12 000 ; club : 6×2 000 + 2×1 000 + 12 000
}

#[test]
fn closing_writes_coefficients_and_feeds_the_access_list() {
    let mut sim = new_game(&forty(), rules(), 42).unwrap();
    sim.advance_until(d(2027, 7, 1));
    let w = sim.world();
    // une NationCoefficient non synthétique par nation engagée en 2026 ; la saison 2026 close ;
    // la saison 2027 ouverte avec les rangs de nation_ranking(w, 2025)
}
```

- [ ] **Step 2: Run** → échec.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace` → passe.
- [ ] **Step 5: Commit** `feat(sim): coefficients de saison et clôture continentale`

---

### Task 17: Interface en ligne de commande

**Files:**
- Modify: `crates/ofm-cli/src/main.rs`, `CLAUDE.md` (section Commandes)

**Interfaces:**
- Consumes: `league_phase_ranking`, `nation_ranking`, `nation_coefficient`, `nation_season_value`, `club_coefficient`, `domestic_berths`, `Qualification`.
- Produces (sorties en français) :
  - `ofm classement monde.ofm --competition <nom>` : pour une compétition continentale, le classement de la phase de ligue de la saison continentale en cours (rang, club et code de nation, J G N P BP BC Pts, critère de séparation) puis les tours à élimination directe joués (« Barrages : A 2-1 B, 1-1 a.p., 4-3 t.a.b. »).
  - `ofm calendrier` : les rencontres continentales apparaissent avec le nom de la compétition et du tour ; un match déplacé porte « (décalé du <jour> <date>) ».
  - `ofm palmares` : une section « Coupes continentales » (vainqueur de chaque compétition et de la supercoupe par saison, inventées comprises).
  - `ofm coefficients monde.ofm [--clubs]` : rang, nation, valeurs des 5 saisons (`12,345`), total, places de la saison n+2 (`C1 4 · C2 2 · C3 1`) ; `--clubs` : les 40 meilleurs coefficients de club.
  - `ofm qualification monde.ofm --club <nom> [--nation <nom>]` : qualifié → compétition, tour d'entrée, voie, raison (« 2e du championnat, place de C1 de la nation classée 3e ») ; sinon → rang de la nation, position du club dans sa dernière saison terminée, places de sa nation et la dernière position qualificative.
  - `ofm info` : saison continentale en cours, compétitions jouées avec leur taille, prochain tirage.

- [ ] **Step 1: Write the failing tests** (tests unitaires de `main.rs`, comme ceux du 1a, sur un monde standard avancé au 1er octobre 2026)

```rust
#[test]
fn continental_table_lines() { /* 1re ligne d'en-tête, puis size lignes, critère affiché pour deux égalités */ }
#[test]
fn qualification_explains_both_cases() { /* un club qualifié et un club non qualifié de la même nation */ }
#[test]
fn coefficients_lines_show_five_seasons_and_places() {}
#[test]
fn moved_match_is_marked() {}
```

- [ ] **Step 2: Run** `cargo test -p ofm-cli` → échec.
- [ ] **Step 3: Implement** ; aide (`usage`) et section Commandes de `CLAUDE.md` mises à jour.
- [ ] **Step 4: Run** `cargo test --workspace`, puis à la main : `cargo run --release -p ofm-cli -- nouveau monde.ofm --taille standard --graine 42`, `simuler monde.ofm --jusqu-au 2026-10-01`, `classement monde.ofm --competition "Coupe des Étoiles"`, `qualification monde.ofm --club <un club>` : sorties lisibles.
- [ ] **Step 5: Commit** `feat(cli): classements, coefficients et qualifications continentales`

---

### Task 18: Critère de sortie, calibrage, budgets, documentation

**Files:**
- Create: `crates/ofm-sim/tests/milestone1b.rs`
- Modify: `crates/ofm-sim/tests/milestone1a.rs` (journée la plus chargée), `data/balance.toml`, `data/continental/confederation.toml` (`history`), `CLAUDE.md` (état, architecture), `docs/superpowers/specs/2026-12-14-jalon-1b-coupes-continentales-design.md` (valeurs calibrées, §5.12)

**Interfaces:**
- Consumes: tout ce qui précède.

- [ ] **Step 1: Write the tests**

```rust
#[test]
#[cfg_attr(debug_assertions, ignore = "critère mesuré en --release")]
fn exit_criterion_three_continental_seasons() {
    let mut sim = new_game(&forty(), rules(), 42).unwrap();
    sim.advance_until(d(2029, 7, 1));
    let w = sim.world();
    for year in 2026..2029 {
        // trois éditions jouées, chacune avec 36 clubs en phase de ligue ; toute entrée continentale a sa Qualification ;
        // toute entrée a un bilan ; les rangs des qualifications valent nation_ranking(w, year - 2)
    }
    // repos : pour chaque équipe, rencontres triées par date, écart minimal >= 3 jours
    // reproductible : crc32(to_bytes) identique sur une seconde exécution
}

#[test]
#[cfg_attr(debug_assertions, ignore = "calibrage mesuré en --release")]
fn nation_levels_are_calibrated() {
    // monde de 40 nations, 10 saisons :
    // clubs des 5 nations les plus fortes : au moins 60 % des C1 ;
    // coefficient du 1er / coefficient du 20e entre 3 et 6 ;
    // au moins 7 des 10 nations les plus fortes dans le top 10 du classement final
}

#[test]
fn demo_world_has_no_continental_play() {}

#[test]
fn no_national_midweek_match_in_a_continental_week() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
    sim.advance_seasons(1);
    let w = sim.world();
    // toute rencontre nationale non décalée (moved_from == None) du mardi au jeudi tombe hors des
    // semaines continentales (national_continental_weeks, exposée en pub pour ce test)
}

#[test]
fn standard_season_runs_with_reduced_competitions() {}

#[test]
#[cfg_attr(debug_assertions, ignore = "mesuré en --release")]
fn reload_mid_continental_season_continues_identically() {
    // monde standard arrêté pendant la phase de ligue (1er décembre 2026) : sauvegarde, chargement, même état au 1er juillet 2027
}
```

Dans `milestone1a.rs`, `full_world_busiest_day_under_one_second` mesure aussi le jour de la 1re journée de C1 (8 septembre 2026) du monde complet.

- [ ] **Step 2: Run** `cargo test --workspace --release` → les tests de calibrage échouent probablement avec les valeurs initiales.
- [ ] **Step 3: Calibrate** `nation_level` (`balance.toml`) et `history` (`confederation.toml`) par simulation de masse jusqu'au vert ; la courbe de départ doit égaler l'équilibre atteint (comparer les valeurs de saison moyennes par rang de force après 10 saisons). Noter les valeurs retenues et les mesures dans la conception (§5.12) et en commentaire des fichiers de données.
- [ ] **Step 4: Run** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo test --workspace --release` → tout passe.
- [ ] **Step 5: Docs.** `CLAUDE.md` : « État : jalon 1b terminé (coupes continentales). Prochain : jalon 2 (moteur de match). », bloc d'architecture (`ofm-rules` : règles continentales ; `ofm-sim` : saison continentale ; `data/continental/`), commandes `coefficients` et `qualification`.
- [ ] **Step 6: Commit** `test(sim): critère de sortie du jalon 1b, calibrage du niveau des nations` puis `docs: jalon 1b terminé`.

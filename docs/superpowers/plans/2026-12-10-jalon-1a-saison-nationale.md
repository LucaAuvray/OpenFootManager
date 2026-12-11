# Jalon 1a — Saison nationale réaliste : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** le monde généré au jalon 0 vit : chaque nation enchaîne des saisons réalistes (championnats, barrages, coupe, supercoupe) sur son propre calendrier, sans intervention, de façon reproductible et expliquée.

**Architecture:** deux nouvelles crates. `ofm-rules` : règles en données (TOML), résolution de l'héritage, validation, et algorithmes purs (dates, calendrier, round-robin, classement, formes de coupe et de barrage) ; aucune dépendance à `ofm-world`. `ofm-sim` : la journée de simulation, pilotée par un agenda d'échéances dérivé des tables. `ofm-world` stocke les règles résolues dans la partie, gagne les tables de saisons, éditions, participations, rencontres et bilans, et son générateur applique les profils de nation.

**Tech Stack:** Rust 1.99 stable, édition 2024 ; `serde` 1, `postcard` 1, `lz4_flex` 0.14, `crc32fast` 1 (existants) ; **nouveau : `toml` 1** (features par défaut : `parse` + `serde`, API `toml::from_str` vérifiée dans Context7).

**Spec:** `docs/superpowers/specs/2026-12-10-jalon-1a-saison-nationale-design.md` (lire en entier, annexe A comprise), `CLAUDE.md`, `docs/SAVE-FORMAT.md`.

## Global Constraints

- Charte clean-room (`PROVENANCE.md`) : aucun nom, format exact ou valeur d'un jeu commercial ; aucun nom de ligue, de marque ou de jeu dans le code, les données ou les docs. Ne rien lire hors du dépôt.
- Dépendances : celles du jalon 0 plus `toml = "1"` (dans `[workspace.dependencies]`). Aucune autre. `postcard` en dev-dependency de `ofm-rules` pour un test.
- Crates de simulation (`ofm-core`, `ofm-rules`, `ofm-world`, `ofm-sim`) : aucune dépendance graphique, réseau ou plateforme ; aucun flottant ; aucun aléa hors de `ofm_core::Rng`.
- Aucune itération sur `HashMap`/`HashSet` dans du code qui influe sur le résultat (`BTreeMap`, `BTreeSet`, `Vec` trié).
- Flux RNG à valeur explicite, jamais renumérotés : `WorldGen = 1` (existant), `Calendar = 2`, `Draw = 3`, `Results = 4`, `Lots = 5`. Clés : calendrier `(season << 8) | tier`, tirage `(edition << 8) | round`, résultat `fixture`, tirage au sort de classement `edition`.
- Repos minimum entre deux matchs d'une équipe : `min_rest_days = 3` (au moins 72 h), garanti par construction et vérifié par test.
- Une ligne de table n'est jamais supprimée. Les tables de compétition grandissent par les méthodes `World::add_*`, qui tiennent leurs index à jour.
- `meta.today` = prochain jour à simuler : une rencontre de date `< today` a un score, une rencontre de date `>= today` n'en a pas (invariant vérifié par `World::validate`).
- Sauvegarde : `FORMAT_VERSION = 2`, sans migration ; l'agenda et les index ne sont jamais sauvegardés.
- Budgets (`--release`, échec du test si dépassement) : journée la plus chargée du monde complet < 1 s ; saison d'une nation à 3 divisions < 2 min ; monde standard après une saison : sauvegarde < 2 s et < 50 Mo, chargement < 2 s.
- Données TOML : clés en anglais (comme le code) ; noms de compétitions générés en anglais neutre comme au jalon 0 (`"{nation} Division {t}"`, `"{nation} Cup"`, `"{nation} Super Cup"`, `"{nation} Play-off {t}"`, `"{nation} Decider"`).
- Code, identifiants, commentaires en anglais ; messages de la CLI, messages d'erreur, docs en français.
- Un raccourci connu porte un commentaire `// shortcut: <limite>, <quand le lever>`.
- Chaque commit passe `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo test --workspace`. Messages de commit en français, suivis de `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Les données livrées (`data/`) sont des valeurs initiales. Si un test de faisabilité échoue, on ajuste les données (dates, tailles de pyramide), jamais l'algorithme pour faire passer une donnée.

## Review Focus

1. Nation minuscule (1, 15 ou 24 clubs : une seule division, aucune frontière, coupe à un club, supercoupe à moins de deux participants distincts) → la saison se termine, aucune panique. Test : Task 14 `tiny_nations_complete_a_season`.
2. Fichier de règles invalide (clé inconnue, jour de semaine mal écrit, 29 février, calendrier impossible à tenir) → `ofm nouveau` échoue avec un message qui nomme le fichier et la clé, jamais de panique ni d'erreur découverte en cours de saison. Tests : Task 3 `unknown_key_names_file_and_key`, Task 12 `infeasible_calendar_is_reported_at_creation`.
3. Partie sauvegardée en pleine saison (tirage de coupe à venir, finale de supercoupe pas encore créée, barrages en cours) puis rechargée → l'agenda reconstruit est identique et la suite est identique. Tests : Task 10 `rebuilt_agenda_equals_live_agenda`, Task 16 `reload_mid_season_continues_identically`.
4. Championnat à nombre impair d'équipes et égalités parfaites → calendrier avec exempt, classement déterministe et expliqué (tirage au sort ou match d'appui). Tests : Task 4 `odd_team_count_gets_one_bye_per_round`, Task 5 `lots_break_complete_ties_deterministically`, Task 13 `decider_is_played_for_a_decisive_two_team_tie`.
5. Nom saisi en CLI avec une autre casse, des accents, ou ambigu → résolution insensible à la casse, message français listant les candidats. Test : Task 15 `find_by_name_cases`.

---

## Structure des fichiers

```
Cargo.toml                                  + toml, ofm-rules, ofm-sim
data/defaults.toml                          points, manches, égalité, repos, fenêtres internationales
data/balance.toml                           modèle de score grossier, durée de prolongation des contrats
data/calendars/autumn-spring-break.toml     août-mai avec trêve d'hiver
data/calendars/autumn-spring-festive.toml   août-mai sans trêve, journées des fêtes
data/calendars/calendar-year.toml           année civile
data/nations/{compact,broad,ladder,quartet}.toml   profils de nation
crates/ofm-core/src/date.rs                 + Weekday, Date::weekday
crates/ofm-core/src/rng.rs                  + flux Calendar, Draw, Results, Lots
crates/ofm-core/src/agenda.rs               Agenda<E> : échéances datées
crates/ofm-rules/src/lib.rs                 réexports
crates/ofm-rules/src/date_rule.rs           DateRule, Align, Interval
crates/ofm-rules/src/rules.rs               types de règles, RuleSet, chargement, héritage, validation
crates/ofm-rules/src/schedule.rs            round-robin
crates/ofm-rules/src/ranking.rs             classement, départages, explication
crates/ofm-rules/src/format.rs              pyramide, forme de coupe, appariements, vérification d'une nation
crates/ofm-rules/src/calendar.rs            dates d'une saison, jours bloqués, plan des journées
crates/ofm-world/src/model.rs               + Season, Edition, Entry, Fixture, Score, Outcome, Reason
crates/ofm-world/src/ids.rs                 + SeasonId, EditionId, EntryId, FixtureId, OutcomeId
crates/ofm-world/src/competition.rs         add_*, requêtes de compétition, open_season
crates/ofm-world/src/world.rs               tables, index, validation
crates/ofm-world/src/save.rs                version 2, nouvelles sections
crates/ofm-world/src/generate/mod.rs        profils, pyramides, compétitions
crates/ofm-world/src/generate/seasons.rs    saison précédente inventée, première saison
crates/ofm-world/src/generate/people.rs     contrats alignés sur la saison de la nation
crates/ofm-sim/src/lib.rs                   Simulation, Due, DayReport, new_game
crates/ofm-sim/src/result.rs                force d'une équipe, score, prolongation, tirs au but
crates/ofm-sim/src/knockout.rs              tirages, égalités, coupe, supercoupe, outcomes à élimination
crates/ofm-sim/src/plan.rs                  calendrier d'une saison, faisabilité
crates/ofm-sim/src/league.rs                clôture de championnat, match d'appui, barrages
crates/ofm-sim/src/season.rs                fin de saison, passages, saison suivante
crates/ofm-sim/tests/milestone1a.rs         critère de sortie, budgets, calibrage
crates/ofm-cli/src/main.rs                  nouveau, simuler, classement, calendrier, palmares, info
docs/SAVE-FORMAT.md, docs/SPEC.md, CLAUDE.md
```

---

### Task 1: `ofm-core` — jour de la semaine, nouveaux flux RNG, agenda

**Files:**
- Modify: `crates/ofm-core/src/date.rs`, `crates/ofm-core/src/rng.rs`, `crates/ofm-core/src/lib.rs`
- Create: `crates/ofm-core/src/agenda.rs`

**Interfaces:**
- Produces :
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum Weekday { Mon, Tue, Wed, Thu, Fri, Sat, Sun }` ; `Weekday::ALL: [Weekday; 7]` ; `Weekday::index(self) -> u8` (lundi = 0) ; `Weekday::from_index(i: u8) -> Weekday` (modulo 7).
  - `Date::weekday(self) -> Weekday` (le 1970-01-01 est un jeudi).
  - `Stream::{Calendar = 2, Draw = 3, Results = 4, Lots = 5}`.
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct Agenda<E: Ord>` avec `Default`, `push(&mut self, on: Date, item: E)`, `take_day(&mut self, on: Date) -> Vec<E>` (triés, sans doublon, retirés), `next_day(&self) -> Option<Date>`, `len(&self) -> usize`, `is_empty(&self) -> bool`. Stockage `BTreeMap<Date, BTreeSet<E>>`.
  - `lib.rs` : `pub use agenda::Agenda; pub use date::{Date, Weekday};`.

- [ ] **Step 1: Tests** (modules `#[cfg(test)]` de `date.rs`, `rng.rs`, `agenda.rs`)

```rust
#[test]
fn weekday_of_known_dates() {
    let wd = |y, m, d| Date::from_ymd(y, m, d).unwrap().weekday();
    assert_eq!(wd(1970, 1, 1), Weekday::Thu);
    assert_eq!(wd(1969, 12, 31), Weekday::Wed);
    assert_eq!(wd(2000, 2, 29), Weekday::Tue);
    assert_eq!(wd(2026, 7, 1), Weekday::Wed);
    assert_eq!(wd(2026, 8, 8), Weekday::Sat);
    assert_eq!(wd(2027, 5, 8), Weekday::Sat);
    assert_eq!(Weekday::from_index(7), Weekday::Mon);
}

#[test]
fn new_streams_are_distinct() {
    let first = |s| Rng::substream(42, s, 0).next_u64();
    let all = [first(Stream::WorldGen), first(Stream::Calendar), first(Stream::Draw),
               first(Stream::Results), first(Stream::Lots)];
    for i in 0..all.len() { for j in i + 1..all.len() { assert_ne!(all[i], all[j]); } }
    assert_eq!(Stream::Lots as u64, 5);
}

#[test]
fn agenda_returns_a_day_sorted_once() {
    let (d1, d2) = (Date::from_days(10), Date::from_days(12));
    let mut a = Agenda::default();
    a.push(d2, 5); a.push(d1, 3); a.push(d1, 1); a.push(d1, 3);
    assert_eq!((a.len(), a.next_day()), (3, Some(d1)));
    assert_eq!(a.take_day(d1), [1, 3]);
    assert_eq!(a.take_day(d1), Vec::<i32>::new());
    assert_eq!(a.next_day(), Some(d2));
}
```

- [ ] **Step 2: Lancer** `cargo test -p ofm-core` → échec de compilation (`Weekday`, `Agenda` absents).
- [ ] **Step 3: Implémenter.** `weekday` : `Weekday::from_index(((self.0 + 3).rem_euclid(7)) as u8)`. `len` compte les éléments de tous les jours.
- [ ] **Step 4: Lancer** `cargo test -p ofm-core` → PASS ; `cargo clippy -p ofm-core --all-targets -- -D warnings` → propre.
- [ ] **Step 5: Commit** `feat(core): jour de la semaine, flux RNG du jalon 1 et agenda d'échéances`

---

### Task 2: `ofm-rules` — crate et règles de date

**Files:**
- Modify: `Cargo.toml` (workspace : `toml = "1"`, `ofm-rules = { path = "crates/ofm-rules" }`)
- Create: `crates/ofm-rules/Cargo.toml` (deps `ofm-core`, `serde`, `toml` ; dev-dep `postcard`), `crates/ofm-rules/src/lib.rs`, `crates/ofm-rules/src/date_rule.rs`

**Interfaces:**
- Produces :
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum Align { #[default] After, Before, Nearest }`.
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)] #[serde(deny_unknown_fields)] pub struct DateRule { #[serde(default)] pub year: u8, pub month: u8, pub day: u8, #[serde(default)] pub weekday: Option<Weekday>, #[serde(default)] pub align: Align }` : la date `day/month` de l'année `base + year`, puis, si `weekday`, le premier jour de ce nom à partir de cette date (`After`), le dernier jusqu'à elle (`Before`) ou le plus proche (`Nearest`, à égalité impossible).
  - `DateRule::resolve(&self, base_year: i32) -> Date` (règle supposée valide) ; `DateRule::check(&self) -> Result<(), String>` : `year <= 1`, `month` 1..=12, `day` ≥ 1 et existant **chaque** année (février ≤ 28).
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)] #[serde(deny_unknown_fields)] pub struct Interval { pub start: DateRule, pub days: u16 }` ; `Interval::resolve(&self, base_year: i32) -> (Date, Date)` bornes incluses (`days` jours) ; `Interval::check` : `days >= 1` et `start.check()`.

- [ ] **Step 1: Tests** (`date_rule.rs`)

```rust
fn d(y: i32, m: u8, day: u8) -> Date { Date::from_ymd(y, m, day).unwrap() }

#[test]
fn resolves_plain_and_weekday_rules() {
    let sat = DateRule { month: 8, day: 8, weekday: Some(Weekday::Sat), ..Default::default() };
    assert_eq!(sat.resolve(2026), d(2026, 8, 8));
    assert_eq!(sat.resolve(2027), d(2027, 8, 14));
    let nearest = DateRule { year: 1, month: 5, day: 9, weekday: Some(Weekday::Sat), align: Align::Nearest };
    assert_eq!(nearest.resolve(2026), d(2027, 5, 8));
    let before = DateRule { month: 5, day: 9, weekday: Some(Weekday::Fri), align: Align::Before, ..Default::default() };
    assert_eq!(before.resolve(2026), d(2026, 5, 8));
    assert_eq!(DateRule { year: 1, month: 6, day: 30, ..Default::default() }.resolve(2026), d(2027, 6, 30));
}

#[test]
fn interval_is_inclusive() {
    let i = Interval { start: DateRule { month: 12, day: 22, ..Default::default() }, days: 14 };
    assert_eq!(i.resolve(2026), (d(2026, 12, 22), d(2027, 1, 4)));
}

#[test]
fn check_rejects_impossible_rules() {
    for (year, month, day) in [(0, 13, 1), (0, 0, 1), (0, 4, 31), (0, 2, 29), (0, 1, 0), (2, 1, 1)] {
        assert!(DateRule { year, month, day, ..Default::default() }.check().is_err(), "{year} {month} {day}");
    }
    assert!(DateRule { month: 2, day: 28, ..Default::default() }.check().is_ok());
}

#[test]
fn parses_toml_with_defaults_and_rejects_unknown_keys() {
    let r: DateRule = toml::from_str("month = 8\nday = 8\nweekday = \"sat\"").unwrap();
    assert_eq!((r.year, r.align), (0, Align::After));
    assert!(toml::from_str::<DateRule>("month = 8\nday = 8\nwekday = \"sat\"").is_err());
    assert!(toml::from_str::<DateRule>("month = 8\nday = 8\nweekday = \"samedi\"").is_err());
}
```

- [ ] **Step 2: Lancer** `cargo test -p ofm-rules` → échec de compilation.
- [ ] **Step 3: Implémenter** `date_rule.rs` ; `lib.rs` : `mod date_rule; pub use date_rule::{Align, DateRule, Interval};`.
- [ ] **Step 4: Lancer** `cargo test -p ofm-rules` → PASS.
- [ ] **Step 5: Commit** `feat(rules): crate ofm-rules et règles de date`

---

### Task 3: `ofm-rules` — jeu de règles, chargement, héritage, validation, données livrées

**Files:**
- Create: `crates/ofm-rules/src/rules.rs`, tous les fichiers de `data/`
- Modify: `crates/ofm-rules/src/lib.rs`

**Interfaces:**
- Produces (toutes les structures : `#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)] #[serde(deny_unknown_fields)]` ; énumérations `#[serde(rename_all = "snake_case")]` avec un `#[default]` sur la première variante ; jamais `skip_serializing_if` ni `untagged`, incompatibles avec postcard) :
  - `Points { win: u8, draw: u8, loss: u8 }`
  - `enum Tie { ExtraTimeThenPenalties, Penalties, BetterRanked }`
  - `enum Criterion { GoalDifference, GoalsFor, HeadToHeadPoints, HeadToHeadGoalDifference, HeadToHeadGoalsFor, Wins, AwayWins, AwayGoalsFor }` (les points passent toujours en premier, implicitement)
  - `enum LastResort { Lots, Decider }`
  - `Defaults { min_rest_days: u8, legs: u8, tie: Tie, points: Points, international_windows: Vec<Interval> }` (fenêtres résolues avec l'année civile comme base)
  - `WeekendDay { day: Weekday, weight: u8 }`
  - `SupercupDates { opening: DateRule, midseason: DateRule }`
  - `CalendarModel { name: String, season_start: DateRule, season_end: DateRule, league_start: DateRule, league_end: DateRule, weekend: Vec<WeekendDay>, midweek: Weekday, #[serde(default)] breaks: Vec<Interval>, #[serde(default)] holiday_rounds: Vec<DateRule>, #[serde(default)] continental_weeks: Vec<Interval>, cup_dates: Vec<DateRule>, supercup: SupercupDates, decider_date: DateRule, playoff_dates: Vec<DateRule> }` (règles résolues avec l'année de début de saison comme base)
  - `Pyramid { top: u32, lower: u32, min: u32 }`
  - `enum Side { Upper, Lower }` ; `Seat { side: Side, rank: i8 }` (`rank > 0` depuis le haut, `< 0` depuis le bas)
  - `PlayoffRound { seats: Vec<Seat>, legs: u8, #[serde(default)] tie: Option<Tie>, #[serde(default)] neutral: bool }`
  - `Boundary { down: u8, up: u8, #[serde(default)] playoff: Vec<PlayoffRound> }`
  - `CupRules { entry_rounds: Vec<u8>, #[serde(default)] lower_tier_home: bool, #[serde(default)] tie: Option<Tie> }`
  - `enum SupercupFormat { Two, Four }` ; `enum SupercupTiming { Opening, Midseason }` ; `SupercupRules { format: SupercupFormat, timing: SupercupTiming, #[serde(default)] tie: Option<Tie> }`
  - `NationProfile { name: String, pyramid: Pyramid, boundaries: Vec<Boundary>, tie_breakers: Vec<Criterion>, last_resort: LastResort, #[serde(default)] points: Option<Points>, #[serde(default)] legs: Option<u8>, #[serde(default)] tie: Option<Tie>, cup: CupRules, supercup: SupercupRules }`
  - `Balance { base_chances: u16, chances_per_level: u16, home_chances: u16, conversion_permille: u16, extra_time_percent: u8, penalty_permille: u16, renewal_years: u8 }`
  - `RuleSet { defaults: Defaults, balance: Balance, calendars: Vec<CalendarModel>, profiles: Vec<NationProfile> }`
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct RulesError { pub file: String, pub key: String, pub problem: String }`, `Display` : `"{file}, clé {key} : {problem}"` (ou `"{file} : {problem}"` si `key` est vide) ; `impl std::error::Error`.
  - `RuleSet::load_dir(dir: &Path) -> Result<RuleSet, RulesError>` : lit `defaults.toml`, `balance.toml`, `calendars/*.toml`, `nations/*.toml` (fichiers triés par nom), résout l'héritage, valide.
  - `pub(crate) fn from_texts(defaults: &str, balance: &str, calendars: &[(&str, &str)], nations: &[(&str, &str)]) -> Result<RuleSet, RulesError>` (`(nom de fichier, contenu)`), utilisé par `load_dir` et les tests.
  - `RuleSet::validate(&self) -> Result<(), RulesError>` (aussi appelée sur une partie chargée).
  - Accesseurs (après résolution) : `NationProfile::points(&self) -> Points`, `legs(&self) -> u8`, `tie(&self) -> Tie` ; `CupRules::tie(&self) -> Tie` ; `SupercupRules::tie(&self) -> Tie` ; `PlayoffRound::tie(&self) -> Tie` (`expect("résolu au chargement")`).
  - `RuleSet::boundary(&self, profile: usize, upper_tier: usize) -> &Boundary` : frontière entre les divisions `upper_tier` et `upper_tier + 1` (0 = élite) ; au-delà de la liste, la dernière se répète.
  - `pub fn playoff_winners(rounds: &[PlayoffRound]) -> Result<(), String>` : forme valide si chaque tour a un nombre pair de participants (`sièges + vainqueurs du tour précédent`), au moins 2 au premier tour, et un seul vainqueur au dernier.
  - Erreurs de lecture : `RulesError { file, key: String::new(), problem: e.to_string() }` (le message de `toml` contient la ligne et le nom de la clé fautive).

**Héritage (résolu dans `from_texts`) :** `profile.points/legs/tie` ← `defaults` ; `cup.tie` ← `profile.tie` ; `playoff_round.tie` ← `profile.tie` ; `supercup.tie` ← `Tie::Penalties` (tirs au but directs, pas hérité).

**Validation** (chaque refus nomme le fichier `calendars/<nom>.toml`, `nations/<nom>.toml`, `defaults.toml` ou `balance.toml`, et une clé comme `boundaries[0].playoff[1]`) :
- `defaults` : `min_rest_days >= 1`, `legs` dans 1..=4, fenêtres valides (`Interval::check`).
- chaque calendrier : nom unique, toutes les règles de date valides, `season_start.year == 0` ; `weekend` de 1 à 4 jours **consécutifs** à partir de `weekend[0]`, poids ≥ 1, `midweek` hors du week-end ; compatibilité avec le repos (`r = min_rest_days`) : `(midweek − dernier jour du week-end) mod 7 >= r`, et au moins un jour `d` du week-end avec `(d − midweek) mod 7 >= r` ; journées de fête sans `weekday`, deux à deux espacées d'au moins `r` jours (écart calculé sur une année non bissextile, 2026 : c'est le pire cas) ; `cup_dates` non vide.
- chaque profil : nom unique ; `pyramid.top`, `lower`, `min` dans 2..=100 ; `boundaries` non vide ; pour chaque frontière : si `playoff` est vide, `down == up`, sinon `playoff_winners(&playoff)` et `down + sièges du côté Upper == up + 1` (les tailles de division se conservent) ; `legs` d'un tour dans 1..=2, `neutral` seulement avec `legs == 1` ; `tie_breakers` sans doublon ; `cup.entry_rounds` ≥ 1 chacun ; `cup.tie != BetterRanked` ; toutes les `Option` résolues.
- `balance` : `conversion_permille <= 1000`, `penalty_permille <= 1000`, `extra_time_percent <= 100`, `renewal_years >= 1`.
- au moins un calendrier et un profil.

- [ ] **Step 1: Écrire les données livrées** (valeurs initiales ; un test de faisabilité de la Task 12 peut obliger à les ajuster).

`data/defaults.toml` :

```toml
# Réglages communs ; une nation, une compétition ou une phase peut les surcharger.
min_rest_days = 3
legs = 2
tie = "extra_time_then_penalties"
points = { win = 3, draw = 1, loss = 0 }
# Sur le modèle du calendrier international 2025-2030 : mars, juin, fin septembre (16 jours), novembre.
international_windows = [
  { start = { month = 3, day = 16, weekday = "mon" }, days = 9 },
  { start = { month = 6, day = 1, weekday = "mon" }, days = 9 },
  { start = { month = 9, day = 15, weekday = "mon" }, days = 16 },
  { start = { month = 11, day = 3, weekday = "mon" }, days = 9 },
]
```

`data/balance.toml` :

```toml
# Valeurs initiales du modèle de score grossier, calibrées par la Task 16.
base_chances = 9
chances_per_level = 1
home_chances = 2
conversion_permille = 130
extra_time_percent = 33
penalty_permille = 750
renewal_years = 2
```

`data/calendars/autumn-spring-break.toml` :

```toml
name = "autumn-spring-break"
season_start = { month = 7, day = 1 }
season_end = { year = 1, month = 6, day = 30 }
league_start = { month = 8, day = 8, weekday = "sat" }
league_end = { year = 1, month = 5, day = 9, weekday = "sat", align = "nearest" }
weekend = [{ day = "fri", weight = 1 }, { day = "sat", weight = 5 }, { day = "sun", weight = 4 }]
midweek = "wed"
breaks = [{ start = { month = 12, day = 22 }, days = 14 }]
continental_weeks = [
  { start = { month = 9, day = 8, weekday = "tue" }, days = 3 },
  { start = { month = 10, day = 20, weekday = "tue" }, days = 3 },
  { start = { month = 11, day = 24, weekday = "tue" }, days = 3 },
  { start = { year = 1, month = 2, day = 16, weekday = "tue" }, days = 3 },
  { start = { year = 1, month = 3, day = 9, weekday = "tue" }, days = 3 },
  { start = { year = 1, month = 4, day = 13, weekday = "tue" }, days = 3 },
]
# Ancres espacées d'au moins 14 jours : deux tours consécutifs restent à 8 jours ou plus chaque année.
# Aucune ancre ne peut tomber dans une fenêtre internationale ni dans une semaine continentale, quelle que soit l'année.
cup_dates = [
  { month = 8, day = 19, weekday = "wed" },
  { month = 9, day = 2, weekday = "wed" },
  { month = 10, day = 7, weekday = "wed" },
  { month = 10, day = 28, weekday = "wed" },
  { month = 11, day = 18, weekday = "wed" },
  { month = 12, day = 12, weekday = "sat" },
  { year = 1, month = 1, day = 16, weekday = "sat" },
  { year = 1, month = 2, day = 3, weekday = "wed" },
  { year = 1, month = 3, day = 3, weekday = "wed" },
  { year = 1, month = 4, day = 7, weekday = "wed" },
  { year = 1, month = 5, day = 1, weekday = "sat", align = "nearest" },
]
supercup = { opening = { month = 8, day = 1, weekday = "sat" }, midseason = { year = 1, month = 1, day = 6, weekday = "wed" } }
decider_date = { year = 1, month = 5, day = 15 }
playoff_dates = [
  { year = 1, month = 5, day = 19 }, { year = 1, month = 5, day = 22 },
  { year = 1, month = 5, day = 25 }, { year = 1, month = 5, day = 28 },
]
```

`data/calendars/autumn-spring-festive.toml` : identique au précédent sauf `name = "autumn-spring-festive"`, pas de `breaks`, `holiday_rounds = [{ month = 12, day = 26 }, { month = 12, day = 29 }, { year = 1, month = 1, day = 1 }]`, `weekend = [{ day = "sat", weight = 7 }, { day = "sun", weight = 3 }]`, `league_end = { year = 1, month = 5, day = 12, weekday = "sat", align = "nearest" }`, dernière date de coupe `{ year = 1, month = 5, day = 5, weekday = "sat", align = "nearest" }`, `decider_date = { year = 1, month = 5, day = 18 }`, `playoff_dates` aux 21, 24, 27 et 30 mai (`year = 1`).

`data/calendars/calendar-year.toml` :

```toml
name = "calendar-year"
season_start = { month = 1, day = 1 }
season_end = { month = 12, day = 31 }
league_start = { month = 4, day = 1, weekday = "sat" }
league_end = { month = 11, day = 21, weekday = "sat", align = "nearest" }
weekend = [{ day = "sat", weight = 4 }, { day = "sun", weight = 5 }, { day = "mon", weight = 1 }]
midweek = "thu"
breaks = [{ start = { month = 6, day = 17 }, days = 10 }]
continental_weeks = [
  { start = { month = 7, day = 6, weekday = "tue" }, days = 3 },
  { start = { month = 7, day = 20, weekday = "tue" }, days = 3 },
  { start = { month = 8, day = 3, weekday = "tue" }, days = 3 },
]
cup_dates = [
  { month = 4, day = 15, weekday = "thu" },
  { month = 5, day = 6, weekday = "thu" },
  { month = 5, day = 20, weekday = "thu" },
  { month = 7, day = 4, weekday = "sat" },
  { month = 7, day = 29, weekday = "thu" },
  { month = 8, day = 19, weekday = "thu" },
  { month = 9, day = 2, weekday = "thu" },
  { month = 10, day = 14, weekday = "thu" },
  { month = 10, day = 31, weekday = "sat", align = "nearest" },
]
supercup = { opening = { month = 3, day = 7, weekday = "sat" }, midseason = { month = 7, day = 14, weekday = "wed" } }
decider_date = { month = 11, day = 28 }
playoff_dates = [{ month = 12, day = 2 }, { month = 12, day = 5 }, { month = 12, day = 8 }, { month = 12, day = 11 }]
```

Profils (`data/nations/`) :

```toml
# compact.toml : confrontations directes d'abord, duel de barrage, tirage au sort en dernier recours
name = "compact"
tie_breakers = ["head_to_head_points", "head_to_head_goal_difference", "goal_difference", "goals_for"]
last_resort = "lots"
pyramid = { top = 18, lower = 16, min = 10 }
cup = { entry_rounds = [3, 2], lower_tier_home = true }
supercup = { format = "two", timing = "opening" }
[[boundaries]]
down = 2
up = 2
playoff = [{ seats = [{ side = "upper", rank = -3 }, { side = "lower", rank = 3 }], legs = 2 }]
[[boundaries]]
down = 3
up = 3
```

```toml
# broad.toml : différence de buts d'abord, barrage de montée 3e-6e puis finale neutre, match d'appui
name = "broad"
tie_breakers = ["goal_difference", "goals_for", "head_to_head_points", "head_to_head_goals_for"]
last_resort = "decider"
pyramid = { top = 20, lower = 16, min = 10 }
cup = { entry_rounds = [3, 3, 2] }
supercup = { format = "two", timing = "opening" }
[[boundaries]]
down = 3
up = 2
playoff = [
  { seats = [{ side = "lower", rank = 3 }, { side = "lower", rank = 4 }, { side = "lower", rank = 5 }, { side = "lower", rank = 6 }], legs = 2 },
  { seats = [], legs = 1, neutral = true },
]
[[boundaries]]
down = 3
up = 3
```

```toml
# ladder.toml : échelle 5e chez le 4e, puis chez le 3e, puis aller-retour contre l'antépénultième de l'élite
name = "ladder"
tie_breakers = ["goal_difference", "head_to_head_points", "head_to_head_goal_difference", "goals_for", "wins", "away_wins"]
last_resort = "lots"
pyramid = { top = 18, lower = 16, min = 10 }
cup = { entry_rounds = [4, 3], lower_tier_home = true, tie = "penalties" }
supercup = { format = "two", timing = "midseason" }
[[boundaries]]
down = 2
up = 2
playoff = [
  { seats = [{ side = "lower", rank = 4 }, { side = "lower", rank = 5 }], legs = 1, tie = "penalties" },
  { seats = [{ side = "lower", rank = 3 }], legs = 1, tie = "penalties" },
  { seats = [{ side = "upper", rank = -3 }], legs = 2 },
]
[[boundaries]]
down = 2
up = 2
```

```toml
# quartet.toml : barrage où le mieux classé passe en cas d'égalité, supercoupe à quatre en cours de saison
name = "quartet"
tie_breakers = ["head_to_head_points", "head_to_head_goal_difference", "goal_difference", "goals_for"]
last_resort = "decider"
pyramid = { top = 20, lower = 14, min = 10 }
cup = { entry_rounds = [3, 2], tie = "penalties" }
supercup = { format = "four", timing = "midseason" }
[[boundaries]]
down = 3
up = 2
playoff = [
  { seats = [{ side = "lower", rank = 3 }, { side = "lower", rank = 4 }, { side = "lower", rank = 5 }, { side = "lower", rank = 6 }], legs = 2, tie = "better_ranked" },
  { seats = [], legs = 2, tie = "better_ranked" },
]
[[boundaries]]
down = 3
up = 3
```

- [ ] **Step 2: Tests** (`rules.rs`) — `#[cfg(test)] pub(crate) fn data_dir() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data") }` (réutilisé par les tests des Tasks 6 et 7) et `fn read(rel: &str) -> String` (fichier de `data_dir()`).

```rust
#[test]
fn shipped_data_loads_and_resolves() {
    let r = RuleSet::load_dir(&data_dir()).unwrap();
    assert_eq!((r.calendars.len(), r.profiles.len()), (3, 4));
    for p in &r.profiles {
        assert_eq!(p.points(), Points { win: 3, draw: 1, loss: 0 });
        assert_eq!(p.supercup.tie(), Tie::Penalties);
        assert!(p.boundaries.iter().flat_map(|b| &b.playoff).all(|round| round.tie.is_some()));
    }
    let ladder = r.profiles.iter().find(|p| p.name == "ladder").unwrap();
    assert_eq!(ladder.cup.tie(), Tie::Penalties);
    assert_eq!(r.boundary(0, 5), r.profiles[0].boundaries.last().unwrap()); // la dernière frontière se répète
}

#[test]
fn inheritance_prefers_the_closest_level() {
    // en tête de fichier : après un [[boundaries]], les clés appartiendraient à la frontière
    let nation = format!("points = {{ win = 2, draw = 1, loss = 0 }}\ntie = \"penalties\"\n{}", read("nations/compact.toml"));
    let r = from_texts(&read("defaults.toml"), &read("balance.toml"),
        &[("calendars/c.toml", &read("calendars/calendar-year.toml"))], &[("nations/x.toml", &nation)]).unwrap();
    assert_eq!(r.profiles[0].points().win, 2);
    assert_eq!(r.profiles[0].cup.tie(), Tie::Penalties);
    assert_eq!(r.profiles[0].legs(), 2);
}

#[test]
fn unknown_key_names_file_and_key() {
    let nation = read("nations/compact.toml").replace("pyramid", "pyramd");
    let e = from_texts(&read("defaults.toml"), &read("balance.toml"),
        &[("calendars/c.toml", &read("calendars/calendar-year.toml"))], &[("nations/x.toml", &nation)]).unwrap_err();
    assert_eq!(e.file, "nations/x.toml");
    assert!(e.to_string().contains("pyramd"), "{e}");
}

#[test]
fn unbalanced_or_malformed_boundaries_are_refused() {
    let cases = [
        ("down = 3\nup = 3\n", "down = 2\nup = 3\n"),            // pas de barrage : down != up
        ("legs = 2 }]", "legs = 3 }]"),                           // manches hors de 1..=2
        ("{ side = \"lower\", rank = 3 }], legs = 2 }]",          // trois sièges au premier tour
         "{ side = \"lower\", rank = 3 }, { side = \"lower\", rank = 4 }], legs = 2 }]"),
    ];
    for (from, to) in cases {
        let nation = read("nations/compact.toml").replacen(from, to, 1);
        let e = from_texts(&read("defaults.toml"), &read("balance.toml"),
            &[("calendars/c.toml", &read("calendars/calendar-year.toml"))], &[("nations/x.toml", &nation)]).unwrap_err();
        assert!(e.key.starts_with("boundaries["), "{from} → {e}");
    }
}

#[test]
fn calendar_incompatible_with_rest_is_refused() {
    let cal = read("calendars/calendar-year.toml").replace("midweek = \"thu\"", "midweek = \"tue\"");
    let e = from_texts(&read("defaults.toml"), &read("balance.toml"),
        &[("calendars/c.toml", &cal)], &[("nations/x.toml", &read("nations/compact.toml"))]).unwrap_err();
    assert_eq!((e.file.as_str(), e.key.as_str()), ("calendars/c.toml", "midweek"));
}

#[test]
fn rules_roundtrip_through_postcard() {
    let r = RuleSet::load_dir(&data_dir()).unwrap();
    let bytes = postcard::to_allocvec(&r).unwrap();
    assert_eq!(postcard::from_bytes::<RuleSet>(&bytes).unwrap(), r);
}

#[test]
fn playoff_shapes() {
    let seat = |rank| Seat { side: Side::Lower, rank };
    let round = |seats: Vec<Seat>| PlayoffRound { seats, legs: 1, tie: None, neutral: false };
    assert!(playoff_winners(&[round(vec![seat(4), seat(5)]), round(vec![seat(3)])]).is_ok());
    assert!(playoff_winners(&[round(vec![seat(3), seat(4), seat(5)])]).is_err());
    assert!(playoff_winners(&[round(vec![seat(3), seat(6)]), round(vec![])]).is_err()); // un seul participant au tour 2
}
```

- [ ] **Step 3: Lancer** `cargo test -p ofm-rules` → échec.
- [ ] **Step 4: Implémenter** `rules.rs` ; `lib.rs` réexporte tous les types de règles, `RuleSet`, `RulesError`, `playoff_winners`.
- [ ] **Step 5: Lancer** `cargo test -p ofm-rules` → PASS.
- [ ] **Step 6: Commit** `feat(rules): jeu de règles en TOML, héritage, validation et données livrées`

---

### Task 4: `ofm-rules` — round-robin

**Files:**
- Create: `crates/ofm-rules/src/schedule.rs` ; Modify: `lib.rs`

**Interfaces:**
- Produces : `pub fn round_robin(teams: usize, legs: u8, rng: &mut Rng) -> Vec<Vec<(u16, u16)>>` : journées de `(domicile, extérieur)`, indices dans la liste d'équipes de l'appelant. Méthode du cercle (tables de Berger) sur un ordre mélangé par `rng` ; nombre impair : une équipe fictive, l'adversaire de l'équipe fictive est exempt. Manche paire (2e, 4e) = la manche 1 avec domicile et extérieur inversés, mêmes journées dans le même ordre ; manche impaire (3e) = la manche 1 telle quelle. Journées par manche : `n − 1` (pair) ou `n` (impair). `teams < 2` → aucune journée.

- [ ] **Step 1: Tests**

```rust
fn check(n: usize, legs: u8) {
    let rounds = round_robin(n, legs, &mut Rng::from_seed(9));
    let per_leg = if n % 2 == 0 { n - 1 } else { n };
    assert_eq!(rounds.len(), per_leg * legs as usize, "n={n}");
    let mut meetings = std::collections::BTreeMap::new();
    for round in &rounds {
        let mut seen = vec![false; n];
        for &(h, a) in round {
            assert!(h != a && !seen[h as usize] && !seen[a as usize], "deux matchs dans une journée");
            seen[h as usize] = true; seen[a as usize] = true;
            *meetings.entry((h, a)).or_insert(0) += 1;
        }
    }
    for i in 0..n as u16 { for j in 0..n as u16 { if i != j {
        let (ij, ji) = (meetings.get(&(i, j)).copied().unwrap_or(0), meetings.get(&(j, i)).copied().unwrap_or(0));
        assert_eq!(ij + ji, legs as u32, "paire {i}-{j}");
        if legs == 2 { assert_eq!((ij, ji), (1, 1)); }
    }}}
    for t in 0..n as u16 {
        let home = rounds[..per_leg].iter().flatten().filter(|m| m.0 == t).count() as i64;
        let away = rounds[..per_leg].iter().flatten().filter(|m| m.1 == t).count() as i64;
        assert!((home - away).abs() <= 1, "n={n} équipe {t} : {home} / {away}");
    }
}

#[test]
fn every_pair_meets_once_per_leg() { for n in 2..=24 { check(n, 2); } check(6, 3); check(7, 1); }

#[test]
fn odd_team_count_gets_one_bye_per_round() {
    for round in round_robin(7, 2, &mut Rng::from_seed(1)) { assert_eq!(round.len(), 3); }
}

#[test]
fn deterministic_and_degenerate_cases() {
    assert_eq!(round_robin(10, 2, &mut Rng::from_seed(4)), round_robin(10, 2, &mut Rng::from_seed(4)));
    assert!(round_robin(1, 2, &mut Rng::from_seed(0)).is_empty());
    assert!(round_robin(0, 2, &mut Rng::from_seed(0)).is_empty());
}
```

- [ ] **Step 2: Lancer** `cargo test -p ofm-rules schedule` → échec.
- [ ] **Step 3: Implémenter.** Mélange de Fisher-Yates avec `rng.below`. Dans le cercle, l'équipe fixe alterne domicile/extérieur d'une journée à l'autre, les autres paires `(i, n−1−i)` alternent selon la parité de la journée : c'est ce qui borne `|domicile − extérieur| <= 1`.
- [ ] **Step 4: Lancer** → PASS.
- [ ] **Step 5: Commit** `feat(rules): calendrier round-robin à manches multiples`

---

### Task 5: `ofm-rules` — classement, départages, explication

**Files:**
- Create: `crates/ofm-rules/src/ranking.rs` ; Modify: `lib.rs`

**Interfaces:**
- Produces :
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Played { pub home: u32, pub away: u32, pub home_goals: u8, pub away_goals: u8 }`
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub struct Row { pub team: u32, pub played: u16, pub won: u16, pub drawn: u16, pub lost: u16, pub goals_for: u16, pub goals_against: u16, pub points: u16 }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Separator { Criterion(Criterion), Decider, Lots }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Split { pub upper: usize, pub by: Separator, pub values: (i32, i32) }` : pourquoi `rows[upper]` passe devant `rows[upper + 1]` alors qu'ils ont les mêmes points ; `values` = valeurs comparées (`(1, 0)` pour un match d'appui, `(0, 0)` pour le tirage au sort).
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct Ranking { pub rows: Vec<Row>, pub splits: Vec<Split> }`
  - `pub fn rank(teams: &[u32], played: &[Played], points: Points, criteria: &[Criterion], decided: &[(u32, u32)], rng: &mut Rng) -> Ranking` : `decided` = résultats de matchs d'appui `(vainqueur, perdant)`.

**Algorithme :** trier par points ; dans chaque groupe à égalité de points, appliquer les critères dans l'ordre : chaque critère partage le groupe courant en sous-groupes de valeur égale (ordre décroissant ; les critères de confrontation directe se calculent sur les seuls matchs **entre les équipes du sous-groupe courant**), puis le critère suivant s'applique à chaque sous-groupe restant. Deux équipes séparées par un critère reçoivent ce critère comme `Split`. Une égalité qui survit à tous les critères : d'abord `decided` (si les deux équipes y figurent), puis tirage au sort (mélange de Fisher-Yates par `rng`, sur le sous-groupe trié par id). Une équipe sans match apparaît avec des zéros. Ordre d'entrée sans effet sur le résultat (trier `teams` d'abord).

- [ ] **Step 1: Tests**

```rust
fn p(home: u32, away: u32, hg: u8, ag: u8) -> Played { Played { home, away, home_goals: hg, away_goals: ag } }
const PTS: Points = Points { win: 3, draw: 1, loss: 0 };
fn order(r: &Ranking) -> Vec<u32> { r.rows.iter().map(|row| row.team).collect() }

#[test]
fn points_then_goal_difference() {
    let games = [p(1, 2, 3, 0), p(2, 3, 1, 0), p(3, 1, 1, 0)];
    let r = rank(&[1, 2, 3], &games, PTS, &[Criterion::GoalDifference], &[], &mut Rng::from_seed(0));
    assert_eq!(order(&r), [1, 3, 2]);
    assert_eq!(r.splits[0], Split { upper: 0, by: Separator::Criterion(Criterion::GoalDifference), values: (2, 0) });
    assert_eq!(r.rows[0], Row { team: 1, played: 2, won: 1, drawn: 0, lost: 1, goals_for: 3, goals_against: 1, points: 3 });
}

#[test]
fn head_to_head_first_when_listed_first() {
    // 1 et 2 à 6 points ; 1 a la meilleure différence générale, 2 a gagné la confrontation directe.
    let games = [p(2, 1, 1, 0), p(1, 3, 5, 0), p(1, 4, 5, 0), p(2, 3, 1, 0), p(4, 2, 2, 0), p(3, 4, 0, 0)];
    let h2h = [Criterion::HeadToHeadPoints, Criterion::GoalDifference];
    let r = rank(&[1, 2, 3, 4], &games, PTS, &h2h, &[], &mut Rng::from_seed(0));
    assert_eq!(&order(&r)[..2], [2, 1]);
    assert_eq!(r.splits[0].by, Separator::Criterion(Criterion::HeadToHeadPoints));
    let gd_first = rank(&[1, 2, 3, 4], &games, PTS, &[Criterion::GoalDifference], &[], &mut Rng::from_seed(0));
    assert_eq!(&order(&gd_first)[..2], [1, 2]);
}

#[test]
fn lots_break_complete_ties_deterministically() {
    let games = [p(1, 2, 1, 1), p(2, 1, 1, 1)];
    let crit = [Criterion::GoalDifference, Criterion::HeadToHeadPoints];
    let a = rank(&[1, 2], &games, PTS, &crit, &[], &mut Rng::from_seed(5));
    assert_eq!(a, rank(&[2, 1], &games, PTS, &crit, &[], &mut Rng::from_seed(5)));
    assert_eq!(a.splits[0].by, Separator::Lots);
    let d = rank(&[1, 2], &games, PTS, &crit, &[(2, 1)], &mut Rng::from_seed(5));
    assert_eq!((order(&d), d.splits[0].by), (vec![2, 1], Separator::Decider));
}

#[test]
fn teams_without_games_and_custom_points() {
    let r = rank(&[1, 2, 3], &[p(1, 2, 1, 0)], Points { win: 2, draw: 1, loss: 0 }, &[], &[], &mut Rng::from_seed(0));
    assert_eq!(r.rows[0].points, 2);
    assert_eq!(r.rows.len(), 3);
    assert!(r.rows.iter().any(|row| row.team == 3 && row.played == 0));
}
```

- [ ] **Step 2: Lancer** → échec. **Step 3: Implémenter.** **Step 4: Lancer** `cargo test -p ofm-rules ranking` → PASS.
- [ ] **Step 5: Commit** `feat(rules): classement avec départages expliqués`

---

### Task 6: `ofm-rules` — pyramide, forme de coupe, appariements, vérification d'une nation

**Files:**
- Create: `crates/ofm-rules/src/format.rs` ; Modify: `lib.rs`

**Interfaces:**
- Produces :
  - `pub fn pyramid_sizes(clubs: u32, p: &Pyramid) -> Vec<u32>` (élite en premier).
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct CupShape { pub rounds: u8, pub entry_round: Vec<u8> }` (tour d'entrée de chaque division, 1 = premier tour joué).
  - `pub fn cup_shape(tier_sizes: &[u32], entry_rounds: &[u8]) -> CupShape`.
  - `pub fn draw_pairs(teams: &[u32], rng: &mut Rng) -> (Vec<(u32, u32)>, Option<u32>)` : mélange, paires dans l'ordre du tirage (le premier tiré reçoit), dernier tiré exempt si nombre impair.
  - `pub fn seeded_pairs(by_seed: &[u32]) -> Vec<(u32, u32)>` : entrée triée du meilleur au moins bon ; `(meilleur, moins bon)` : 1er contre dernier, 2e contre avant-dernier…
  - `pub fn seat_position(rank: i8, size: u32) -> u32` : position 1-based (`rank < 0` : depuis le bas, −1 = dernier).
  - `pub fn check_nation(sizes: &[u32], rules: &RuleSet, profile: usize) -> Result<(), String>`.

**`pyramid_sizes` :**
1. `clubs < 2 * min` → `[clubs]`.
2. `clubs < top + min` → deux divisions : `first = ((clubs + 1) / 2 + 1) & !1`, `[first, clubs − first]`.
3. Sinon `rest = clubs − top` ; `k = max(1, (rest + lower / 2) / lower)` ; tant que `k > 1 && rest / k < min`, `k −= 1` ; `base = (rest / k) & !1` ; `k` divisions de `base` ; `reste = rest − base × k` : ajouter 2 aux divisions en partant du bas (en boucle) tant que `reste >= 2`, puis 1 à la dernière si `reste == 1`. Résultat `[top, ...]`.

**`cup_shape` :** division `i` (0 = élite) entre au tour nominal `entry_rounds.get(i)` sinon 1. `alive = 0` ; pour `r = 1, 2, …` : `alive += entrants(r)` ; si `alive >= 2` : tour joué, `alive = alive / 2 + alive % 2` ; arrêt quand plus personne n'entre et `alive <= 1`. Un tour nominal avec moins de deux équipes en lice n'est pas joué : il sort de la numérotation, et une division qui y entrait entre au tour joué suivant. Les tours joués sont renumérotés à partir de 1. Un seul club en tout → `rounds = 0`, `entry_round = [1]`.

**`check_nation` :** pour chaque frontière `b` entre les divisions `b` et `b + 1` (`rules.boundary(profile, b)`) : chaque siège existe dans sa division ; un siège Upper `−r` exige `r > down`, un siège Lower `r` exige `r > up` ; pour chaque division, zone haute (`max(up, plus grand siège Lower)` de la frontière au-dessus) + zone basse (`max(down, plus grand |rang| de siège Upper)` de la frontière en dessous) ≤ taille. Message en français nommant la division et la frontière.

- [ ] **Step 1: Tests**

```rust
const COMPACT: Pyramid = Pyramid { top: 18, lower: 16, min: 10 };

#[test]
fn pyramid_examples() {
    assert_eq!(pyramid_sizes(63, &COMPACT), [18, 14, 14, 17]);
    assert_eq!(pyramid_sizes(62, &Pyramid { top: 20, lower: 16, min: 10 }), [20, 14, 14, 14]);
    assert_eq!(pyramid_sizes(150, &COMPACT), [18, 16, 16, 16, 16, 16, 16, 18, 18]);
    assert_eq!(pyramid_sizes(24, &COMPACT), [12, 12]);
    assert_eq!(pyramid_sizes(25, &COMPACT), [14, 11]);
    assert_eq!(pyramid_sizes(15, &COMPACT), [15]);
    assert_eq!(pyramid_sizes(1, &COMPACT), [1]);
}

#[test]
fn pyramid_properties() {
    let shipped = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
    for p in shipped.profiles.iter().map(|p| &p.pyramid) {
        for clubs in 1..=400 {
            let s = pyramid_sizes(clubs, p);
            assert_eq!(s.iter().sum::<u32>(), clubs);
            if s.len() > 2 {
                assert!(s[1..].iter().all(|&n| n >= p.min), "{clubs} : {s:?}");
                assert!(s[..s.len() - 1].iter().all(|n| n % 2 == 0), "{clubs} : {s:?}");
            }
        }
    }
}

#[test]
fn cup_shape_examples() {
    assert_eq!(cup_shape(&[18, 14, 14, 17], &[3, 2]), CupShape { rounds: 8, entry_round: vec![3, 2, 1, 1] });
    assert_eq!(cup_shape(&[12, 12], &[3, 2]), CupShape { rounds: 6, entry_round: vec![2, 1] });
    assert_eq!(cup_shape(&[15], &[3, 2]), CupShape { rounds: 4, entry_round: vec![1] });
    assert_eq!(cup_shape(&[1], &[3]).rounds, 0);
}

#[test]
fn pairings() {
    let (pairs, bye) = draw_pairs(&[1, 2, 3, 4, 5], &mut Rng::from_seed(3));
    let mut seen: Vec<u32> = pairs.iter().flat_map(|&(a, b)| [a, b]).chain(bye).collect();
    seen.sort_unstable();
    assert_eq!((seen, pairs.len()), (vec![1, 2, 3, 4, 5], 2));
    assert_eq!(seeded_pairs(&[7, 8, 9, 10]), [(7, 10), (8, 9)]);
    assert_eq!((seat_position(-3, 18), seat_position(3, 14)), (16, 3));
}

#[test]
fn shipped_profiles_fit_test_world_sizes() {
    let r = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
    for (i, p) in r.profiles.iter().enumerate() {
        for clubs in [24, 62, 63, 150] {
            assert_eq!(check_nation(&pyramid_sizes(clubs, &p.pyramid), &r, i), Ok(()), "{} / {clubs}", p.name);
        }
    }
}

#[test]
fn overlapping_zones_are_refused() {
    let r = RuleSet::load_dir(&crate::rules::data_dir()).unwrap();
    let compact = r.profiles.iter().position(|p| p.name == "compact").unwrap();
    // division 2 de 4 clubs : 3 places en haut (montées + barrage) et 3 en bas (descentes) se chevauchent
    assert!(check_nation(&[18, 4, 14], &r, compact).is_err());
    // siège de barrage « 3e » absent d'une division de 2 clubs
    assert!(check_nation(&[18, 2], &r, compact).is_err());
}
```

- [ ] **Step 2: Lancer** → échec. **Step 3: Implémenter.** **Step 4: Lancer** `cargo test -p ofm-rules format` → PASS.
- [ ] **Step 5: Commit** `feat(rules): pyramides, forme de coupe, appariements et vérification d'une nation`

---

### Task 7: `ofm-rules` — dates d'une saison et plan des journées

**Files:**
- Create: `crates/ofm-rules/src/calendar.rs` ; Modify: `lib.rs`

**Interfaces:**
- Produces :
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct SeasonDates { pub start: Date, pub end: Date, pub league_start: Date, pub league_end: Date, pub cup: Vec<Date>, pub supercup_opening: Date, pub supercup_midseason: Date, pub decider: Date, pub playoffs: Vec<Date> }`
  - `pub fn season_dates(model: &CalendarModel, year: i32) -> SeasonDates` (`year` = année de début de saison).
  - `pub fn blocked_ranges(model: &CalendarModel, defaults: &Defaults, year: i32) -> Vec<(Date, Date)>` : trêves (base `year`) et fenêtres internationales de chaque année civile touchée par la saison (base = cette année civile), bornes incluses, triées.
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct RoundSlot { pub days: Vec<(Date, u8)> }` : jours d'une journée et leur poids (un seul jour, poids 1, pour une journée en semaine ou de fête).
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub enum PlanError { Specials(String), NotEnoughDates { needed: usize, available: usize } }` ; `Display` en français ; `impl std::error::Error`.
  - `pub fn plan_league(model: &CalendarModel, defaults: &Defaults, year: i32, rounds: usize, specials: &[Date]) -> Result<Vec<RoundSlot>, PlanError>` : `specials` = dates déjà prises par la coupe, la supercoupe, le match d'appui et les barrages.
  - `pub fn assign_days(slot: &RoundSlot, matches: usize, rotation: usize) -> Vec<Date>` : date de chaque match de la journée.

**Algorithme de `plan_league`** (`r = defaults.min_rest_days`, `near(d, s) = |d − s| < r`) :
1. `specials` : chacune dans `[start, end]`, hors jours bloqués et hors `continental_weeks` (réservées dès le jalon 1a), triées, écarts ≥ `r` ; sinon `PlanError::Specials`.
2. Journées de fête : chaque `holiday_rounds` résolue, dans `[league_start, league_end]`, non bloquée, non `near` d'une spéciale → journée d'un jour, toujours utilisée.
3. Blocs de week-end : pour chaque date `a` de jour `weekend[0]` dans `[league_start, league_end]`, jours `a + (w − weekend[0]) mod 7` pour chaque jour du modèle ; retirer les jours bloqués, hors période, `near` d'une spéciale ou d'une journée de fête ; garder le bloc s'il reste un jour.
4. Besoin `n = rounds − fêtes`. Si `blocs >= n` : garder `n` blocs répartis, indices `i × (B − 1) / (n − 1)` pour `i` dans `0..n` (`n == 1` → indice 0 ; `n == 0` → aucun).
5. Sinon garder tous les blocs et prendre `m = n − B` soirs de semaine : chaque date de jour `midweek` dans la période, non bloquée, hors `continental_weeks` (base `year`), non `near` d'une spéciale ou d'une fête ; en prendre `m` répartis de la même façon ; s'il en manque, `NotEnoughDates { needed: rounds, available }`. Puis retirer de chaque bloc les jours `near` d'un soir retenu (le vendredi qui suit un mercredi).
6. Renvoyer les journées triées par premier jour.

La validation de la Task 3 garantit qu'un bloc garde au moins un jour à l'étape 5 et qu'un dimanche est toujours à `r` jours du mercredi suivant : le repos est tenu par construction.

**`assign_days` :** répartition par plus forts restes de `matches × poids / Σ poids` (égalité de reste → jour le plus tôt), puis les matchs pris dans l'ordre, la liste décalée de `rotation % matches` (le match `(i + rotation) % matches` reçoit le i-ème créneau).

- [ ] **Step 1: Tests** — helpers `fn shipped() -> RuleSet` (`load_dir(&crate::rules::data_dir())`), `fn model(name: &str) -> CalendarModel` (copie du modèle livré de ce nom), `d(y, m, day)`.

```rust
#[test]
fn season_dates_resolve_specials() {
    let s = season_dates(&model("autumn-spring-break"), 2026);
    assert_eq!((s.start, s.end), (d(2026, 7, 1), d(2027, 6, 30)));
    assert_eq!((s.league_start, s.league_end), (d(2026, 8, 8), d(2027, 5, 8)));
    assert_eq!(*s.cup.last().unwrap(), d(2027, 5, 1));
    assert_eq!((s.supercup_opening, s.decider), (d(2026, 8, 1), d(2027, 5, 15)));
    assert_eq!(s.playoffs, [d(2027, 5, 19), d(2027, 5, 22), d(2027, 5, 25), d(2027, 5, 28)]);
}

#[test]
fn blocked_covers_breaks_and_windows() {
    let b = blocked_ranges(&model("autumn-spring-break"), &shipped().defaults, 2026);
    for range in [(d(2026, 12, 22), d(2027, 1, 4)), (d(2026, 9, 21), d(2026, 10, 6)),
                  (d(2026, 11, 9), d(2026, 11, 17)), (d(2027, 3, 22), d(2027, 3, 30)),
                  (d(2027, 6, 7), d(2027, 6, 15))] {
        assert!(b.contains(&range), "{range:?}");
    }
}

#[test]
fn plans_rounds_respecting_rest_and_blocks() {
    let rules = shipped();
    for m in &rules.calendars {
        let dates = season_dates(m, 2026);
        let specials: Vec<Date> = dates.cup[dates.cup.len() - 8..].iter().copied()
            .chain([dates.supercup_opening, dates.decider]).chain(dates.playoffs.iter().copied()).collect();
        let blocked = blocked_ranges(m, &rules.defaults, 2026);
        for rounds in [22, 30, 34, 38] {
            let slots = plan_league(m, &rules.defaults, 2026, rounds, &specials).unwrap();
            assert_eq!(slots.len(), rounds, "{} {rounds}", m.name);
            for w in slots.windows(2) {
                let gap = w[1].days[0].0.days() - w[0].days.last().unwrap().0.days();
                assert!(gap >= 3, "{} : {:?}", m.name, w);
            }
            for (day, _) in slots.iter().flat_map(|s| &s.days) {
                assert!(*day >= dates.league_start && *day <= dates.league_end);
                assert!(!blocked.iter().any(|&(a, b)| a <= *day && *day <= b), "{day:?} bloqué");
                assert!(specials.iter().all(|s| (s.days() - day.days()).abs() >= 3));
            }
        }
    }
}

#[test]
fn few_rounds_use_weekends_only() {
    let slots = plan_league(&model("autumn-spring-break"), &shipped().defaults, 2026, 22, &[]).unwrap();
    let weekend = [Weekday::Fri, Weekday::Sat, Weekday::Sun];
    assert!(slots.iter().flat_map(|s| &s.days).all(|(day, _)| weekend.contains(&day.weekday())));
}

#[test]
fn holiday_rounds_are_used() {
    let slots = plan_league(&model("autumn-spring-festive"), &shipped().defaults, 2026, 38, &[]).unwrap();
    let days: Vec<Date> = slots.iter().filter(|s| s.days.len() == 1).map(|s| s.days[0].0).collect();
    for h in [d(2026, 12, 26), d(2026, 12, 29), d(2027, 1, 1)] { assert!(days.contains(&h), "{h:?}"); }
}

#[test]
fn impossible_requests_are_errors() {
    let m = model("calendar-year");
    assert!(matches!(plan_league(&m, &shipped().defaults, 2026, 120, &[]),
        Err(PlanError::NotEnoughDates { needed: 120, .. })));
    let too_close = [d(2026, 5, 6), d(2026, 5, 7)];
    assert!(matches!(plan_league(&m, &shipped().defaults, 2026, 10, &too_close), Err(PlanError::Specials(_))));
    let continental = [d(2026, 7, 8)]; // mercredi d'une semaine continentale
    assert!(matches!(plan_league(&m, &shipped().defaults, 2026, 10, &continental), Err(PlanError::Specials(_))));
}

#[test]
fn assign_days_follows_weights() {
    let slot = RoundSlot { days: vec![(d(2026, 8, 7), 1), (d(2026, 8, 8), 5), (d(2026, 8, 9), 4)] };
    let days = assign_days(&slot, 9, 0);
    let count = |x| days.iter().filter(|&&day| day == x).count();
    assert_eq!((count(d(2026, 8, 7)), count(d(2026, 8, 8)), count(d(2026, 8, 9))), (1, 4, 4));
    assert_ne!(assign_days(&slot, 9, 1), days);
}
```

- [ ] **Step 2: Lancer** → échec. **Step 3: Implémenter.** **Step 4: Lancer** `cargo test -p ofm-rules calendar` → PASS. Si un calendrier livré échoue, ajuster ses dates dans `data/` (Global Constraints).
- [ ] **Step 5: Commit** `feat(rules): dates de saison et plan des journées de championnat`

---

### Task 8: `ofm-world` — tables de compétition, index, validation, sauvegarde v2

**Files:**
- Modify: `crates/ofm-world/Cargo.toml` (dep `ofm-rules.workspace = true`), `src/ids.rs`, `src/model.rs`, `src/world.rs`, `src/save.rs`, `src/lib.rs`, `src/generate/mod.rs` (initialise les nouveaux champs), `docs/SAVE-FORMAT.md`
- Create: `crates/ofm-world/src/competition.rs`

**Interfaces:**
- Consumes : `ofm_rules::RuleSet` (Task 3).
- Produces :
  - Ids : `SeasonId, EditionId, EntryId, FixtureId, OutcomeId` (macro existante).
  - `Nation` gagne `pub profile: u16, pub calendar: u16` (indices dans `World::rules`).
  - `CompetitionKind { League, Cup, Supercup, Playoff, Decider }` ; `Competition.tier` : division (1 = élite) pour `League`, division du haut pour `Playoff`, 0 sinon.
  - Structures (`#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]`) :
    - `Season { nation: NationId, start: Date, end: Date, closed: bool, synthetic: bool }`
    - `Edition { competition: CompetitionId, season: SeasonId }`
    - `Entry { team: TeamId, edition: EditionId, round: u8, seed: u16 }` (`round` : tour d'entrée, 1 en championnat ; `seed` : plus petit = mieux placé ; division 1-based en coupe)
    - `#[derive(Copy)] Score { home: u8, away: u8, extra: Option<(u8, u8)>, penalties: Option<(u8, u8)> }` (`extra` = buts marqués pendant la prolongation seulement) ; `Score::total(&self) -> (u8, u8)` = temps réglementaire + prolongation.
    - `Fixture { edition: EditionId, round: u8, leg: u8, date: Date, home: TeamId, away: TeamId, venue: StadiumId, score: Option<Score> }`
    - `#[derive(Copy)] enum Reason { Stay, Promoted { places: u8 }, Relegated { places: u8 }, PlayoffSpot, Won { fixture: Option<FixtureId> }, Eliminated { round: u8, fixture: Option<FixtureId> } }`
    - `Outcome { team: TeamId, edition: EditionId, position: u16, reason: Reason }` (championnat : rang ; élimination directe : 1 vainqueur, 2 finaliste, 0 sinon)
  - `World` gagne `pub rules: RuleSet, pub seasons: Vec<Season>, pub editions: Vec<Edition>, pub entries: Vec<Entry>, pub fixtures: Vec<Fixture>, pub outcomes: Vec<Outcome>`.
  - Index (dans `Indexes`, reconstruits par `rebuild_indexes`, tenus à jour par `add_*`) : `competitions_by_nation: GroupIndex<CompetitionId>`, et en `Vec<Vec<_>>` : `seasons_by_nation`, `editions_by_season`, `editions_by_competition`, `entries_by_edition`, `entries_by_team`, `fixtures_by_edition`, `outcomes_by_edition`.
  - Dans `competition.rs`, `impl World` :
    - `add_season(&mut self, s: Season) -> SeasonId`, `add_edition(Edition) -> EditionId`, `add_entry(Entry) -> EntryId`, `add_fixture(Fixture) -> FixtureId`, `add_outcome(Outcome) -> OutcomeId`.
    - `competitions_of(nation) -> &[CompetitionId]`, `seasons_of(nation) -> &[SeasonId]`, `editions_of_season(season) -> &[EditionId]`, `editions_of_competition(c) -> &[EditionId]`, `entries_of(edition) -> &[EntryId]`, `entries_of_team(team) -> &[EntryId]`, `fixtures_of(edition) -> &[FixtureId]`, `outcomes_of(edition) -> &[OutcomeId]`.
    - `teams_in_edition(edition) -> impl Iterator<Item = TeamId> + '_` (ordre des participations).
    - `edition_of(competition, season) -> Option<EditionId>`.
    - `season_at(nation, on: Date) -> Option<SeasonId>` : la saison de la nation qui couvre `on`.
    - `league_at(team, on: Date) -> Option<EditionId>` : l'édition de championnat de l'équipe dont la saison couvre `on` (appartenance datée).
    - `nation_of_team(team) -> NationId`, `home_stadium(team) -> StadiumId`, `national_stadium(nation) -> StadiumId` (plus grande capacité parmi les stades des clubs de la nation, à égalité le plus petit id).
  - `validate` (ajouts, messages en français) : saisons (`nation inconnue`, `fin avant le début`), éditions (`compétition inconnue`, `saison inconnue`, `nation différente` entre compétition et saison), participations (`équipe inconnue`, `édition inconnue`), rencontres (`édition inconnue`, `équipe inconnue`, `équipe hors de l'édition` (sans participation à l'édition de la rencontre), `équipe contre elle-même`, `stade inconnu`, `date hors saison`, `score incohérent avec la date` : `score.is_some() != (date < meta.today)`), bilans (`équipe inconnue`, `édition inconnue`). Les contrôles `profile`/`calendar` d'une nation et `rules.validate()` arrivent à la Task 9.
  - Sauvegarde : `FORMAT_VERSION = 2` ; `TAGS` + `RULE` (`decode`), `SEAS`, `EDIT`, `ENTR`, `FIXT`, `OUTC` (`decode_table`, budget mémoire compris), écrites dans cet ordre après `CONT`.
  - Générateur (provisoire jusqu'à la Task 9) : `profile: 0, calendar: 0`, tables vides, `rules: RuleSet::default()`.

- [ ] **Step 1: Tests** (`competition.rs` et `world.rs`, en partant de `tiny_world()`)

```rust
fn season(w: &mut World, start: Date, end: Date) -> SeasonId {
    w.add_season(Season { nation: NationId(0), start, end, closed: false, synthetic: false })
}

#[test]
fn competition_rows_feed_their_indexes() {
    let mut w = tiny_world();
    let s = season(&mut w, d(2026, 7, 1), d(2027, 6, 30));
    let e = w.add_edition(Edition { competition: CompetitionId(0), season: s });
    let entry = w.add_entry(Entry { team: TeamId(0), edition: e, round: 1, seed: 1 });
    let o = w.add_outcome(Outcome { team: TeamId(0), edition: e, position: 1, reason: Reason::Stay });
    assert_eq!((w.seasons_of(NationId(0)), w.editions_of_season(s)), (&[s][..], &[e][..]));
    assert_eq!((w.entries_of(e), w.entries_of_team(TeamId(0)), w.outcomes_of(e)), (&[entry][..], &[entry][..], &[o][..]));
    assert_eq!(w.edition_of(CompetitionId(0), s), Some(e));
    let before = w.clone();
    w.rebuild_indexes();
    assert_eq!(w, before);
    assert_eq!(w.validate(), Ok(()));
}

#[test]
fn league_at_answers_dated_membership() {
    let mut w = tiny_world();
    let s1 = season(&mut w, d(2026, 7, 1), d(2027, 6, 30));
    let s2 = season(&mut w, d(2027, 7, 1), d(2028, 6, 30));
    let e1 = w.add_edition(Edition { competition: CompetitionId(0), season: s1 });
    let e2 = w.add_edition(Edition { competition: CompetitionId(0), season: s2 });
    for e in [e1, e2] { w.add_entry(Entry { team: TeamId(0), edition: e, round: 1, seed: 1 }); }
    assert_eq!(w.league_at(TeamId(0), d(2027, 3, 12)), Some(e1));
    assert_eq!(w.league_at(TeamId(0), d(2027, 7, 1)), Some(e2));
    assert_eq!(w.league_at(TeamId(0), d(2026, 6, 30)), None);
}

#[test]
fn detects_inconsistent_fixtures() {
    let fixture = |w: &mut World, date, home, score| {
        let s = season(w, d(2026, 7, 1), d(2027, 6, 30));
        let e = w.add_edition(Edition { competition: CompetitionId(0), season: s });
        for team in [TeamId(0), TeamId(1)] { w.add_entry(Entry { team, edition: e, round: 1, seed: 1 }); }
        w.add_fixture(Fixture { edition: e, round: 1, leg: 1, date, home, away: TeamId(0), venue: StadiumId(0), score });
    };
    let played = Some(Score { home: 1, away: 0, extra: None, penalties: None });
    // tiny_world : today = 2026-07-01 ; une deuxième équipe est ajoutée pour les cas valides
    for (date, home, score, problem) in [
        (d(2026, 8, 1), TeamId(1), played, "score incohérent avec la date"),
        (d(2027, 8, 1), TeamId(1), None, "date hors saison"),
        (d(2026, 8, 1), TeamId(0), None, "équipe contre elle-même"),
    ] {
        let mut w = tiny_world();
        w.teams.push(Team { club: ClubId(0), kind: TeamKind::Under19, league: None });
        w.rebuild_indexes();
        fixture(&mut w, date, home, score);
        assert_eq!(w.validate().unwrap_err().problem, problem);
    }
}
```

Dans `save.rs` : `roundtrip_preserves_world` reste vrai ; ajouter `roundtrip_preserves_competition_tables` (tiny world + saison, édition, participation, rencontre jouée datée avant `today`, bilan → `from_bytes(to_bytes(w)) == w`) ; `rejects_newer_version` passe à `3u32` / `supported: 2` ; `missing_section_is_reported` reste sur `CLUB` ; ajouter `missing_rules_section_is_reported` (filtrer `RULE`).

- [ ] **Step 2: Lancer** `cargo test -p ofm-world` → échec.
- [ ] **Step 3: Implémenter** ; mettre à jour `docs/SAVE-FORMAT.md` (version 2, six sections, invariant score/date, l'agenda n'est pas sauvegardé).
- [ ] **Step 4: Lancer** `cargo test --workspace` → PASS (la CLI et les tests du jalon 0 compilent toujours).
- [ ] **Step 5: Commit** `feat(world): tables de saisons, éditions, rencontres et bilans, sauvegarde v2`

---

### Task 9: `ofm-world` — générateur à profils, saisons, palmarès inventé

**Files:**
- Modify: `crates/ofm-world/src/generate/mod.rs`, `generate/people.rs`, `src/model.rs` (retire `Team::league`), `src/world.rs` (retire `teams_by_league`/`teams_in_league`, ajoute les contrôles de nation et `rules.validate()` ; `tiny_world()` prend `rules: test_rules()` et perd `league` ; tous les littéraux `Team { .. }` des tests, Task 8 comprise), `src/competition.rs` (`open_season`), `crates/ofm-world/tests/milestone0.rs`, `crates/ofm-cli/src/main.rs` (appel de `generate`), `docs/superpowers/specs/2026-12-10-jalon-1a-saison-nationale-design.md` (écart sur la coupe unique)
- Create: `crates/ofm-world/src/generate/seasons.rs`

**Interfaces:**
- Consumes : `pyramid_sizes`, `cup_shape` (Task 6), `season_dates`/`DateRule::resolve` (Tasks 2, 7), `add_*` (Task 8).
- Produces :
  - `pub fn generate(params: &GenParams, rules: &RuleSet, seed: u64) -> World` (`rules` supposé validé ; copié dans `world.rules`).
  - `World::open_season(&mut self, nation: NationId, year: i32, tiers: &[Vec<TeamId>], previous: Option<SeasonId>) -> SeasonId` : crée la saison (dates du modèle de la nation pour `year`), puis, dans l'ordre de `competitions_of(nation)` : une édition de championnat par division (participations `round 1`, `seed` = division 1-based) ; l'édition de coupe (toutes les équipes de la pyramide, `round` = `cup_shape(...).entry_round[division]`, `seed` = division 1-based) ; l'édition de supercoupe si `previous` donne au moins deux participants distincts ; une édition de barrage par frontière à barrage dont les deux divisions existent (sans participation : elles naissent à la clôture des championnats). Pas d'édition de match d'appui (créée à la demande).
  - `World::validate` refuse `profile`/`calendar` hors bornes (`profil inconnu`, `calendrier inconnu`) et des règles invalides (`règles incohérentes`).

**Générateur :**
- Profil et calendrier de la nation `n` : `(n + offset_p) % profiles.len()` et `(n + offset_c) % calendars.len()`, offsets tirés une fois par `Rng::substream(seed, Stream::WorldGen, KIND_RULES << 32)` avec `const KIND_RULES: u64 = 4`. Ainsi le monde standard (8 nations) contient les 4 profils et les 3 calendriers.
- Divisions : `pyramid_sizes(clubs de la nation, &profile.pyramid)` remplace `league_sizes` (supprimée avec ses tests).
- Compétitions de chaque nation, dans cet ordre : championnats `"{nation} Division {t}"` (t = 1..=T), `"{nation} Cup"`, `"{nation} Super Cup"`, `"{nation} Play-off {t}"` pour chaque frontière à barrage (tier = division du haut), `"{nation} Decider"`.
- Première saison : celle du modèle qui contient `params.start` (`year = params.start.year`, ou `year − 1` si `season_start.resolve(year) > params.start`).
- Saison précédente inventée (`year − 1`, `closed: true`, `synthetic: true`) dans `seasons.rs` : éditions du championnat d'élite et de la coupe ; bilans des positions 1 à `min(4, taille de l'élite)` de l'élite (`Reason::Stay`), vainqueur (`position 1`, `Won { fixture: None }`) et, s'il y a au moins deux clubs, finaliste (`position 2`, `Eliminated { round: 0, fixture: None }`) de la coupe, avec une participation pour chacun. Tirages pondérés par la réputation, sans remise, parmi l'élite (championnat) et les deux premières divisions (coupe), flux `stream(seed, KIND_HISTORY, nation)` avec `const KIND_HISTORY: u64 = 5`.
- Participants de supercoupe dérivés de `previous` dans `open_season` : format `Two` : champion et vainqueur de coupe, ou champion et dauphin s'il s'agit du même club ; format `Four` : champion, dauphin, vainqueur et finaliste de coupe, doublons remplacés par les positions suivantes du championnat. `seed` = rang dans cette liste (1 = champion). Moins de participants distincts que le format : `Four` se joue à deux (les deux premiers) ; moins de deux : pas d'édition de supercoupe cette saison.
- Contrats : début = début de la première saison de la nation ; fin = `season_end.resolve(first_year + k − 1)` avec `k = rng.range(1, max_years)` (inchangé : 5 seniors, 3 moins de 19 ans et staff 5).
- `meta.today` = plus petit début de première saison parmi les nations (le 1er janvier 2026 dès qu'une nation joue sur l'année civile). Les âges restent calculés au `params.start`.
- Ordre : nations et compétitions, clubs et personnes, personnes libres, `rebuild_indexes()`, puis par nation saison inventée et `open_season` de la première saison.
- CLI (provisoire jusqu'à la Task 15) : `nouveau` charge `RuleSet::load_dir(Path::new("data"))` et affiche l'erreur de règles sans paniquer.
- Écart assumé avec la spec (§2, non-objectifs) : un profil déclare **une** coupe, qui est donc la coupe qualificative pour la supercoupe ; aucune clé de désignation en données tant qu'une deuxième coupe n'existe pas (elle demanderait aussi ses propres dates dans les modèles de calendrier). Le code de coupe (Tasks 11-12) travaille par édition et ne suppose pas une coupe unique. Reporter cet écart dans `docs/superpowers/specs/2026-12-10-jalon-1a-saison-nationale-design.md`, dans le commit de cette tâche.

- [ ] **Step 1: Tests** — mettre à jour les tests existants (helper `pub(crate) fn test_rules() -> RuleSet` dans `world.rs`, données du dépôt) :
  - `skeleton_matches_standard_preset` : 8 nations, 500 clubs, 1 000 équipes ; par nation, `competitions_of` = divisions + 4 + frontières à barrage ; tailles des éditions de championnat de la première saison = `pyramid_sizes(...)` ; `validate() == Ok(())`.
  - `reputation_decreases_with_tier` et `level_wages_and_nationality_follow_the_club` : lire les équipes d'une division par `teams_in_edition` de la première saison.
  - `squads_have_the_pinned_shape`, `ages_fit_roles` : date de référence `params.start`.
  - `contracts_run_from_start_to_a_june_30` devient `contracts_follow_the_nation_season` : début = début de la première saison de la nation du club ; fin = une fin de saison du modèle (`season_end.resolve(y)` pour un `y` de `first_year..first_year + 5`).
  - `worlds_with_few_tiers_are_valid` : inchangé dans son principe (1, 15, 24, 45 clubs).
  - `milestone0.rs` : `generate(&params, &rules, 42)` ; `DEMO_FINGERPRINT` mis à jour avec la nouvelle valeur (affichée par le test qui échoue), dans le même commit.
  - Nouveaux :

```rust
#[test]
fn standard_world_uses_every_calendar_and_profile() {
    let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
    let cals: BTreeSet<u16> = w.nations.iter().map(|n| n.calendar).collect();
    let profs: BTreeSet<u16> = w.nations.iter().map(|n| n.profile).collect();
    assert_eq!((cals.len(), profs.len()), (3, 4));
}

#[test]
fn first_season_contains_start_and_today_is_the_earliest_start() {
    let params = GenParams::preset(WorldSize::Standard);
    let w = generate(&params, &test_rules(), 42);
    let mut earliest = params.start;
    for n in 0..w.nations.len() {
        let nation = NationId::from_index(n);
        let s = w.season_at(nation, params.start).expect("saison en cours");
        assert!(!w.seasons[s.index()].closed);
        earliest = earliest.min(w.seasons[s.index()].start);
    }
    assert_eq!(w.meta.today, earliest);
    assert_eq!(earliest, Date::from_ymd(2026, 1, 1).unwrap());
}

#[test]
fn previous_season_is_synthetic_with_honours() {
    let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
    for n in 0..w.nations.len() {
        let first = w.seasons_of(NationId::from_index(n))[0];
        let s = &w.seasons[first.index()];
        assert!(s.synthetic && s.closed);
        let positions: Vec<u16> = w.editions_of_season(first).iter()
            .flat_map(|e| w.outcomes_of(*e)).map(|o| w.outcomes[o.index()].position).collect();
        assert_eq!(positions.iter().filter(|&&p| p == 1).count(), 2); // champion et vainqueur de coupe
        assert!(positions.contains(&4));
    }
}

#[test]
fn supercup_and_cup_entries_follow_the_profile() {
    let w = generate(&GenParams::preset(WorldSize::Standard), &test_rules(), 42);
    for (n, nation) in w.nations.iter().enumerate() {
        let profile = &w.rules.profiles[nation.profile as usize];
        let season = w.seasons_of(NationId::from_index(n))[1];
        let by_kind = |k| w.editions_of_season(season).iter().copied()
            .find(|e| w.competitions[w.editions[e.index()].competition.index()].kind == k);
        let expected = match profile.supercup.format { SupercupFormat::Two => 2, SupercupFormat::Four => 4 };
        assert_eq!(w.entries_of(by_kind(CompetitionKind::Supercup).unwrap()).len(), expected);
        let cup = by_kind(CompetitionKind::Cup).unwrap();
        let leagues: usize = w.editions_of_season(season).iter()
            .filter(|e| w.competitions[w.editions[e.index()].competition.index()].kind == CompetitionKind::League)
            .map(|e| w.entries_of(*e).len()).sum();
        assert_eq!(w.entries_of(cup).len(), leagues);
    }
}
```

- [ ] **Step 2: Lancer** `cargo test --workspace` → échecs attendus. **Step 3: Implémenter.** **Step 4: Lancer** `cargo test --workspace` puis `cargo test --workspace --release` → PASS.
- [ ] **Step 5: Commit** `feat(world): générateur à profils de nation, première saison et palmarès inventé`

---

### Task 10: `ofm-sim` — simulation, agenda dérivé, résultats, prolongation des contrats

**Files:**
- Modify: `Cargo.toml` (workspace : `ofm-sim = { path = "crates/ofm-sim" }`)
- Create: `crates/ofm-sim/Cargo.toml` (deps `ofm-core`, `ofm-rules`, `ofm-world`), `src/lib.rs`, `src/result.rs`

**Interfaces:**
- Consumes : `Agenda` (Task 1), `World` et `add_*` (Tasks 8-9), `Balance` (Task 3).
- Produces :
  - `pub struct Simulation { pub(crate) world: World, pub(crate) agenda: Agenda<Due> }` ; `Simulation::new(world: World) -> Simulation` (reconstruit l'agenda) ; `world(&self) -> &World` ; `into_world(self) -> World` ; `advance_day(&mut self) -> DayReport` ; `advance_until(&mut self, date: Date) -> u32` (jours simulés, tant que `today < date`).
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)] pub(crate) enum Due { Fixture(FixtureId), ContractEnd(ContractId) }` — l'ordre des variantes est l'ordre de traitement d'une journée ; la Task 11 insère `Draw(EditionId, u8)` **avant** `Fixture`, la Task 14 ajoute `SeasonEnd(SeasonId)` **après** `ContractEnd`.
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct DayReport { pub date: Date, pub fixtures: u32, pub seasons_closed: Vec<SeasonId> }`.
  - `pub fn team_strength(world: &World, team: TeamId, on: Date) -> u8` : moyenne entière des niveaux (`Person::level`) du meilleur gardien (joueur dont `best_position` est `Goalkeeper`) et des dix meilleurs joueurs de champ sous contrat le jour `on` ; poste manquant compté 1.
  - `pub(crate) fn regulation(home: u8, away: u8, neutral: bool, b: &Balance, rng: &mut Rng) -> (u8, u8)` : occasions `base + per_level × max(0, écart) + home_chances` (sans bonus si `neutral`) ; chaque occasion marque si `rng.below(1000) < conversion_permille`.
  - `pub(crate) fn extra_time(home: u8, away: u8, neutral: bool, b: &Balance, rng: &mut Rng) -> (u8, u8)` : mêmes occasions × `extra_time_percent / 100` (division entière).
  - `pub(crate) fn penalties(b: &Balance, rng: &mut Rng) -> (u8, u8)` : 5 tirs chacun en alternance avec arrêt dès que l'écart est irrattrapable, puis mort subite par paires ; après 50 paires, un `rng.below(2)` décide ; jamais d'égalité.
  - `pub(crate) fn play_fixture(world: &mut World, f: FixtureId)` : flux `Rng::substream(seed, Stream::Results, f)` ; à cette tâche, temps réglementaire seul (championnat) ; `neutral = venue != home_stadium(home)`.

**Agenda dérivé (`Simulation::new`) :** `Fixture(f)` à `f.date` pour chaque rencontre sans score ; `ContractEnd(c)` à `c.end` pour chaque contrat avec `end >= today`. Les Tasks 11 et 14 ajoutent les tirages et les fins de saison.

**Journée :**

```rust
pub fn advance_day(&mut self) -> DayReport {
    let today = self.world.meta.today;
    let mut report = DayReport { date: today, fixtures: 0, seasons_closed: Vec::new() };
    let mut touched = BTreeSet::new();
    let mut progressed = false;
    for due in self.agenda.take_day(today) {
        if !progressed && due > Due::Fixture(FixtureId(u32::MAX)) {
            self.progress(&touched); // Task 11+ : clôtures déclenchées par les matchs du jour
            progressed = true;
        }
        match due {
            Due::Fixture(f) => { play_fixture(&mut self.world, f); touched.insert(self.world.fixtures[f.index()].edition); report.fixtures += 1; }
            Due::ContractEnd(c) => self.renew(c),
        }
    }
    if !progressed { self.progress(&touched); }
    self.world.meta.today = today.add_days(1);
    report
}
```

(`progress` est vide à cette tâche.) `renew` : `end = Date::from_ymd(y + renewal_years, m, d)` (repli au 28 si la date n'existe pas), puis `ContractEnd(c)` à la nouvelle date, avec le commentaire `// shortcut: contracts renew automatically at expiry, until milestone 3 brings negotiations`.

- [ ] **Step 1: Tests** (`result.rs`, `lib.rs`). Helpers partagés par tous les tests de la crate, dans `lib.rs` : `#[cfg(test)] pub(crate) mod test_support` avec
  - `rules() -> RuleSet` (données du dépôt, `../../data`) ;
  - `demo() -> World` = `generate(&GenParams::preset(WorldSize::Demo), &rules(), 7)` ;
  - `current_season(sim: &Simulation) -> SeasonId` : la dernière saison non close de `NationId(0)` ;
  - `edition_of_kind(w: &World, season: SeasonId, kind: CompetitionKind) -> EditionId` (la première de ce type) ;
  - `leagues_of(w: &World, season: SeasonId) -> Vec<EditionId>` : éditions de championnat de la saison, triées par division.

```rust
#[test]
fn scores_are_deterministic_and_stronger_teams_score_more() {
    let b = rules().balance;
    let run = |seed| regulation(15, 8, false, &b, &mut Rng::from_seed(seed));
    assert_eq!(run(3), run(3));
    let (mut home, mut away) = (0u32, 0u32);
    for s in 0..10_000 { let (h, a) = run(s); home += u32::from(h); away += u32::from(a); }
    assert!(home > away * 3 / 2, "{home} / {away}");
}

#[test]
fn penalties_never_end_level_and_extra_time_is_shorter() {
    let b = rules().balance;
    let mut rng = Rng::from_seed(1);
    let (mut et, mut reg) = (0u32, 0u32);
    for _ in 0..5_000 {
        let (h, a) = penalties(&b, &mut rng);
        assert_ne!(h, a);
        let (x, y) = extra_time(10, 10, false, &b, &mut rng); et += u32::from(x + y);
        let (x, y) = regulation(10, 10, false, &b, &mut rng); reg += u32::from(x + y);
    }
    assert!(et * 2 < reg);
}

#[test]
fn team_strength_uses_best_eleven() {
    let w = demo();
    let on = GenParams::preset(WorldSize::Demo).start;
    let season = w.season_at(NationId(0), on).unwrap();
    let tiers: Vec<EditionId> = w.editions_of_season(season).iter().copied()
        .filter(|e| w.competitions[w.editions[e.index()].competition.index()].kind == CompetitionKind::League).collect();
    let avg = |e: EditionId| { let t: Vec<TeamId> = w.teams_in_edition(e).collect();
        t.iter().map(|&x| u32::from(team_strength(&w, x, on))).sum::<u32>() / t.len() as u32 };
    assert!(avg(tiers[0]) > avg(*tiers.last().unwrap()));
    assert_eq!(team_strength(&w, TeamId(0), Date::from_ymd(1990, 1, 1).unwrap()), 1);
}

#[test]
fn a_fixture_is_played_on_its_day() {
    let mut w = demo();
    let today = w.meta.today;
    let season = w.season_at(NationId(0), today).unwrap();
    let e = w.editions_of_season(season)[0];
    let teams: Vec<TeamId> = w.teams_in_edition(e).take(2).collect();
    let f = w.add_fixture(Fixture { edition: e, round: 1, leg: 1, date: today, home: teams[0], away: teams[1],
        venue: w.home_stadium(teams[0]), score: None });
    let mut sim = Simulation::new(w);
    assert_eq!(sim.advance_day().fixtures, 1);
    assert!(sim.world().fixtures[f.index()].score.is_some());
    assert_eq!(sim.world().validate(), Ok(()));
}

#[test]
fn contracts_renew_at_expiry() {
    let mut w = demo();
    let today = w.meta.today;
    w.contracts[0].end = today;
    let mut sim = Simulation::new(w);
    sim.advance_day();
    let end = sim.world().contracts[0].end;
    assert_eq!(end.ymd().0, today.ymd().0 + i32::from(rules().balance.renewal_years));
}

#[test]
fn rebuilt_agenda_equals_live_agenda() {
    let mut w = demo();
    let today = w.meta.today;
    w.contracts[0].end = today.add_days(3);
    let mut sim = Simulation::new(w);
    for _ in 0..5 { sim.advance_day(); }
    let rebuilt = Simulation::new(sim.world().clone());
    assert_eq!(rebuilt.agenda, sim.agenda);
}
```

- [ ] **Step 2: Lancer** `cargo test -p ofm-sim` → échec. **Step 3: Implémenter.** **Step 4: Lancer** → PASS.
- [ ] **Step 5: Commit** `feat(sim): simulation par agenda, modèle de score et prolongation des contrats`

---

### Task 11: `ofm-sim` — élimination directe : tirages, égalités, coupe, supercoupe

**Files:**
- Create: `crates/ofm-sim/src/knockout.rs` ; Modify: `src/lib.rs` (variante `Due::Draw`, `progress`, reconstruction des tirages), `play_fixture`

**Interfaces:**
- Consumes : `draw_pairs`, `seeded_pairs`, `cup_shape`, `season_dates` (Tasks 6-7) ; `Tie`, `CupRules`, `SupercupRules` (Task 3).
- Produces :
  - `Due::Draw(EditionId, u8)` (avant `Fixture`).
  - `pub(crate) fn cup_round_dates(world: &World, edition: EditionId) -> Vec<Date>` : les `rounds` dernières dates de `season_dates(model, year).cup` (`rounds` = `cup_shape` des tailles des championnats de la saison) ; `year` = année de `Season::start`.
  - `pub(crate) fn schedule_cup(sim: &mut Simulation, edition: EditionId)` : `Draw(edition, r)` à `date(r) − 7` pour `r` dans `1..=rounds` ; `rounds == 0` → bilan `Won { fixture: None }` du club unique.
  - `pub(crate) fn schedule_supercup(sim: &mut Simulation, edition: EditionId)` : date `supercup_opening` ou `supercup_midseason` selon `SupercupTiming` ; deux participants : un match ; quatre : demi-finales `seeded_pairs` (on compte les participations, pas le format : voir Task 9) ; terrain neutre = `national_stadium`.
  - `pub(crate) fn draw(sim: &mut Simulation, edition: EditionId, round: u8)` : vivants = participations de `round <= r` moins les perdants des tours précédents ; `draw_pairs` (vivants triés par id, flux `Draw`, clé `(edition << 8) | round`) ; `lower_tier_home` : si les `seed` diffèrent, le plus grand `seed` reçoit ; dernier tour (2 vivants) : terrain neutre `national_stadium` ; sinon stade du club qui reçoit ; une rencontre par paire à `cup_round_dates[r − 1]`, `Fixture` poussé dans l'agenda.
  - `pub(crate) fn tie_rule(world: &World, edition: EditionId, round: u8) -> Tie` : coupe `cup.tie()`, supercoupe `supercup.tie()`, barrage `playoff[round − 1].tie()`, match d'appui `ExtraTimeThenPenalties`.
  - `pub(crate) fn tie_winner(world: &World, legs: &[FixtureId]) -> TeamId` : agrégat des `Score::total`, puis tirs au but ; `BetterRanked` sans vainqueur à l'agrégat → plus petit `seed`.
  - `pub(crate) fn finish(world: &mut World, edition: EditionId)` : bilans de tous les participants : vainqueur `position 1, Won { fixture: Some(dernière manche de la finale) }`, finaliste `position 2`, les autres `position 0, Eliminated { round, fixture }`.
  - `play_fixture` : manche décisive d'une élimination directe (match unique, ou manche 2 d'un aller-retour : même édition, même tour, équipes inversées) → si l'agrégat est nul après le temps réglementaire : `ExtraTimeThenPenalties` → prolongation puis tirs au but si toujours nul ; `Penalties` → tirs au but ; `BetterRanked` → rien.
  - `progress` (cette tâche) : pour une coupe dont tous les matchs du tour courant sont joués et qui n'a plus de vivant que le vainqueur → `finish` ; pour une supercoupe à quatre dont les demi-finales sont jouées et sans finale → finale à la date des demi-finales + 3, terrain neutre ; supercoupe dont la finale est jouée → `finish`.
  - `Simulation::new` : `Draw(e, r)` pour chaque coupe d'une saison non close dont le tour `r` n'a encore aucune rencontre et dont la date de tirage est `>= today`.

- [ ] **Step 1: Tests** — `demo()` comme à la Task 10 ; helper `fn edition_of_kind(w, season, kind) -> EditionId`.

```rust
#[test]
fn draw_pairs_every_alive_team_once() {
    let mut sim = Simulation::new(demo());
    let season = current_season(&sim);
    let cup = edition_of_kind(sim.world(), season, CompetitionKind::Cup);
    knockout::draw(&mut sim, cup, 1);
    let w = sim.world();
    let entrants: Vec<TeamId> = w.entries_of(cup).iter().map(|e| &w.entries[e.index()]).filter(|e| e.round == 1).map(|e| e.team).collect();
    let fixtures: Vec<&Fixture> = w.fixtures_of(cup).iter().map(|f| &w.fixtures[f.index()]).collect();
    assert_eq!(fixtures.len(), entrants.len() / 2);
    let date = knockout::cup_round_dates(w, cup)[0];
    assert!(fixtures.iter().all(|f| f.round == 1 && f.date == date));
}

#[test]
fn lower_tier_hosts_when_enabled() {
    let mut r = rules();
    for p in &mut r.profiles {
        p.cup.lower_tier_home = true;
        p.cup.entry_rounds = vec![1, 1]; // les deux divisions au premier tour
    }
    let mut sim = Simulation::new(generate(&GenParams::preset(WorldSize::Demo), &r, 7));
    let season = current_season(&sim);
    let cup = edition_of_kind(sim.world(), season, CompetitionKind::Cup);
    knockout::draw(&mut sim, cup, 1);
    let w = sim.world();
    let seed = |t: TeamId| w.entries_of(cup).iter().map(|e| &w.entries[e.index()]).find(|e| e.team == t).unwrap().seed;
    for f in w.fixtures_of(cup).iter().map(|f| &w.fixtures[f.index()]) {
        assert!(seed(f.home) >= seed(f.away));
    }
}

#[test]
fn cup_runs_to_a_single_winner_with_consistent_tie_breaks() {
    let mut sim = Simulation::new(demo());
    let season = current_season(&sim);
    let cup = edition_of_kind(sim.world(), season, CompetitionKind::Cup);
    knockout::schedule_cup(&mut sim, cup);
    let final_day = *knockout::cup_round_dates(sim.world(), cup).last().unwrap();
    sim.advance_until(final_day.add_days(1));
    let w = sim.world();
    let outcomes: Vec<&Outcome> = w.outcomes_of(cup).iter().map(|o| &w.outcomes[o.index()]).collect();
    assert_eq!(outcomes.len(), w.entries_of(cup).len());
    assert_eq!(outcomes.iter().filter(|o| matches!(o.reason, Reason::Won { .. })).count(), 1);
    assert_eq!(outcomes.iter().filter(|o| o.position == 2).count(), 1);
    let tie = knockout::tie_rule(w, cup, 1);
    for f in w.fixtures_of(cup).iter().map(|f| &w.fixtures[f.index()]) {
        let s = f.score.unwrap();
        let level = s.home == s.away;
        assert_eq!(s.extra.is_some(), level && tie == Tie::ExtraTimeThenPenalties);
        assert_eq!(s.penalties.is_some(), level && s.total().0 == s.total().1 && tie != Tie::BetterRanked);
        if let Some((h, a)) = s.penalties { assert_ne!(h, a); }
    }
}

#[test]
fn supercup_of_four_creates_its_final() {
    let mut rules = rules();
    for p in &mut rules.profiles { p.supercup.format = SupercupFormat::Four; }
    let mut sim = Simulation::new(generate(&GenParams::preset(WorldSize::Demo), &rules, 7));
    let season = current_season(&sim);
    let sc = edition_of_kind(sim.world(), season, CompetitionKind::Supercup);
    knockout::schedule_supercup(&mut sim, sc);
    sim.advance_until(Date::from_ymd(2028, 1, 1).unwrap());
    let w = sim.world();
    assert_eq!(w.fixtures_of(sc).len(), 3);
    assert_eq!(w.outcomes_of(sc).len(), 4);
}
```

- [ ] **Step 2: Lancer** → échec. **Step 3: Implémenter.** **Step 4: Lancer** `cargo test -p ofm-sim` → PASS.
- [ ] **Step 5: Commit** `feat(sim): élimination directe, coupe nationale et supercoupe`

---

### Task 12: `ofm-sim` — calendrier d'une saison, faisabilité, `new_game` et saison déjà commencée

**Files:**
- Create: `crates/ofm-sim/src/plan.rs` ; Modify: `src/lib.rs`

**Interfaces:**
- Consumes : `round_robin`, `plan_league`, `assign_days`, `season_dates`, `blocked_ranges`, `check_nation`, `pyramid_sizes`, `cup_shape` (Tasks 4, 6, 7) ; `schedule_cup`, `schedule_supercup` (Task 11).
- Produces :
  - `pub(crate) fn specials(world: &World, season: SeasonId, tier: usize) -> Vec<Date>` : pour la division `tier` (0 = élite), les dates des tours de coupe à partir de son tour d'entrée (spec §5.5 : seules les divisions concernées perdent leur week-end), dates de supercoupe si l'édition existe (une, ou deux pour quatre participants : date et date + 3), date du match d'appui si `last_resort == Decider`, et les `L` premières dates de barrage, `L` = plus grand total de manches parmi les frontières à barrage de la nation. Ces trois dernières valent pour toutes les divisions.
  - `pub(crate) fn plan_season(sim: &mut Simulation, season: SeasonId)` : pour chaque championnat de la saison, `rounds = legs × (n − 1)` (pair) ou `legs × n` (impair) ; `plan_league(..., &specials(world, season, tier))` (une erreur ici est un défaut du moteur : la faisabilité a été vérifiée à la création, donc `expect` avec un message) ; `round_robin(n, legs, Rng::substream(seed, Stream::Calendar, (season << 8) | tier))` sur les équipes de l'édition triées par id ; la journée `k` reçoit `assign_days(&slots[k], matches, k)` ; rencontre au stade du club qui reçoit ; `Fixture` poussé. Un championnat d'une seule équipe n'a aucune rencontre : il reçoit tout de suite son bilan (`position 1`, `Stay`), sinon aucun match ne déclencherait sa clôture. Puis `schedule_supercup` si l'édition existe, `schedule_cup`.
  - `pub fn check_feasibility(rules: &RuleSet, profile: usize, calendar: usize, clubs: u32, first_year: i32, seasons: u32) -> Result<(), String>` : `check_nation` des tailles ; pour chaque année de `first_year..first_year + seasons` : nombre de tours de coupe ≤ `cup_dates.len()`, dates de coupe utilisées espacées d'au moins 8 jours et date de tirage (`− 7`) ≥ début de saison, total des manches de barrage ≤ `playoff_dates.len()`, et `plan_league` réussit pour chaque division, avec ses spéciales (mêmes règles que `specials`, calculées à partir des règles seules).
  - `#[derive(Debug)] pub enum NewGameError { Rules(RulesError), Nation { nation: String, problem: String } }` ; `Display` : `"règles invalides : {e}"` / `"{nation} : {problem}"` ; `impl std::error::Error`.
  - `pub fn new_game(params: &GenParams, rules: RuleSet, seed: u64) -> Result<Simulation, NewGameError>` : `rules.validate()` → `generate` → `check_feasibility(…, 8)` pour chaque nation (problème préfixé par la saison fautive, ex. `"saison 2029-30 : il manque 4 dates de championnat"`) → `Simulation::new` → `plan_season` de chaque première saison (par id croissant) → `advance_until(params.start)`.

- [ ] **Step 1: Tests**

```rust
#[test]
fn league_fixtures_cover_every_pair_on_planned_days() {
    let sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    let w = sim.world();
    let season = w.season_at(NationId(0), w.meta.today).unwrap();
    for e in w.editions_of_season(season).iter().copied()
        .filter(|e| w.competitions[w.editions[e.index()].competition.index()].kind == CompetitionKind::League) {
        let n = w.entries_of(e).len();
        assert_eq!(w.fixtures_of(e).len(), n * (n - 1)); // deux manches
    }
}

#[test]
fn first_season_respects_rest_blocks_and_specials() {
    let sim = new_game(&GenParams::preset(WorldSize::Standard), rules(), 42).unwrap();
    let w = sim.world();
    let mut by_team: BTreeMap<TeamId, Vec<Date>> = BTreeMap::new();
    for f in &w.fixtures { by_team.entry(f.home).or_default().push(f.date); by_team.entry(f.away).or_default().push(f.date); }
    for dates in by_team.values_mut() {
        dates.sort_unstable();
        assert!(dates.windows(2).all(|p| p[1].days() - p[0].days() >= 3), "{dates:?}");
    }
    for f in &w.fixtures {
        let season = &w.seasons[w.editions[f.edition.index()].season.index()];
        let nation = &w.nations[season.nation.index()];
        let blocked = blocked_ranges(&w.rules.calendars[nation.calendar as usize], &w.rules.defaults, season.start.ymd().0);
        assert!(!blocked.iter().any(|&(a, b)| a <= f.date && f.date <= b), "{:?}", f.date);
    }
}

#[test]
fn new_game_starts_on_july_first_with_calendar_year_nations_already_playing() {
    let params = GenParams::preset(WorldSize::Standard);
    let sim = new_game(&params, rules(), 42).unwrap();
    let w = sim.world();
    assert_eq!(w.meta.today, params.start);
    for (n, nation) in w.nations.iter().enumerate() {
        let calendar_year = w.rules.calendars[nation.calendar as usize].name == "calendar-year";
        let season = w.season_at(NationId::from_index(n), params.start).unwrap();
        let played = w.editions_of_season(season).iter().flat_map(|e| w.fixtures_of(*e))
            .filter(|f| w.fixtures[f.index()].score.is_some()).count();
        assert_eq!(played > 0, calendar_year, "nation {n}");
    }
    assert_eq!(w.validate(), Ok(()));
}

#[test]
fn shipped_data_is_feasible_for_eight_seasons() {
    let r = rules();
    for p in 0..r.profiles.len() { for c in 0..r.calendars.len() { for clubs in [24, 62, 63, 150] {
        assert_eq!(check_feasibility(&r, p, c, clubs, 2026, 8), Ok(()),
            "{} / {} / {clubs}", r.profiles[p].name, r.calendars[c].name);
    }}}
}

#[test]
fn infeasible_calendar_is_reported_at_creation() {
    let mut r = rules();
    for c in &mut r.calendars { c.league_end = c.league_start; }
    let e = new_game(&GenParams::preset(WorldSize::Demo), r, 7).err().unwrap();
    assert!(matches!(e, NewGameError::Nation { .. }), "{e}");
}
```

- [ ] **Step 2: Lancer** → échec. **Step 3: Implémenter.** **Step 4: Lancer** `cargo test -p ofm-sim` → PASS. Si `shipped_data_is_feasible_for_eight_seasons` échoue, ajuster `data/` (tailles `lower`, dates) et relancer aussi `cargo test -p ofm-rules`.
- [ ] **Step 5: Commit** `feat(sim): calendrier de saison, faisabilité et création de partie`

---

### Task 13: `ofm-sim` — clôture des championnats, match d'appui, barrages

**Files:**
- Create: `crates/ofm-sim/src/league.rs` ; Modify: `src/lib.rs` (`progress`), `src/knockout.rs` (progression des barrages)

**Interfaces:**
- Consumes : `rank`, `Ranking`, `Separator` (Task 5) ; `seat_position`, `seeded_pairs` (Task 6) ; `RuleSet::boundary` (Task 3) ; `finish`, `tie_winner` (Task 11).
- Produces :
  - `pub fn league_ranking(world: &World, edition: EditionId) -> Ranking` : `rank` des participations sur les rencontres jouées, points et critères du profil, `decided` = résultats du match d'appui de la saison entre deux équipes de l'édition, flux `Lots` clé `edition`. Publique pour la CLI : le classement affiché est celui qui a servi à la clôture.
  - `pub(crate) fn decisive_lines(size: u32, up_above: u8, down_below: u8, seats: &[u32]) -> Vec<u32>` : positions `p` telles que la frontière entre `p` et `p + 1` compte : 1 (titre), `up_above` (si > 0), `size − down_below` (si > 0), et `min − 1`, `max` des positions de barrage ; triées, sans doublon, dans `1..size`.
  - `pub(crate) fn needs_decider(ranking: &Ranking, lines: &[u32]) -> Option<(u32, u32)>` : un `Split` `Lots` à une ligne décisive, entre exactement deux équipes à égalité parfaite (le groupe à égalité de points ne contient qu'elles deux après les critères) → la paire.
  - `pub(crate) fn close_league(sim: &mut Simulation, edition: EditionId)` : si `last_resort == Decider` et `needs_decider` renvoie une paire sans match d'appui joué → crée (au besoin) l'édition `Decider` de la saison, les deux participations, la rencontre à `season_dates.decider` sur `national_stadium`, et s'arrête. Sinon écrit les bilans : `position` = rang ; `Promoted { places: up }` pour `p <= up` (frontière au-dessus), `Relegated { places: down }` pour `p > size − down` (frontière en dessous), `PlayoffSpot` pour une position de siège, sinon `Stay`.
  - `pub(crate) fn open_playoffs(sim: &mut Simulation, season: SeasonId)` : quand tous les championnats de la saison ont leurs bilans : pour chaque édition de barrage, participations de tous les sièges (`round` = tour du siège, `seed` = position dans la division du haut pour un siège Upper, `taille du haut + position` pour un siège Lower), puis rencontres du tour 1.
  - Progression des barrages (dans `knockout.rs`) : tour `r` = vainqueurs du tour `r − 1` + sièges du tour `r`, `seeded_pairs` par `seed` ; une manche : le mieux classé reçoit, sauf `neutral` (stade national) ; deux manches : aller chez le moins bien classé, retour chez le mieux classé ; dates `season_dates.playoffs[Σ manches des tours précédents + manche − 1]` ; dernier tour joué → `finish`.
  - `progress` : championnat dont toutes les rencontres sont jouées et sans bilan → `close_league` ; match d'appui joué → `close_league` du championnat des deux équipes ; après chaque clôture, `open_playoffs` si tous les championnats de la saison sont clos et qu'aucune édition de barrage n'a encore de participation.

- [ ] **Step 1: Tests**

```rust
#[test]
fn decisive_lines_examples() {
    assert_eq!(decisive_lines(18, 0, 2, &[16]), [1, 15, 16]);
    assert_eq!(decisive_lines(14, 2, 3, &[3, 4, 5, 6]), [1, 2, 6, 11]);
    assert_eq!(decisive_lines(1, 0, 0, &[]), Vec::<u32>::new());
}

/// Avance jusqu'au lendemain de la dernière date de barrage de la saison en cours de la nation 0.
fn through_playoffs(sim: &mut Simulation) -> SeasonId {
    let w = sim.world();
    let season = current_season(sim);
    let model = &w.rules.calendars[w.nations[0].calendar as usize];
    let last = *season_dates(model, w.seasons[season.index()].start.ymd().0).playoffs.last().unwrap();
    sim.advance_until(last.add_days(1));
    season
}

#[test]
fn leagues_close_with_reasons_and_playoffs_follow() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    let season = through_playoffs(&mut sim);
    let w = sim.world();
    let profile = &w.rules.profiles[w.nations[0].profile as usize];
    let b0 = &profile.boundaries[0];
    for e in leagues_of(w, season) {
        let outcomes: Vec<&Outcome> = w.outcomes_of(e).iter().map(|o| &w.outcomes[o.index()]).collect();
        assert_eq!(outcomes.len(), w.entries_of(e).len());
        let tier = w.competitions[w.editions[e.index()].competition.index()].tier;
        let count = |f: fn(&Reason) -> bool| outcomes.iter().filter(|o| f(&o.reason)).count();
        if tier == 1 { assert_eq!(count(|r| matches!(r, Reason::Relegated { .. })), usize::from(b0.down)); }
        if tier == 2 { assert_eq!(count(|r| matches!(r, Reason::Promoted { .. })), usize::from(b0.up)); }
    }
    let playoff = edition_of_kind(w, season, CompetitionKind::Playoff);
    let won = w.outcomes_of(playoff).iter().filter(|o| matches!(w.outcomes[o.index()].reason, Reason::Won { .. })).count();
    assert_eq!(won, 1);
}

#[test]
fn better_ranked_ties_need_no_extra_time() {
    let mut r = rules();
    r.profiles.retain(|p| p.name == "quartet"); // barrage où le mieux classé passe à égalité
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), r, 7).unwrap();
    let season = through_playoffs(&mut sim);
    let w = sim.world();
    let playoff = edition_of_kind(w, season, CompetitionKind::Playoff);
    assert!(!w.fixtures_of(playoff).is_empty());
    for f in w.fixtures_of(playoff).iter().map(|f| &w.fixtures[f.index()]) {
        let s = f.score.unwrap();
        assert_eq!((s.extra, s.penalties), (None, None));
    }
    assert_eq!(w.outcomes_of(playoff).iter()
        .filter(|o| matches!(w.outcomes[o.index()].reason, Reason::Won { .. })).count(), 1);
}

#[test]
fn decider_is_played_for_a_decisive_two_team_tie() {
    let mut r = rules();
    r.profiles.retain(|p| p.name == "broad"); // dernier recours : match d'appui
    let mut w = new_game(&GenParams::preset(WorldSize::Demo), r, 7).unwrap().into_world();
    let season = w.season_at(NationId(0), w.meta.today).unwrap();
    let top = leagues_of(&w, season)[0];
    let mut teams: Vec<TeamId> = w.teams_in_edition(top).collect();
    teams.sort_unstable();
    let (a, b) = (teams[0], teams[1]);
    // A et B battent tout le monde 1-0 et font 0-0 entre eux ; les autres matchs : 2-1 pour le plus petit id.
    // A et B sont alors à égalité sur tous les critères ; les autres sont séparés aux points.
    for f in w.fixtures_of(top).to_vec() {
        let fx = &mut w.fixtures[f.index()];
        let pair = [fx.home, fx.away];
        let (h, aw) = if pair.contains(&a) && pair.contains(&b) { (0, 0) }
            else if fx.home == a || fx.home == b { (1, 0) }
            else if fx.away == a || fx.away == b { (0, 1) }
            else if fx.home < fx.away { (2, 1) } else { (1, 2) };
        fx.score = Some(Score { home: h, away: aw, extra: None, penalties: None });
    }
    // Scores écrits d'avance : l'invariant score/date est volontairement rompu, ne pas appeler validate.
    let mut sim = Simulation::new(w); // l'agenda ignore les rencontres déjà notées
    league::close_league(&mut sim, top);
    let (decider_day, national) = {
        let w = sim.world();
        assert!(w.outcomes_of(top).is_empty());
        let decider = edition_of_kind(w, season, CompetitionKind::Decider);
        let f = &w.fixtures[w.fixtures_of(decider)[0].index()];
        assert!([f.home, f.away].contains(&a) && [f.home, f.away].contains(&b));
        (f.date, f.venue == w.national_stadium(NationId(0)))
    };
    assert!(national);
    sim.advance_until(decider_day.add_days(1));
    let w = sim.world();
    assert_eq!(w.outcomes_of(top).len(), teams.len());
    let ranking = league_ranking(w, top);
    assert_eq!((ranking.splits.len(), ranking.splits[0].upper, ranking.splits[0].by), (1, 0, Separator::Decider));
}
```

- [ ] **Step 2: Lancer** → échec. **Step 3: Implémenter.** **Step 4: Lancer** `cargo test -p ofm-sim` → PASS.
- [ ] **Step 5: Commit** `feat(sim): clôture des championnats, match d'appui et barrages`

---

### Task 14: `ofm-sim` — fin de saison, passages, saison suivante

**Files:**
- Create: `crates/ofm-sim/src/season.rs` ; Modify: `src/lib.rs` (`Due::SeasonEnd`, `advance_seasons`, reconstruction)

**Interfaces:**
- Consumes : `open_season` (Task 9), `plan_season` (Task 12), bilans (Tasks 11, 13).
- Produces :
  - `Due::SeasonEnd(SeasonId)` (après `ContractEnd`) ; `Simulation::new` le pousse à `end` pour chaque saison non close.
  - `pub(crate) fn next_tiers(world: &World, season: SeasonId) -> Vec<Vec<TeamId>>` : pour chaque division, les équipes `Stay`/`PlayoffSpot` restent, `Promoted` monte d'une division, `Relegated` descend d'une division ; puis, pour chaque barrage de la frontière `(t, t + 1)` : le vainqueur va en `t`, tous les autres participants en `t + 1`. Chaque division triée par id. `assert_eq!` des tailles avec la saison courante (défaut du moteur sinon).
  - `pub(crate) fn close_season(sim: &mut Simulation, season: SeasonId)` : `assert!` que chaque édition de la saison a autant de bilans que de participations (message nommant l'édition) ; `open_season(nation, year + 1, &next_tiers, Some(season))` ; `plan_season` de la nouvelle saison ; `SeasonEnd(nouvelle)` ; `closed = true` ; ajout à `DayReport::seasons_closed`.
  - `pub fn advance_seasons(&mut self, n: u32) -> u32` : avance jusqu'à ce que chaque nation ait clos `n` saisons de plus ; renvoie le nombre de jours.

- [ ] **Step 1: Tests**

```rust
#[test]
fn season_rolls_over_with_movements_applied() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    let first = sim.world().season_at(NationId(0), sim.world().meta.today).unwrap();
    sim.advance_seasons(1);
    let w = sim.world();
    assert!(w.seasons[first.index()].closed);
    let next = *w.seasons_of(NationId(0)).last().unwrap();
    let tiers_before = leagues_of(w, first);
    let tiers_after = leagues_of(w, next);
    for (a, b) in tiers_before.iter().zip(&tiers_after) {
        assert_eq!(w.entries_of(*a).len(), w.entries_of(*b).len());
    }
    let after_top: BTreeSet<TeamId> = w.teams_in_edition(tiers_after[0]).collect();
    for o in w.outcomes_of(tiers_before[1]).iter().map(|o| &w.outcomes[o.index()]) {
        if matches!(o.reason, Reason::Promoted { .. }) { assert!(after_top.contains(&o.team)); }
    }
    for o in w.outcomes_of(tiers_before[0]).iter().map(|o| &w.outcomes[o.index()]) {
        if matches!(o.reason, Reason::Relegated { .. }) { assert!(!after_top.contains(&o.team)); }
    }
    assert!(!w.fixtures_of(tiers_after[0]).is_empty());
    assert_eq!(w.validate(), Ok(()));
}

#[test]
fn league_at_tracks_a_promoted_club() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    let first = sim.world().season_at(NationId(0), sim.world().meta.today).unwrap();
    sim.advance_seasons(1);
    let w = sim.world();
    let (old, new) = (leagues_of(w, first), leagues_of(w, *w.seasons_of(NationId(0)).last().unwrap()));
    let promoted = w.outcomes_of(old[1]).iter().map(|o| &w.outcomes[o.index()])
        .find(|o| matches!(o.reason, Reason::Promoted { .. })).unwrap().team;
    let s_old = &w.seasons[first.index()];
    assert_eq!(w.league_at(promoted, s_old.end), Some(old[1]));
    assert_eq!(w.league_at(promoted, s_old.end.add_days(1)), Some(new[0]));
}

#[test]
fn two_seasons_complete_and_squads_never_lapse() {
    let mut sim = new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    sim.advance_seasons(2);
    let w = sim.world();
    assert_eq!(w.validate(), Ok(()));
    for (i, t) in w.teams.iter().enumerate() {
        if t.kind == TeamKind::Senior { assert!(w.squad_at(TeamId::from_index(i), w.meta.today).count() >= 11); }
    }
}

#[test]
fn tiny_nations_complete_a_season() {
    for clubs in [1, 15, 24] {
        let params = GenParams { clubs, persons: clubs * PERSONS_PER_CLUB, ..GenParams::preset(WorldSize::Demo) };
        let mut sim = new_game(&params, rules(), 7).unwrap();
        sim.advance_seasons(1);
        assert_eq!(sim.world().validate(), Ok(()), "{clubs} clubs");
    }
}
```

(`leagues_of` et les autres helpers viennent de `test_support`, Task 10.)

- [ ] **Step 2: Lancer** → échec. **Step 3: Implémenter.** **Step 4: Lancer** `cargo test -p ofm-sim` → PASS.
- [ ] **Step 5: Commit** `feat(sim): fin de saison, montées, descentes et saison suivante`

---

### Task 15: `ofm-cli` — nouveau, simuler, classement, calendrier, palmarès, info

**Files:**
- Modify: `crates/ofm-cli/Cargo.toml` (deps `ofm-rules`, `ofm-sim`), `crates/ofm-cli/src/main.rs`, `CLAUDE.md` (section Commandes)

**Interfaces:**
- Consumes : `new_game`, `Simulation`, `league_ranking`, `DayReport` (Tasks 10-14).
- Produces :
  - `enum Span { Days(u32), Until(Date), Seasons(u32) }`.
  - `Command` gagne : `New { path, size, seed, data: PathBuf }` (défaut `data`), `Simulate { path, span: Span }` (défaut `Days(1)`), `Table { path, competition: Option<String> }`, `Fixtures { path, club: String }`, `Honours { path, nation: Option<String> }` ; `Info` inchangé.
  - Commandes : `nouveau <fichier> [--taille …] [--graine …] [--donnees <dossier>]`, `simuler <fichier> [--jours <n> | --jusqu-au <AAAA-MM-JJ> | --saisons <n>]` (options exclusives), `classement <fichier> [--competition <nom>]`, `calendrier <fichier> --club <nom>`, `palmares <fichier> [--nation <nom>]`, `info <fichier>`.
  - `fn find_by_name<T: Copy>(items: impl Iterator<Item = (T, String)>, query: &str) -> Result<T, String>` : comparaison en minuscules (`to_lowercase`) ; correspondance exacte unique → elle ; sinon correspondances partielles : une → elle ; aucune → `aucun résultat pour « {query} »` ; plusieurs → `« {query} » est ambigu : A, B, C` (10 noms au plus, triés).
  - Formatage (fonctions pures testables qui renvoient `Vec<String>`) : `table_lines(w, edition)` (en-tête `Pos Club J G N P BP BC Diff Pts`, puis une ligne par équipe, puis une ligne par départage : `« X devant Y : différence de buts (+12 contre +9) »`, `confrontations directes`, `tirage au sort`, `match d'appui`) ; `fixture_lines(w, team)` (date `AAAA-MM-JJ` + jour abrégé `lun.`…`dim.`, compétition, domicile – extérieur, score ou `—`, mention `a.p.` / `t.a.b. x-y`) ; `honours_lines(w, nation)` (par saison close : champion d'élite, vainqueur de coupe, de supercoupe, montées et descentes, `(saison inventée)` pour une saison `synthetic`) ; libellé de saison `2026-27` ou `2026`.
  - `nouveau` : `RuleSet::load_dir(data)` puis `new_game` ; affiche graine, volumétrie, date du monde et nombre de matchs déjà joués (saisons sur l'année civile).
  - `simuler` : charge, `Simulation::new`, avance, enregistre, affiche jours, matchs, saisons closes et durée.
  - `info` : ajoute la date du monde et, par nation, la saison en cours.
  - Mettre à jour la section Commandes de `CLAUDE.md` (exemples `nouveau`, `simuler --saisons 1`, `classement`, `calendrier --club`, `palmares`).

- [ ] **Step 1: Tests** (module `tests` de `main.rs`)

```rust
#[test]
fn parses_new_commands() {
    assert_eq!(parse(&args("simuler m.ofm --saisons 2")), Ok(Command::Simulate { path: "m.ofm".into(), span: Span::Seasons(2) }));
    assert_eq!(parse(&args("simuler m.ofm")), Ok(Command::Simulate { path: "m.ofm".into(), span: Span::Days(1) }));
    assert_eq!(parse(&args("simuler m.ofm --jusqu-au 2027-05-01")),
        Ok(Command::Simulate { path: "m.ofm".into(), span: Span::Until(Date::from_ymd(2027, 5, 1).unwrap()) }));
    assert_eq!(parse(&args("calendrier m.ofm --club Orsk")), Ok(Command::Fixtures { path: "m.ofm".into(), club: "Orsk".into() }));
    assert_eq!(parse(&args("nouveau m.ofm --donnees mods")).map(|c| matches!(c, Command::New { data, .. } if data == PathBuf::from("mods"))), Ok(true));
}

#[test]
fn rejects_bad_new_commands() {
    for bad in ["simuler", "simuler m.ofm --jours 2 --saisons 1", "simuler m.ofm --jusqu-au 2027-02-30",
                "calendrier m.ofm", "classement", "palmares m.ofm --nation"] {
        assert!(parse(&args(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn find_by_name_cases() {
    let items = || [(1, "Orsk FC".to_string()), (2, "Orsk Rovers".to_string()), (3, "Étoile Varn".to_string())].into_iter();
    assert_eq!(find_by_name(items(), "orsk fc"), Ok(1));
    assert_eq!(find_by_name(items(), "étoile"), Ok(3));
    assert!(find_by_name(items(), "Orsk").unwrap_err().contains("ambigu"));
    assert!(find_by_name(items(), "Zzz").unwrap_err().contains("aucun résultat"));
}

#[test]
fn formatting_on_a_demo_season() {
    let mut sim = ofm_sim::new_game(&GenParams::preset(WorldSize::Demo), rules(), 7).unwrap();
    sim.advance_seasons(1);
    let w = sim.world();
    let season = w.seasons_of(NationId(0))[1]; // [0] est la saison inventée
    let top = w.editions_of_season(season)[0]; // open_season crée l'élite en premier
    let lines = table_lines(w, top);
    assert!(lines[0].starts_with("Pos"));
    assert!(lines.len() > w.entries_of(top).len());
    assert!(honours_lines(w, NationId(0)).iter().any(|l| l.contains("saison inventée")));
    let team = w.teams_in_edition(top).next().unwrap();
    assert!(fixture_lines(w, team).iter().any(|l| l.contains("sam.") || l.contains("dim.")));
}
```

- [ ] **Step 2: Lancer** `cargo test -p ofm-cli` → échec. **Step 3: Implémenter.** **Step 4: Lancer** → PASS, puis à la main : `cargo run --release -p ofm-cli -- nouveau monde.ofm --taille demo --graine 42`, `… simuler monde.ofm --saisons 1`, `… classement monde.ofm`, `… palmares monde.ofm` ; vérifier que les sorties se lisent.
- [ ] **Step 5: Commit** `feat(cli): commandes simuler, classement, calendrier et palmarès`

---

### Task 16: Critère de sortie, budgets, calibrage, documentation

**Files:**
- Create: `crates/ofm-sim/tests/milestone1a.rs`
- Modify: `crates/ofm-sim/Cargo.toml` (dev-dependency `crc32fast.workspace = true`), `data/balance.toml` (calibrage), `docs/SPEC.md` (§5, §10, §22), `CLAUDE.md` (état, bloc d'architecture)

**Interfaces:**
- Consumes : tout ce qui précède.

- [ ] **Step 1: Test du critère de sortie** (`milestone1a.rs`, monde standard, graine 42) — une fonction `fn first_season() -> Simulation` (`new_game` + `advance_seasons(1)`) et une vérification par test :
  - `every_team_plays_its_full_league_schedule` : dans chaque première saison, chaque équipe d'un championnat de taille `n` a joué `legs × (n − 1)` rencontres de championnat.
  - `every_knockout_has_one_winner` : chaque coupe, supercoupe, barrage et match d'appui des premières saisons a exactement un bilan `Won` et autant de bilans que de participations.
  - `calendar_rules_hold` : repos ≥ 3 jours par équipe sur toutes les rencontres ; aucune rencontre dans `blocked_ranges` ; chaque rencontre de championnat jouée un jour du week-end de son modèle, un soir `midweek` ou une journée de fête.
  - `first_season_was_already_running_for_calendar_year_nations` : leurs premières rencontres sont datées avant le 2026-07-01 ; chaque nation a une supercoupe jouée dans sa première saison.
  - `seasons_roll_over` : première saison close, tailles de division conservées, saison suivante avec des rencontres de championnat ; chaque bilan de championnat a une raison cohérente avec sa position ; chaque égalité de points de `league_ranking` a son `Split`.
  - `same_seed_same_world` : deux `first_season()` → `to_bytes` identiques.
  - `reload_mid_season_continues_identically` : A = `new_game`, puis pour chaque date de `[2027-01-08, 2027-02-10, 2027-05-21]` : `advance_until(date)` → `to_bytes` → `from_bytes` → `Simulation::new` ; enfin `advance_until(2027-07-15)`. B = même partie avancée d'une traite jusqu'au 2027-07-15. `to_bytes` identiques. Avant chaque rechargement, le test vérifie que l'état couvre le cas visé : le 2027-01-08, une supercoupe a des rencontres jouées et une finale à jouer ; le 2027-02-10, une coupe a un tour sans rencontre (tirage à venir) ; le 2027-05-21, un barrage a des rencontres jouées et d'autres à jouer. Si la graine 42 ne produit pas un de ces cas à la date prévue (le profil et le calendrier des nations dépendent de la graine), déplacer la date, pas l'assertion. Le 2027-07-15, les nations août-mai ont changé de saison.
  - `demo_season_is_identical_on_every_platform` : `crc32fast::hash(&to_bytes(...))` du monde démo graine 42 après `advance_seasons(1)` égal à `const DEMO_SEASON_FINGERPRINT: u32` (valeur relevée au premier passage, puis figée ; la CI Linux et Windows doit la retrouver).

Si le test standard dépasse 60 s en debug, le marquer `#[cfg_attr(debug_assertions, ignore = "monde standard mesuré en --release")]` comme les budgets.

- [ ] **Step 2: Budgets** (`#[cfg_attr(debug_assertions, ignore = "budget mesuré en --release")]`) :
  - `full_world_busiest_day_under_one_second` : `new_game` complet, graine 42, puis `advance_day` jusqu'à ce que chaque nation ait clos une saison, en gardant le maximum par jour ; `assert!(max < Duration::from_secs(1))` ; afficher le maximum et le total.
  - `three_division_season_under_two_minutes` : règles livrées réduites à un profil `{ top = 20, lower = 20, min = 10 }`, `GenParams { nations: 1, clubs: 60, persons: 60 * PERSONS_PER_CLUB, .. }` (trois divisions de 20) ; `advance_seasons(1)` < 120 s.
  - `standard_world_after_a_season_meets_save_budgets` : sauvegarde < 2 s, fichier < 50 Mo, chargement < 2 s.

- [ ] **Step 3: Calibrage** (`calibration_targets_hold`, ignoré en debug) : monde standard, graine 42, deux saisons ; sur toutes les rencontres de championnat jouées : moyenne de buts dans [2,3 ; 3,0], victoires à domicile dans [40 % ; 50 %], nuls dans [22 % ; 30 %] (calculs en entiers : pour mille) ; sur chaque édition d'élite close : le champion figure parmi les quatre plus fortes `team_strength` au début de la saison dans au moins 70 % des éditions, et le plus fort n'est pas champion dans 100 % des cas.

- [ ] **Step 4: Lancer** `cargo test --workspace --release` ; ajuster `data/balance.toml` jusqu'à ce que `calibration_targets_hold` passe (jamais le code du modèle), puis relever `DEMO_SEASON_FINGERPRINT`.

- [ ] **Step 5: Documentation**
  - `docs/SPEC.md` §22 : remplacer la ligne du jalon 1 par 1a (saison nationale réaliste, critère : une saison se déroule sans intervention) et 1b (coupes continentales) ; §5 : saisons par nation, pauses internationales communes, calendrier généré par modèle ; §10 : formats de base (championnat, élimination directe, barrage en duel ou en échelle, supercoupe), départage expliqué, dernier recours.
  - `CLAUDE.md` : « État : jalon 1a terminé (saison nationale réaliste). Prochain : jalon 1b (coupes continentales). » ; bloc d'architecture : `ofm-core` (+ agenda), `ofm-rules`, `ofm-sim` existent ; `data/` décrit.

- [ ] **Step 6: Vérifier** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo test --workspace --release` → tout passe.
- [ ] **Step 7: Commit** `test(sim): critère de sortie du jalon 1a, budgets et calibrage` puis `docs: jalon 1a terminé`

# Jalon 0 — Modèle de données, générateur de monde et sauvegarde : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** un monde fictif de 500 clubs (preset Standard) se génère à partir d'une graine, se sauvegarde et se recharge à l'identique, dans les budgets de SPEC §3 et KNOWN-ISSUES §3.

**Architecture:** workspace cargo à trois crates. `ofm-core` : dates, RNG déterministe, index de groupes, sans aucune notion de football. `ofm-world` : entités en tableaux compacts indexés par id, index dérivés, validation, générateur, sauvegarde sectionnée. `ofm-cli` : binaire headless `ofm`. Le monde est une structure canonique unique ; les index sont dérivés, reconstruits au chargement, jamais sauvegardés.

**Tech Stack:** Rust 1.99 stable, édition 2024 ; `serde` 1 (derive), `postcard` 1 (alloc), `lz4_flex` 0.14, `crc32fast` 1 ; GitHub Actions (Ubuntu + Windows).

**Spec:** `docs/SPEC.md` (§3, §4, §5, §6.1, §11.4, §19, §20, §22 jalon 0), `docs/KNOWN-ISSUES.md` (§1 n° 3-6 et 14, §2.1, §3), `CLAUDE.md`.

## Global Constraints

- Rust stable, `edition = "2024"`, workspace `resolver = "3"`, `license = "GPL-3.0-or-later"`.
- Dépendances autorisées au jalon 0 : `serde` (feature `derive`), `postcard = { version = "1", features = ["alloc"] }`, `lz4_flex = "0.14"`, `crc32fast = "1"`. Aucune autre (ni rand, ni clap, ni chrono, ni thiserror, ni tempfile, ni criterion).
- `ofm-core` et `ofm-world` : aucune dépendance graphique, réseau ou plateforme.
- Aucun flottant dans `ofm-world` : génération en entiers, pour des mondes identiques sur toutes les plateformes.
- Aucune itération sur `HashMap`/`HashSet` dans du code qui influe sur le résultat. Une `HashMap` utilisée seulement pour la recherche est permise.
- Aucun aléa hors de `ofm_core::Rng` dans `ofm-core`/`ofm-world`.
- Identifiants : `u32` typés, égaux à l'index de la ligne dans sa table. Une ligne n'est jamais supprimée, donc un id n'est jamais réutilisé.
- Presets de volumétrie (SPEC §3), exacts : Demo 1 nation / 24 clubs / 5 000 personnes ; Standard 8 / 500 / 120 000 ; Complet 40 / 6 000 / 900 000.
- Budgets, mesurés en `--release` : Standard → sauvegarde < 2 s, chargement < 2 s, fichier < 50 Mo, mémoire estimée < 800 Mo ; Complet → sauvegarde < 2 s, chargement < 10 s, mémoire estimée < 3 Go.
- Clean-room : écrire à partir de `docs/` uniquement. Noms de personnes, villes, clubs et nations générés à partir de syllabes inventées pour ce projet. Aucune donnée réelle.
- Code, identifiants et commentaires en anglais ; messages de la CLI, messages d'erreur et docs en français.
- Avant la première version publique, tout changement de format de sauvegarde incrémente `FORMAT_VERSION`, sans migration.
- Chaque commit passe `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo test --workspace`.

## Review Focus

1. Sauvegarde tronquée, corrompue ou qui n'en est pas une (fichier partagé par la communauté) → erreur claire, jamais de panique. Tests : Task 8 `rejects_truncated_input_without_panicking`, `detects_flipped_byte`, `rejects_foreign_file`.
2. Sauvegarde aux sommes de contrôle valides mais aux références hors bornes (fichier forgé, mod cassé) → `SaveError::Integrity`, jamais de panique plus loin. Test : Task 8 `rejects_dangling_reference`.
3. Section dont le préfixe lz4 annonce une taille démesurée (bombe de décompression) → `SaveError::TooLarge` avant toute allocation. Test : Task 8 `rejects_oversized_section`.
4. Sauvegarde qui échoue en cours d'écriture → l'ancienne sauvegarde reste intacte. Test : Task 8 `failed_save_keeps_previous_file`.
5. Noms générés en double (deux clubs homonymes dans une nation, deux nations homonymes) → noms uniques. Tests : Task 6 `nation_names_are_unique`, `club_names_are_unique_per_nation`.

---

## Structure des fichiers

```
Cargo.toml                               workspace, dépendances partagées
.github/workflows/ci.yml                 fmt, clippy, tests debug + release, Ubuntu + Windows
crates/ofm-core/src/lib.rs               réexports
crates/ofm-core/src/date.rs              Date (jour civil), calcul d'âge
crates/ofm-core/src/rng.rs               Rng SplitMix64, flux par sous-système
crates/ofm-core/src/group_index.rs       GroupIndex : clé → tranche de valeurs
crates/ofm-world/src/lib.rs              réexports
crates/ofm-world/src/ids.rs              macro define_id! et types d'id
crates/ofm-world/src/model.rs            entités et énumérations
crates/ofm-world/src/names.rs            Names : table de chaînes internées
crates/ofm-world/src/world.rs            World, index dérivés, requêtes datées, validation
crates/ofm-world/src/generate/mod.rs     GenParams, presets, répartition, squelette du monde
crates/ofm-world/src/generate/naming.rs  noms fictifs par syllabes
crates/ofm-world/src/generate/people.rs  joueurs, staff, personnes hors club, contrats
crates/ofm-world/src/save.rs             conteneur sectionné, save/load
crates/ofm-world/tests/milestone0.rs     critère de sortie, budgets, empreinte multiplateforme
crates/ofm-cli/src/main.rs               binaire `ofm` : nouveau, info
docs/SAVE-FORMAT.md                      format de sauvegarde documenté
```

## Hors périmètre (jalons suivants)

- Agenda d'échéances et avancement du temps ; saisons ; appartenance datée aux ligues (`Team::league` est l'état courant) : jalon 1.
- Régions, plusieurs stades par club, rencontres, événements, actualités : jalons 1 et suivants.
- Moteur de règles déclaratif. D'ici là, les paramètres du générateur restent des constantes Rust.
- Prêts, clauses, finances, état des joueurs (forme, moral, blessures), attributs du staff, équipes réserve et féminines.
- API de mutation du monde qui tient les index à jour : jalon 3. Au jalon 0, le générateur remplit les tables puis appelle `rebuild_indexes`.
- Recherche indexée de joueurs (< 100 ms sur 500 000) : jalon 3, avec l'écran de transferts.
- Format texte lisible pour le modding : jalon 7.

---

### Task 1: Workspace, CI et type `Date`

**Files:**
- Create: `Cargo.toml`, `.github/workflows/ci.yml`, `crates/ofm-core/Cargo.toml`, `crates/ofm-core/src/lib.rs`, `crates/ofm-core/src/date.rs`

**Interfaces:**
- Produces :
  - `ofm_core::Date` : `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)] pub struct Date(i32)`, nombre de jours depuis le 1970-01-01 (jour 0).
  - `Date::from_days(days: i32) -> Date` et `Date::days(self) -> i32`, toutes deux `const`.
  - `Date::from_ymd(year: i32, month: u8, day: u8) -> Option<Date>` : `None` si la date n'existe pas.
  - `Date::ymd(self) -> (i32, u8, u8)`.
  - `Date::add_days(self, n: i32) -> Date`.
  - `Date::age_on(self, on: Date) -> i32` : `self` est une date de naissance ; renvoie les années révolues au jour `on`.

- [ ] **Step 1: Créer le workspace**

`Cargo.toml` à la racine :

```toml
[workspace]
resolver = "3"
members = ["crates/*"]

[workspace.package]
edition = "2024"
license = "GPL-3.0-or-later"

[workspace.dependencies]
serde = { version = "1", features = ["derive"] }
postcard = { version = "1", features = ["alloc"] }
lz4_flex = "0.14"
crc32fast = "1"
ofm-core = { path = "crates/ofm-core" }
ofm-world = { path = "crates/ofm-world" }
```

`crates/ofm-core/Cargo.toml` : package `ofm-core`, `edition.workspace = true`, `license.workspace = true`, dépendance `serde.workspace = true`. `lib.rs` déclare `mod date;` et `pub use date::Date;`.

`.github/workflows/ci.yml` :

```yaml
name: CI
on: [push, pull_request]
jobs:
  check:
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v7
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: rustfmt, clippy
      - run: cargo fmt --all --check
      - run: cargo clippy --workspace --all-targets -- -D warnings
      - run: cargo test --workspace
      - run: cargo test --workspace --release
```

- [ ] **Step 2: Écrire les tests de `date.rs`** (module `#[cfg(test)]`)

```rust
#[test]
fn known_day_numbers() {
    assert_eq!(Date::from_ymd(1970, 1, 1), Some(Date::from_days(0)));
    assert_eq!(Date::from_ymd(1969, 12, 31), Some(Date::from_days(-1)));
    assert_eq!(Date::from_ymd(2000, 3, 1), Some(Date::from_days(11017)));
    assert_eq!(Date::from_ymd(2024, 2, 29), Some(Date::from_days(19782)));
    assert_eq!(Date::from_ymd(2026, 7, 1), Some(Date::from_days(20635)));
    assert_eq!(Date::from_ymd(2027, 6, 30), Some(Date::from_days(20999)));
    assert_eq!(Date::from_ymd(1600, 1, 1), Some(Date::from_days(-135140)));
}

#[test]
fn rejects_impossible_dates() {
    for (y, m, d) in [(2026, 2, 29), (2100, 2, 29), (2026, 13, 1), (2026, 0, 1), (2026, 4, 31), (2026, 1, 0)] {
        assert_eq!(Date::from_ymd(y, m, d), None, "{y}-{m}-{d}");
    }
    assert!(Date::from_ymd(2000, 2, 29).is_some());
}

#[test]
fn ymd_roundtrips_over_five_centuries() {
    for days in -135_140..=60_000 {
        let (y, m, d) = Date::from_days(days).ymd();
        assert_eq!(Date::from_ymd(y, m, d), Some(Date::from_days(days)));
    }
}

#[test]
fn age_counts_full_years_and_leap_birthdays() {
    let leap = Date::from_ymd(2004, 2, 29).unwrap();
    assert_eq!(leap.age_on(Date::from_ymd(2026, 2, 28).unwrap()), 21);
    assert_eq!(leap.age_on(Date::from_ymd(2026, 3, 1).unwrap()), 22);
    let born = Date::from_ymd(2000, 7, 1).unwrap();
    assert_eq!(born.age_on(Date::from_ymd(2026, 6, 30).unwrap()), 25);
    assert_eq!(born.age_on(Date::from_ymd(2026, 7, 1).unwrap()), 26);
}
```

- [ ] **Step 3: Vérifier l'échec**

Run: `cargo test -p ofm-core date`
Expected: échec de compilation (`Date` non défini).

- [ ] **Step 4: Implémenter `Date` dans `crates/ofm-core/src/date.rs`**

Algorithmes `days_from_civil` / `civil_from_days` de Howard Hinnant (calendrier grégorien proleptique), en entiers. `age_on` compare `(mois, jour)` de naissance à `(mois, jour)` de `on` : un né le 29 février prend un an le 1er mars les années non bissextiles.

- [ ] **Step 5: Vérifier le succès et le reste de la chaîne**

Run: `cargo test -p ofm-core && cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings`
Expected: 4 tests passent, aucun avertissement.

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml .github crates/ofm-core
git commit -m "feat(core): workspace, CI et type Date"
```

---

### Task 2: RNG déterministe par sous-système

**Files:**
- Create: `crates/ofm-core/src/rng.rs`
- Modify: `crates/ofm-core/src/lib.rs` (`mod rng; pub use rng::{mix64, Rng, Stream};`)

**Interfaces:**
- Produces :
  - `pub fn mix64(x: u64) -> u64` : finaliseur SplitMix64 (`x ^= x >> 30; x *= 0xBF58_476D_1CE4_E5B9; x ^= x >> 27; x *= 0x94D0_49BB_1331_11EB; x ^ (x >> 31)`, multiplications `wrapping`).
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] #[repr(u64)] pub enum Stream { WorldGen = 1 }` : un flux par sous-système. Les jalons suivants ajoutent leurs variantes avec une valeur explicite, jamais renumérotée.
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct Rng { state: u64 }`
  - `Rng::from_seed(seed: u64) -> Rng` (`const`).
  - `Rng::substream(seed: u64, stream: Stream, key: u64) -> Rng` = `Rng::from_seed(mix64(seed ^ mix64(((stream as u64) << 48) ^ key)))`, avec `debug_assert!(key < 1 << 48)`.
  - `Rng::next_u64(&mut self) -> u64` : `state = state.wrapping_add(0x9E37_79B9_7F4A_7C15)`, renvoie `mix64(state)`.
  - `Rng::below(&mut self, n: u32) -> u32` : uniforme dans `[0, n)`, sans biais ; panique si `n == 0`.
  - `Rng::range(&mut self, lo: i32, hi: i32) -> i32` : uniforme dans `[lo, hi]` ; panique si `lo > hi`.
  - `Rng::pick<'a, T>(&mut self, items: &'a [T]) -> &'a T` : panique si `items` est vide.

- [ ] **Step 1: Écrire les tests**

```rust
#[test]
fn splitmix64_reference_values() {
    let mut r = Rng::from_seed(0);
    assert_eq!(r.next_u64(), 0xe220_a839_7b1d_cdaf);
    assert_eq!(r.next_u64(), 0x6e78_9e6a_a1b9_65f4);
    assert_eq!(r.next_u64(), 0x06c4_5d18_8009_454f);
    assert_eq!(Rng::from_seed(42).next_u64(), 0xbdd7_3226_2feb_6e95);
}

#[test]
fn substreams_are_reproducible_and_distinct() {
    assert_eq!(Rng::substream(42, Stream::WorldGen, 7), Rng::substream(42, Stream::WorldGen, 7));
    let mut firsts: Vec<u64> = (0..10_000).map(|k| Rng::substream(42, Stream::WorldGen, k).next_u64()).collect();
    firsts.sort_unstable();
    firsts.dedup();
    assert_eq!(firsts.len(), 10_000);
    assert_ne!(
        Rng::substream(42, Stream::WorldGen, 0).next_u64(),
        Rng::substream(43, Stream::WorldGen, 0).next_u64()
    );
}

#[test]
fn below_stays_in_bounds_and_is_roughly_uniform() {
    let mut r = Rng::from_seed(1);
    let mut counts = [0u32; 6];
    for _ in 0..60_000 {
        counts[r.below(6) as usize] += 1;
    }
    for c in counts {
        assert!((9_000..=11_000).contains(&c), "{counts:?}");
    }
    assert_eq!(r.below(1), 0);
}

#[test]
fn range_is_inclusive() {
    let mut r = Rng::from_seed(3);
    let v: Vec<i32> = (0..1_000).map(|_| r.range(-2, 2)).collect();
    assert!(v.iter().all(|x| (-2..=2).contains(x)));
    assert!(v.contains(&-2) && v.contains(&2));
    assert_eq!(r.range(5, 5), 5);
}

#[test]
#[should_panic]
fn below_zero_panics() {
    Rng::from_seed(0).below(0);
}
```

- [ ] **Step 2: Vérifier l'échec**

Run: `cargo test -p ofm-core rng`
Expected: échec de compilation (`Rng` non défini).

- [ ] **Step 3: Implémenter `crates/ofm-core/src/rng.rs`**

`below` utilise la méthode de Lemire. Les tests ne peuvent pas prouver l'absence de biais, d'où le code imposé :

```rust
pub fn below(&mut self, n: u32) -> u32 {
    assert!(n > 0, "below(0)");
    let mut m = (self.next_u64() >> 32) * u64::from(n);
    if (m as u32) < n {
        let threshold = n.wrapping_neg() % n;
        while (m as u32) < threshold {
            m = (self.next_u64() >> 32) * u64::from(n);
        }
    }
    (m >> 32) as u32
}
```

`range` calcule l'écart en `i64` et appelle `below`.

- [ ] **Step 4: Vérifier le succès**

Run: `cargo test -p ofm-core`
Expected: 9 tests passent.

- [ ] **Step 5: Commit**

```bash
git add crates/ofm-core
git commit -m "feat(core): RNG SplitMix64 avec un flux par sous-système"
```

---

### Task 3: `GroupIndex`, index clé → valeurs

**Files:**
- Create: `crates/ofm-core/src/group_index.rs`
- Modify: `crates/ofm-core/src/lib.rs` (`mod group_index; pub use group_index::GroupIndex;`)

**Interfaces:**
- Produces :
  - `#[derive(Clone, Debug, Default, PartialEq, Eq)] pub struct GroupIndex<V> { offsets: Vec<u32>, values: Vec<V> }`, stockage contigu de type CSR.
  - `GroupIndex::<V: Copy>::build(key_count: usize, pairs: impl IntoIterator<Item = (usize, V)>) -> GroupIndex<V>` : tri par comptage ; à clé égale, l'ordre d'entrée est conservé ; panique si une clé ≥ `key_count`.
  - `get(&self, key: usize) -> &[V]` : tranche vide si `key >= key_count`.
  - `key_count(&self) -> usize`.
  - `heap_bytes(&self) -> usize` : `offsets.capacity() * 4 + values.capacity() * size_of::<V>()`.

- [ ] **Step 1: Écrire les tests**

```rust
#[test]
fn groups_values_by_key_in_input_order() {
    let idx = GroupIndex::build(4, [(2, 'a'), (0, 'b'), (2, 'c'), (3, 'd'), (2, 'e')]);
    assert_eq!(idx.get(0), &['b']);
    assert_eq!(idx.get(1), &[] as &[char]);
    assert_eq!(idx.get(2), &['a', 'c', 'e']);
    assert_eq!(idx.get(3), &['d']);
    assert_eq!(idx.get(99), &[] as &[char]);
    assert_eq!(idx.key_count(), 4);
}

#[test]
fn empty_index_has_no_groups() {
    let idx = GroupIndex::<u32>::build(0, []);
    assert_eq!(idx.get(0), &[] as &[u32]);
}

#[test]
#[should_panic]
fn key_out_of_range_panics() {
    GroupIndex::build(1, [(1, 0u32)]);
}
```

- [ ] **Step 2: Vérifier l'échec** — Run: `cargo test -p ofm-core group_index` ; Expected: échec de compilation.

- [ ] **Step 3: Implémenter `GroupIndex`** : collecter les paires dans un `Vec`, compter par clé, somme préfixe dans `offsets` (longueur `key_count + 1`), placer les valeurs.

- [ ] **Step 4: Vérifier le succès** — Run: `cargo test -p ofm-core` ; Expected: 12 tests passent.

- [ ] **Step 5: Commit**

```bash
git add crates/ofm-core
git commit -m "feat(core): GroupIndex, index compact clé vers valeurs"
```

---

### Task 4: Modèle de données, table de noms et validation

**Files:**
- Create: `crates/ofm-world/Cargo.toml`, `crates/ofm-world/src/lib.rs`, `crates/ofm-world/src/ids.rs`, `crates/ofm-world/src/model.rs`, `crates/ofm-world/src/names.rs`, `crates/ofm-world/src/world.rs`
- Modify: `docs/SPEC.md` §6.1 (famille Gardien)

**Interfaces:**
- Consumes : `ofm_core::Date`.
- Produces :
  - `ids.rs` : `macro_rules! define_id` générant `#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)] pub struct X(pub u32);` avec `pub const fn index(self) -> usize` et `pub fn from_index(i: usize) -> X` (panique au-delà de `u32::MAX`). Types : `NameId, NationId, CityId, StadiumId, ClubId, TeamId, CompetitionId, PersonId, ContractId`.
  - `model.rs` (structures : `Clone, Debug, PartialEq, Eq, Serialize, Deserialize` ; énumérations : en plus `Copy`) :

```rust
pub struct Nation { pub name: NameId, pub code: [u8; 3], pub name_style: u8 }
pub struct City { pub name: NameId, pub nation: NationId, pub population: u32 }
pub struct Stadium { pub name: NameId, pub city: CityId, pub capacity: u32 }
pub struct Club { pub name: NameId, pub city: CityId, pub stadium: StadiumId, pub reputation: u16, pub colors: [[u8; 3]; 2] }
pub enum TeamKind { Senior, Under19 }
pub struct Team { pub club: ClubId, pub kind: TeamKind, pub league: Option<CompetitionId> }
pub enum CompetitionKind { League }
pub struct Competition { pub name: NameId, pub nation: NationId, pub kind: CompetitionKind, pub tier: u8 }
pub enum Role { Player, Staff, Referee, Official, Journalist, Agent }
pub enum Foot { Right, Left, Both }
pub enum Position { Goalkeeper, CentreBack, FullBack, DefensiveMid, CentralMid, WideMid, AttackingMid, Winger, Striker }
pub enum Attr {
    // technique
    FirstTouch, Passing, Shooting, Dribbling, Heading, Tackling, Marking, SetPieces,
    // mental
    Aggression, Anticipation, Composure, Concentration, Creativity, Decisions, Determination, Leadership, Positioning, Teamwork,
    // physique
    Acceleration, Pace, Stamina, Strength, Jumping, Agility, Balance,
    // gardien
    ShotStopping, Handling, HighBalls, Sweeping,
}
pub struct Person {
    pub first_name: NameId, pub last_name: NameId, pub birth: Date, pub nation: NationId,
    pub role: Role, pub reputation: u16,
    // données de joueur, à zéro pour les autres rôles
    pub foot: Foot, pub height_cm: u8, pub weight_kg: u8,
    pub attrs: [u8; Attr::COUNT], pub positions: [u8; Position::COUNT], pub potential: u8,
}
pub struct Contract { pub person: PersonId, pub team: TeamId, pub start: Date, pub end: Date, pub weekly_wage: u32 }
```

  - `Position::COUNT = 9`, `Position::ALL: [Position; 9]` dans l'ordre de déclaration ; `Attr::COUNT = 29`, `Attr::ALL: [Attr; 29]`, `Attr::GOALKEEPING: [Attr; 4]`.
  - `Person::attr(&self, a: Attr) -> u8`.
  - `Person::best_position(&self) -> Position` : familiarité maximale ; à égalité, la première dans `Position::ALL`.
  - `Person::level(&self) -> u8` : moyenne entière (arrondie vers le bas) des 4 attributs `GOALKEEPING` si `best_position()` est `Goalkeeper`, sinon des 25 autres.
  - `names.rs` : `#[derive(Clone, Debug, Default, PartialEq)] pub struct Names { strings: Vec<String>, lookup: HashMap<String, NameId> }` avec `intern(&mut self, s: &str) -> NameId` (même chaîne ⇒ même id), `get(&self, id: NameId) -> &str`, `len`, `is_empty`, `as_slice(&self) -> &[String]`, `from_strings(strings: Vec<String>) -> Names` (reconstruit `lookup`, la première occurrence gagne), `heap_bytes(&self) -> usize`.
  - `world.rs` :
    - `#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)] pub struct Meta { pub seed: u64, pub today: Date }`
    - `#[derive(Clone, Debug, Default, PartialEq)] pub struct World { pub meta: Meta, pub names: Names, pub nations: Vec<Nation>, pub cities: Vec<City>, pub stadiums: Vec<Stadium>, pub clubs: Vec<Club>, pub teams: Vec<Team>, pub competitions: Vec<Competition>, pub persons: Vec<Person>, pub contracts: Vec<Contract> }`. Le champ privé `index` arrive en Task 5.
    - `#[derive(Debug, PartialEq, Eq)] pub struct IntegrityError { pub table: &'static str, pub row: usize, pub problem: &'static str }`, `Display` en français (`table {table}, ligne {row} : {problem}`) et `std::error::Error`.
    - `World::validate(&self) -> Result<(), IntegrityError>` : renvoie la première incohérence. Contrôles : toute table tient en `u32` ; chaque référence (`NameId`, `NationId`, `CityId`, `StadiumId`, `ClubId`, `TeamId`, `CompetitionId` si `Some`, `PersonId`) pointe dans sa table ; `contract.start <= contract.end` ; réputations ≤ 10 000 ; pour `Role::Player` : chaque attribut et `potential` dans `1..=20`, chaque familiarité ≤ 20, au moins une familiarité > 0.
    - `#[cfg(test)] pub(crate) fn tiny_world() -> World` : 1 nation, 1 ville, 1 stade, 1 club, 1 équipe Senior dans 1 ligue, 2 personnes (un joueur valide, un journaliste aux données de joueur à zéro), 1 contrat du joueur ; valide.
  - `lib.rs` réexporte : `ids::*`, `model::*`, `names::Names`, `world::{IntegrityError, Meta, World}`.

- [ ] **Step 1: Mettre la spec à jour** — `docs/SPEC.md` §6.1 : « trois familles » devient « quatre familles », et ajouter la ligne `- **Gardien** : arrêts réflexes, prise de balle, jeu aérien, sorties.` La spec en oubliait une, alors qu'un gardien en a besoin dès le modèle de données.

- [ ] **Step 2: Écrire les tests**

Dans `names.rs` :

```rust
#[test]
fn intern_deduplicates() {
    let mut n = Names::default();
    let a = n.intern("Valdor");
    assert_eq!(n.intern("Valdor"), a);
    assert_ne!(n.intern("Brem"), a);
    assert_eq!((n.get(a), n.len()), ("Valdor", 2));
}

#[test]
fn from_strings_rebuilds_lookup() {
    let mut n = Names::from_strings(vec!["A".into(), "B".into()]);
    assert_eq!(n.intern("B"), NameId(1));
    assert_eq!(n.len(), 2);
}
```

Dans `model.rs` :

```rust
#[test]
fn best_position_prefers_highest_familiarity_then_list_order() {
    let mut p = sample_player(); // aide de test : Role::Player, attributs à 10, toutes familiarités à 0
    p.positions[Position::Striker as usize] = 18;
    p.positions[Position::Winger as usize] = 18;
    assert_eq!(p.best_position(), Position::Winger);
}

#[test]
fn level_uses_goalkeeping_attributes_for_goalkeepers() {
    let mut p = sample_player();
    p.attrs = [10; Attr::COUNT];
    for a in Attr::GOALKEEPING { p.attrs[a as usize] = 18; }
    p.positions[Position::Striker as usize] = 20;
    assert_eq!(p.level(), 10);
    p.positions[Position::Goalkeeper as usize] = 20;
    assert_eq!(p.level(), 18);
}
```

Dans `world.rs` :

```rust
#[test]
fn tiny_world_is_valid() {
    assert_eq!(tiny_world().validate(), Ok(()));
}

#[test]
fn detects_dangling_reference() {
    let mut w = tiny_world();
    w.contracts[0].team = TeamId(9);
    let e = w.validate().unwrap_err();
    assert_eq!((e.table, e.row), ("contracts", 0));
}

#[test]
fn detects_contract_ending_before_start() {
    let mut w = tiny_world();
    w.contracts[0].end = w.contracts[0].start.add_days(-1);
    assert_eq!(w.validate().unwrap_err().table, "contracts");
}

#[test]
fn detects_player_attribute_out_of_range() {
    for bad in [0, 21] {
        let mut w = tiny_world();
        w.persons[0].attrs[0] = bad;
        let e = w.validate().unwrap_err();
        assert_eq!((e.table, e.row), ("persons", 0));
    }
}

#[test]
fn ignores_player_data_of_other_roles() {
    let w = tiny_world();
    assert_eq!(w.persons[1].role, Role::Journalist);
    assert_eq!(w.persons[1].attrs, [0; Attr::COUNT]);
    assert_eq!(w.validate(), Ok(()));
}
```

- [ ] **Step 3: Vérifier l'échec** — Run: `cargo test -p ofm-world` ; Expected: échec de compilation.

- [ ] **Step 4: Implémenter** `ids.rs`, `model.rs`, `names.rs`, `world.rs` et `lib.rs` selon les interfaces ci-dessus. `crates/ofm-world/Cargo.toml` : package `ofm-world`, dépendances `ofm-core.workspace = true` et `serde.workspace = true`.

- [ ] **Step 5: Vérifier le succès** — Run: `cargo test --workspace` ; Expected: tous les tests passent.

- [ ] **Step 6: Commit**

```bash
git add crates/ofm-world docs/SPEC.md
git commit -m "feat(world): modèle de données, table de noms et validation"
```

---

### Task 5: Index dérivés et requêtes datées

**Files:**
- Modify: `crates/ofm-world/src/world.rs`

**Interfaces:**
- Consumes : `ofm_core::GroupIndex`, les tables de Task 4.
- Produces :
  - Champ privé `index: Indexes`, avec `#[derive(Clone, Debug, Default, PartialEq)] struct Indexes { teams_by_club: GroupIndex<TeamId>, teams_by_league: GroupIndex<TeamId>, contracts_by_team: GroupIndex<ContractId>, contracts_by_person: GroupIndex<ContractId> }`, construits en parcourant les tables dans l'ordre des ids.
  - `World::rebuild_indexes(&mut self)` : panique sur une référence hors bornes. Sur des données non fiables, appeler `validate()` d'abord.
  - `teams_of_club(&self, club: ClubId) -> &[TeamId]`, `teams_in_league(&self, league: CompetitionId) -> &[TeamId]`, `contracts_of_team(&self, team: TeamId) -> &[ContractId]`, `contracts_of_person(&self, person: PersonId) -> &[ContractId]`.
  - `contracts_at(&self, person: PersonId, on: Date) -> impl Iterator<Item = ContractId> + '_` : contrats avec `start <= on <= end`, par id croissant. Répond à « où jouait-il le 12 mars ? » en lisant les seuls contrats de la personne, sans rejouer l'historique.
  - `squad_at(&self, team: TeamId, on: Date) -> impl Iterator<Item = PersonId> + '_`.
  - `approx_heap_bytes(&self) -> usize` : somme de `capacity() * size_of::<T>()` sur chaque table, plus `names.heap_bytes()` et le `heap_bytes()` de chaque index.
  - `tiny_world()` appelle désormais `rebuild_indexes()` avant de rendre le monde.

- [ ] **Step 1: Écrire les tests**

```rust
fn d(y: i32, m: u8, day: u8) -> Date { Date::from_ymd(y, m, day).unwrap() }

#[test]
fn indexes_follow_tables() {
    let w = tiny_world();
    assert_eq!(w.teams_of_club(ClubId(0)), &[TeamId(0)]);
    assert_eq!(w.teams_in_league(CompetitionId(0)), &[TeamId(0)]);
    assert_eq!(w.contracts_of_team(TeamId(0)), &[ContractId(0)]);
    assert_eq!(w.contracts_of_person(PersonId(0)), &[ContractId(0)]);
    assert_eq!(w.contracts_of_person(PersonId(1)), &[] as &[ContractId]);
}

#[test]
fn answers_where_did_he_play_on_a_date() {
    let mut w = tiny_world();
    w.teams.push(Team { club: ClubId(0), kind: TeamKind::Under19, league: None }); // TeamId(1)
    w.contracts[0].start = d(2026, 7, 1);
    w.contracts[0].end = d(2027, 6, 30);
    w.contracts.push(Contract { person: PersonId(0), team: TeamId(1), start: d(2027, 7, 1), end: d(2029, 6, 30), weekly_wage: 1 });
    w.rebuild_indexes();
    let at = |day| w.contracts_at(PersonId(0), day).collect::<Vec<_>>();
    assert_eq!(at(d(2027, 3, 12)), [ContractId(0)]);
    assert_eq!(at(d(2027, 6, 30)), [ContractId(0)]);
    assert_eq!(at(d(2027, 7, 1)), [ContractId(1)]);
    assert_eq!(at(d(2028, 3, 12)), [ContractId(1)]);
    assert!(at(d(2030, 1, 1)).is_empty());
}

#[test]
fn concurrent_contracts_are_all_returned() {
    let mut w = tiny_world();
    w.teams.push(Team { club: ClubId(0), kind: TeamKind::Under19, league: None });
    let c = w.contracts[0].clone();
    w.contracts.push(Contract { team: TeamId(1), ..c });
    w.rebuild_indexes();
    let on = w.contracts[0].start;
    assert_eq!(w.contracts_at(PersonId(0), on).collect::<Vec<_>>(), [ContractId(0), ContractId(1)]);
    assert_eq!(w.squad_at(TeamId(1), on).collect::<Vec<_>>(), [PersonId(0)]);
}

#[test]
fn heap_estimate_covers_tables() {
    let w = tiny_world();
    assert!(w.approx_heap_bytes() >= w.persons.capacity() * std::mem::size_of::<Person>());
}
```

- [ ] **Step 2: Vérifier l'échec** — Run: `cargo test -p ofm-world world` ; Expected: échec de compilation (`contracts_at` non défini).

- [ ] **Step 3: Implémenter** les index et les requêtes selon les interfaces.

- [ ] **Step 4: Vérifier le succès** — Run: `cargo test --workspace` ; Expected: tous les tests passent.

- [ ] **Step 5: Commit**

```bash
git add crates/ofm-world
git commit -m "feat(world): index dérivés et requêtes datées"
```

---

### Task 6: Générateur, partie 1 — nations, villes, clubs, équipes, ligues

**Files:**
- Create: `crates/ofm-world/src/generate/mod.rs`, `crates/ofm-world/src/generate/naming.rs`
- Modify: `crates/ofm-world/src/lib.rs` (`pub mod generate;` et réexports `generate::{generate, GenParams, WorldSize}`)

**Interfaces:**
- Consumes : `Rng`, `Stream::WorldGen`, `Date`, `World` et ses tables, `Names::intern`, `World::rebuild_indexes`.
- Produces :
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum WorldSize { Demo, Standard, Full }`
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct GenParams { pub nations: u32, pub clubs: u32, pub persons: u32, pub start: Date }`
  - `GenParams::preset(size: WorldSize) -> GenParams` : valeurs des Global Constraints, `start` = 2026-07-01.
  - `pub fn clubs_per_nation(clubs: u32, nations: u32) -> Vec<u32>` : partage égal, les `clubs % nations` premières nations reçoivent un club de plus.
  - `pub fn league_sizes(clubs: u32) -> Vec<u32>` : division 1 d'abord ; `ceil(clubs / 20)` divisions de tailles aussi égales que possible, les clubs en surplus allant aux divisions les plus basses.
  - `pub fn generate(params: &GenParams, seed: u64) -> World` : panique avec un message clair si `nations == 0` ou `clubs < nations`. À l'issue de cette tâche, elle produit tout sauf les personnes et les contrats ; elle renseigne `meta = Meta { seed, today: params.start }` et appelle `rebuild_indexes()`.
  - Règles de génération imposées :
    - Chaque nation et chaque club tirent dans leur propre flux, `Rng::substream(seed, Stream::WorldGen, (kind << 32) | index)` avec `kind` 1 pour une nation et 2 pour un club (index global). Modifier un club ne décale pas les autres.
    - Nation : nom unique, `code` = 3 lettres majuscules ASCII uniques, `name_style = index % naming::STYLE_COUNT` (au moins 4 styles de syllabes inventés).
    - Villes : environ 2 villes pour 3 clubs ; chaque ville reçoit d'abord un club, le surplus va aux plus grandes villes (derbys).
    - Un stade par club.
    - Club : nom unique dans sa nation, réputation qui décroît avec la division.
    - Équipes : le club `c` a l'équipe `2c` (`Senior`, dans sa ligue) et `2c + 1` (`Under19`, `league: None`).
    - Une compétition `League` par division et par nation, `tier` à partir de 1, créées nation par nation et division 1 d'abord.
  - `#[cfg(test)] pub(crate) fn small_params() -> GenParams` = `GenParams { nations: 40, clubs: 400, persons: 20_000, ..GenParams::preset(WorldSize::Demo) }`, partagé par les tests de Task 6 et Task 7.
  - `naming.rs` : `pub(crate) const STYLE_COUNT: u8` et `pub(crate) fn make_word(rng: &mut Rng, style: u8, syllables: u32) -> String` (mot capitalisé). En cas de collision, retirer ; après 16 essais, suffixer par un numéro.

- [ ] **Step 1: Écrire les tests** (module de tests de `generate/mod.rs`)

```rust
use super::{small_params as small, *};

#[test]
fn presets_match_spec_volumetry() {
    let p = |s| { let g = GenParams::preset(s); (g.nations, g.clubs, g.persons) };
    assert_eq!(p(WorldSize::Demo), (1, 24, 5_000));
    assert_eq!(p(WorldSize::Standard), (8, 500, 120_000));
    assert_eq!(p(WorldSize::Full), (40, 6_000, 900_000));
    assert_eq!(GenParams::preset(WorldSize::Demo).start, Date::from_ymd(2026, 7, 1).unwrap());
}

#[test]
fn clubs_per_nation_splits_evenly() {
    assert_eq!(clubs_per_nation(500, 8), [63, 63, 63, 63, 62, 62, 62, 62]);
    assert_eq!(clubs_per_nation(24, 1), [24]);
    assert_eq!(clubs_per_nation(6_000, 40), vec![150; 40]);
}

#[test]
fn league_sizes_examples_and_properties() {
    assert_eq!(league_sizes(62), [15, 15, 16, 16]);
    assert_eq!(league_sizes(60), [20, 20, 20]);
    assert_eq!(league_sizes(24), [12, 12]);
    assert_eq!(league_sizes(21), [10, 11]);
    assert_eq!(league_sizes(150), [18, 18, 19, 19, 19, 19, 19, 19]);
    for n in 1..=400 {
        let s = league_sizes(n);
        assert_eq!(s.iter().sum::<u32>(), n);
        assert_eq!(s.len() as u32, n.div_ceil(20));
        assert!(s.windows(2).all(|w| w[0] <= w[1] && w[1] - w[0] <= 1), "{n}: {s:?}");
    }
}

#[test]
fn skeleton_matches_standard_preset() {
    let w = generate(&GenParams::preset(WorldSize::Standard), 42);
    assert_eq!((w.nations.len(), w.clubs.len(), w.teams.len(), w.competitions.len()), (8, 500, 1_000, 32));
    for (i, t) in w.teams.iter().enumerate() {
        assert_eq!(t.club.index(), i / 2);
        assert_eq!(t.league.is_some(), t.kind == TeamKind::Senior);
    }
    for (i, c) in w.competitions.iter().enumerate() {
        let in_nation = clubs_per_nation(500, 8)[c.nation.index()];
        let expected = league_sizes(in_nation)[usize::from(c.tier) - 1];
        assert_eq!(w.teams_in_league(CompetitionId::from_index(i)).len() as u32, expected);
    }
    assert_eq!(w.validate(), Ok(()));
}

#[test]
fn nation_names_are_unique() {
    let w = generate(&small(), 7);
    let mut names: Vec<&str> = w.nations.iter().map(|n| w.names.get(n.name)).collect();
    let mut codes: Vec<[u8; 3]> = w.nations.iter().map(|n| n.code).collect();
    names.sort_unstable(); names.dedup();
    codes.sort_unstable(); codes.dedup();
    assert_eq!((names.len(), codes.len()), (40, 40));
}

#[test]
fn club_names_are_unique_per_nation() {
    let w = generate(&small(), 7);
    let mut seen = std::collections::BTreeSet::new();
    for c in &w.clubs {
        let nation = w.cities[c.city.index()].nation;
        assert!(seen.insert((nation, w.names.get(c.name))), "doublon : {}", w.names.get(c.name));
    }
}

#[test]
fn reputation_decreases_with_tier() {
    let w = generate(&GenParams::preset(WorldSize::Standard), 42);
    for nation in 0..w.nations.len() {
        let avg: Vec<u32> = w.competitions.iter().enumerate()
            .filter(|(_, c)| c.nation.index() == nation)
            .map(|(i, _)| {
                let teams = w.teams_in_league(CompetitionId::from_index(i));
                teams.iter().map(|t| u32::from(w.clubs[w.teams[t.index()].club.index()].reputation)).sum::<u32>() / teams.len() as u32
            })
            .collect();
        assert!(avg.windows(2).all(|p| p[0] > p[1]), "nation {nation}: {avg:?}");
    }
}

#[test]
fn same_seed_same_world() {
    assert_eq!(generate(&small(), 42), generate(&small(), 42));
    assert_ne!(generate(&small(), 42), generate(&small(), 43));
}
```

- [ ] **Step 2: Vérifier l'échec** — Run: `cargo test -p ofm-world generate` ; Expected: échec de compilation.

- [ ] **Step 3: Implémenter** `generate/mod.rs` et `generate/naming.rs` selon les interfaces et les règles de génération. Syllabes, suffixes de clubs, couleurs, populations et capacités sont libres, à condition d'être inventés pour ce projet.

- [ ] **Step 4: Vérifier le succès** — Run: `cargo test --workspace` ; Expected: tous les tests passent.

- [ ] **Step 5: Commit**

```bash
git add crates/ofm-world
git commit -m "feat(world): générateur de nations, clubs, équipes et ligues"
```

---

### Task 7: Générateur, partie 2 — personnes et contrats

**Files:**
- Create: `crates/ofm-world/src/generate/people.rs`
- Modify: `crates/ofm-world/src/generate/mod.rs` (appel depuis `generate`, constantes publiques)

**Interfaces:**
- Consumes : tout ce que produit Task 6, `Person::best_position`, `Person::level`, `Date::age_on`.
- Produces (constantes publiques de `generate`, comptes de joueurs dans l'ordre de `Position::ALL`) :
  - `pub const SENIOR_SHAPE: [u8; Position::COUNT] = [3, 4, 4, 2, 3, 2, 2, 2, 3];` (25 joueurs)
  - `pub const U19_SHAPE: [u8; Position::COUNT] = [2, 3, 3, 1, 2, 2, 1, 2, 2];` (18 joueurs)
  - `pub const STAFF_PER_CLUB: u32 = 4;`
  - `pub const PERSONS_PER_CLUB: u32 = 47;`
  - `generate` panique si `params.persons < params.clubs * PERSONS_PER_CLUB`.
- Règles imposées :
  - Ordre de la table `persons` : club 0 (Senior, U19, staff), club 1, …, puis les personnes hors club. La table `contracts` suit le même ordre. Les personnes d'un club viennent du flux de ce club ; les personnes hors club viennent de flux `kind = 3` par lots de 1 024 (`index` = numéro du lot).
  - Personnes hors club, avec `R = persons − clubs × 47` : arbitres `R × 2 / 100`, journalistes `R × 25 / 1000`, agents `R × 2 / 100`, dirigeants `R × 25 / 1000`, le reste en joueurs libres sans contrat.
  - Âges au jour `start` : Senior 17..=35, U19 15..=18, joueurs libres 17..=36, staff 30..=65, arbitres 25..=50, autres 25..=65.
  - Poste principal de chaque joueur : familiarité 20. Joueurs de champ : attributs de gardien ≤ 5.
  - `potential` compris entre `level()` et 20.
  - Le niveau des joueurs et les salaires baissent avec la division du club.
  - Au moins 70 % des joueurs sous contrat ont la nationalité de leur club, quand le monde a plusieurs nations.
  - Contrats : `start = params.start`, `end` = 30 juin de l'année `start + k`, avec `k` dans 1..=5 (Senior et staff) ou 1..=3 (U19) ; `weekly_wage > 0`. Le staff signe avec l'équipe Senior.
  - Prénoms et noms tirés du style de la nation de la personne, internés dans `Names`.

- [ ] **Step 1: Écrire les tests** (module de tests de `generate/people.rs`)

```rust
use crate::generate::{small_params as small, *};
use crate::*;

#[test]
fn standard_world_has_exact_volumetry() {
    let w = generate(&GenParams::preset(WorldSize::Standard), 42);
    let count = |r| w.persons.iter().filter(|p| p.role == r).count();
    assert_eq!(w.persons.len(), 120_000);
    assert_eq!(count(Role::Player), 109_316);
    assert_eq!(count(Role::Staff), 2_000);
    assert_eq!(count(Role::Referee), 1_930);
    assert_eq!(count(Role::Journalist), 2_412);
    assert_eq!(count(Role::Agent), 1_930);
    assert_eq!(count(Role::Official), 2_412);
    assert_eq!(w.contracts.len(), 23_500);
    assert!(w.names.len() < w.persons.len(), "les noms doivent être internés");
    assert_eq!(w.validate(), Ok(()));
}

#[test]
fn squads_have_the_pinned_shape() {
    let w = generate(&small(), 7);
    for (i, team) in w.teams.iter().enumerate() {
        let start = w.meta.today;
        let mut shape = [0u8; Position::COUNT];
        for p in w.squad_at(TeamId::from_index(i), start) {
            let p = &w.persons[p.index()];
            if p.role == Role::Player { shape[p.best_position() as usize] += 1; }
        }
        let expected = if team.kind == TeamKind::Senior { SENIOR_SHAPE } else { U19_SHAPE };
        assert_eq!(shape, expected, "équipe {i}");
    }
}

#[test]
fn ages_fit_roles() {
    let w = generate(&small(), 7);
    let start = w.meta.today;
    let mut kind_of = vec![None; w.persons.len()];
    for c in &w.contracts { kind_of[c.person.index()] = Some(w.teams[c.team.index()].kind); }
    for (i, p) in w.persons.iter().enumerate() {
        let age = p.birth.age_on(start);
        let ok = match (p.role, kind_of[i]) {
            (Role::Player, Some(TeamKind::Senior)) => (17..=35).contains(&age),
            (Role::Player, Some(TeamKind::Under19)) => (15..=18).contains(&age),
            (Role::Player, None) => (17..=36).contains(&age),
            (Role::Staff, _) => (30..=65).contains(&age),
            (Role::Referee, _) => (25..=50).contains(&age),
            _ => (25..=65).contains(&age),
        };
        assert!(ok, "personne {i} ({:?}) a {age} ans", p.role);
    }
}

#[test]
fn players_are_coherent() {
    let w = generate(&small(), 7);
    for p in w.persons.iter().filter(|p| p.role == Role::Player) {
        assert_eq!(p.positions[p.best_position() as usize], 20);
        assert!((p.level()..=20).contains(&p.potential));
        if p.best_position() != Position::Goalkeeper {
            assert!(Attr::GOALKEEPING.iter().all(|a| p.attr(*a) <= 5));
        }
    }
}

#[test]
fn contracts_run_from_start_to_a_june_30() {
    let w = generate(&small(), 7);
    for c in &w.contracts {
        let (y, m, d) = c.end.ymd();
        let max = if w.teams[c.team.index()].kind == TeamKind::Senior { 5 } else { 3 };
        assert_eq!((c.start, m, d), (w.meta.today, 6, 30));
        assert!((1..=max).contains(&(y - 2026)));
        assert!(c.weekly_wage > 0);
    }
}

#[test]
fn level_wages_and_nationality_follow_the_club() {
    let w = generate(&GenParams::preset(WorldSize::Standard), 42);
    let is_player = |c: &Contract| w.persons[c.person.index()].role == Role::Player;
    let club_nation = |c: &Contract| w.cities[w.clubs[w.teams[c.team.index()].club.index()].city.index()].nation;
    let players = w.contracts.iter().filter(|c| is_player(c)).count();
    let local = w.contracts.iter().filter(|c| is_player(c) && w.persons[c.person.index()].nation == club_nation(c)).count();
    assert!(local * 10 >= players * 7, "{local}/{players}");

    let average = |league: usize| {
        let (mut level, mut wage, mut n) = (0u64, 0u64, 0u64);
        for team in w.teams_in_league(CompetitionId::from_index(league)) {
            for c in w.contracts_of_team(*team).iter().map(|c| &w.contracts[c.index()]).filter(|c| is_player(c)) {
                level += u64::from(w.persons[c.person.index()].level());
                wage += u64::from(c.weekly_wage);
                n += 1;
            }
        }
        (level / n, wage / n)
    };
    for nation in 0..w.nations.len() {
        let mut leagues: Vec<usize> = (0..w.competitions.len()).filter(|&i| w.competitions[i].nation.index() == nation).collect();
        leagues.sort_by_key(|&i| w.competitions[i].tier);
        let (top, bottom) = (average(leagues[0]), average(*leagues.last().unwrap()));
        assert!(top.0 > bottom.0 && top.1 > bottom.1, "nation {nation} : {top:?} contre {bottom:?}");
    }
}
```

- [ ] **Step 2: Vérifier l'échec** — Run: `cargo test -p ofm-world people` ; Expected: les tests échouent (aucune personne générée).

- [ ] **Step 3: Implémenter `generate/people.rs`** selon les règles imposées. Distributions des attributs, tailles, poids, pied fort et barème des salaires sont libres, en entiers.

- [ ] **Step 4: Vérifier le succès** — Run: `cargo test --workspace` ; Expected: tous les tests passent, y compris ceux de Task 6.

- [ ] **Step 5: Commit**

```bash
git add crates/ofm-world
git commit -m "feat(world): génération des personnes et des contrats"
```

---

### Task 8: Sauvegarde sectionnée, versionnée, compressée et vérifiée

**Files:**
- Create: `crates/ofm-world/src/save.rs`, `docs/SAVE-FORMAT.md`
- Modify: `crates/ofm-world/Cargo.toml` (ajouter `postcard`, `lz4_flex`, `crc32fast`, tous `.workspace = true`), `crates/ofm-world/src/lib.rs` (`mod save;` et `pub use save::{from_bytes, load, save, to_bytes, SaveError, FORMAT_VERSION, MAGIC, MAX_SECTION_BYTES};`)

**Interfaces:**
- Consumes : `World`, `World::validate`, `World::rebuild_indexes`, `Names::as_slice`, `Names::from_strings`, `IntegrityError`.
- Produces :
  - `pub const MAGIC: [u8; 8] = *b"OFMSAVE\0";`, `pub const FORMAT_VERSION: u32 = 1;`, `pub const MAX_SECTION_BYTES: usize = 1 << 30;`
  - `pub fn to_bytes(world: &World) -> Vec<u8>` = `write_container(&encode_sections(world))`.
  - `pub fn from_bytes(bytes: &[u8]) -> Result<World, SaveError>`.
  - `pub fn save(world: &World, path: &Path) -> Result<(), SaveError>`.
  - `pub fn load(path: &Path) -> Result<World, SaveError>`.
  - `pub(crate) fn encode_sections(world: &World) -> Vec<([u8; 4], Vec<u8>)>` : octets stockés par section, dans l'ordre `META, NAME, NATN, CITY, STAD, CLUB, TEAM, COMP, PERS, CONT`.
  - `pub(crate) fn write_container(sections: &[([u8; 4], Vec<u8>)]) -> Vec<u8>` : écrit l'en-tête et calcule chaque CRC.
  - `#[derive(Debug)] pub enum SaveError { Io(std::io::Error), NotASave, UnsupportedVersion { found: u32, supported: u32 }, Truncated, Checksum { section: [u8; 4] }, TooLarge { section: [u8; 4] }, Decode { section: [u8; 4] }, MissingSection { section: [u8; 4] }, Integrity(IntegrityError) }`, avec `Display` en français, `std::error::Error` et `From<std::io::Error>`.
- Format (entiers en little-endian) :

```
0   MAGIC (8 octets)
8   FORMAT_VERSION (u32)
12  nombre de sections (u32)
16  sections : tag (4 octets ASCII) | longueur stockée (u32) | crc32 des octets stockés (u32) | octets stockés
octets stockés = lz4_flex::block::compress_prepend_size(postcard::to_allocvec(&table))
```

  `META` contient `Meta` ; `NAME` contient `names.as_slice()` ; chaque autre section contient le `Vec` de sa table.
- Ordre de lecture, chaque étape renvoyant l'erreur indiquée :
  1. Moins de 8 octets ou mauvais `MAGIC` → `NotASave`.
  2. En-tête incomplet ou section qui dépasse la fin → `Truncated`.
  3. `FORMAT_VERSION` différent → `UnsupportedVersion`.
  4. CRC faux → `Checksum`, vérifié **avant** de décompresser.
  5. Taille annoncée par `lz4_flex::block::uncompressed_size` > `MAX_SECTION_BYTES` → `TooLarge`.
  6. Échec de décompression ou de `postcard::from_bytes`, ou tag connu en double → `Decode`.
  7. Tag inconnu : ignoré. Tag connu absent → `MissingSection`.
  8. Monde assemblé sur un `World::default()` → `validate()` (→ `Integrity`) → `rebuild_indexes()`.
  Les octets en trop après la dernière section sont ignorés.
- `save` écrit dans `<path>.tmp` (même dossier), appelle `sync_all`, puis `fs::rename` sur `path`. En cas d'erreur, il supprime le `.tmp` s'il existe, sans toucher à l'ancien fichier.

- [ ] **Step 1: Écrire les tests** (module de tests de `save.rs`)

```rust
fn demo() -> World { crate::generate(&crate::GenParams::preset(crate::WorldSize::Demo), 7) }

fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("ofm-test-{}-{name}.ofm", std::process::id()))
}

fn section_payload_offset(bytes: &[u8], tag: [u8; 4]) -> usize {
    let mut at = 16;
    loop {
        let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        if bytes[at..at + 4] == tag { return at + 12; }
        at += 12 + len;
    }
}

#[test]
fn roundtrip_preserves_world() {
    let w = demo();
    assert_eq!(from_bytes(&to_bytes(&w)).unwrap(), w);
}

#[test]
fn bytes_are_deterministic() {
    assert_eq!(to_bytes(&demo()), to_bytes(&demo()));
}

#[test]
fn rejects_foreign_file() {
    for bytes in [&b""[..], b"OFMSA", b"PK\x03\x04 not a save at all"] {
        assert!(matches!(from_bytes(bytes), Err(SaveError::NotASave)));
    }
}

#[test]
fn rejects_newer_version() {
    let mut b = to_bytes(&demo());
    b[8..12].copy_from_slice(&2u32.to_le_bytes());
    assert!(matches!(from_bytes(&b), Err(SaveError::UnsupportedVersion { found: 2, supported: 1 })));
}

#[test]
fn detects_flipped_byte() {
    let mut b = to_bytes(&demo());
    let at = section_payload_offset(&b, *b"PERS") + 10;
    b[at] ^= 0xFF;
    assert!(matches!(from_bytes(&b), Err(SaveError::Checksum { section }) if section == *b"PERS"));
}

#[test]
fn rejects_truncated_input_without_panicking() {
    let b = to_bytes(&demo());
    let lengths = (0..64).chain((1..=200).map(|i| i * (b.len() - 1) / 200));
    for len in lengths {
        assert!(from_bytes(&b[..len]).is_err(), "longueur {len}");
    }
}

#[test]
fn rejects_dangling_reference() {
    let mut w = crate::world::tiny_world();
    w.contracts[0].team = TeamId(999);
    assert!(matches!(from_bytes(&to_bytes(&w)), Err(SaveError::Integrity(e)) if e.table == "contracts"));
}

#[test]
fn rejects_oversized_section() {
    let mut sections = encode_sections(&demo());
    sections[2].1 = vec![0xFF, 0xFF, 0xFF, 0x7F, 0, 0, 0, 0];
    let tag = sections[2].0;
    assert!(matches!(from_bytes(&write_container(&sections)), Err(SaveError::TooLarge { section }) if section == tag));
}

#[test]
fn missing_section_is_reported() {
    let sections: Vec<_> = encode_sections(&demo()).into_iter().filter(|(t, _)| t != b"CLUB").collect();
    assert!(matches!(from_bytes(&write_container(&sections)), Err(SaveError::MissingSection { section }) if section == *b"CLUB"));
}

#[test]
fn unknown_section_is_ignored() {
    let w = demo();
    let mut sections = encode_sections(&w);
    sections.push((*b"XTRA", lz4_flex::block::compress_prepend_size(b"plus tard")));
    assert_eq!(from_bytes(&write_container(&sections)).unwrap(), w);
}

#[test]
fn save_replaces_previous_file() {
    let path = temp_path("replace");
    let a = crate::world::tiny_world();
    let b = demo();
    save(&a, &path).unwrap();
    save(&b, &path).unwrap();
    assert_eq!(load(&path).unwrap(), b);
    assert!(!path.with_extension("ofm.tmp").exists());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn failed_save_keeps_previous_file() {
    let path = temp_path("keep");
    let a = crate::world::tiny_world();
    save(&a, &path).unwrap();
    let tmp = path.with_extension("ofm.tmp");
    std::fs::create_dir_all(&tmp).unwrap(); // un dossier à la place du .tmp fait échouer l'écriture
    assert!(matches!(save(&demo(), &path), Err(SaveError::Io(_))));
    assert_eq!(load(&path).unwrap(), a);
    std::fs::remove_dir(&tmp).unwrap();
    std::fs::remove_file(&path).unwrap();
}
```

- [ ] **Step 2: Vérifier l'échec** — Run: `cargo test -p ofm-world save` ; Expected: échec de compilation.

- [ ] **Step 3: Implémenter `save.rs`** selon le format et l'ordre de lecture ci-dessus.

- [ ] **Step 4: Écrire `docs/SAVE-FORMAT.md`** : la disposition binaire, la liste des sections et leur contenu, l'ordre de lecture et ses erreurs, la règle des tags inconnus, la politique de version (pas de migration avant la première version publique).

- [ ] **Step 5: Vérifier le succès** — Run: `cargo test --workspace` ; Expected: tous les tests passent.

- [ ] **Step 6: Commit**

```bash
git add crates/ofm-world docs/SAVE-FORMAT.md
git commit -m "feat(world): sauvegarde sectionnée, compressée et vérifiée"
```

---

### Task 9: Critère de sortie du jalon 0 et budgets en CI

**Files:**
- Create: `crates/ofm-world/tests/milestone0.rs`

**Interfaces:**
- Consumes : `generate`, `GenParams::preset`, `WorldSize`, `save`, `load`, `to_bytes`, `World::approx_heap_bytes`, `crc32fast::hash`.

- [ ] **Step 1: Écrire les tests**

```rust
use ofm_world::{generate, load, save, to_bytes, GenParams, WorldSize};
use std::time::{Duration, Instant};

const MB: usize = 1024 * 1024;
// Empreinte du monde Demo, graine 42. Elle doit être identique sous Linux et Windows.
// Si un changement voulu du générateur ou du format la modifie, la mettre à jour dans le même commit.
const DEMO_FINGERPRINT: u32 = 0;

fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("ofm-m0-{}-{name}.ofm", std::process::id()))
}

#[test]
fn standard_world_saves_and_loads() {
    let world = generate(&GenParams::preset(WorldSize::Standard), 42);
    assert_eq!((world.nations.len(), world.clubs.len(), world.persons.len()), (8, 500, 120_000));
    let path = temp_path("standard");
    save(&world, &path).unwrap();
    assert_eq!(load(&path).unwrap(), world);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn demo_world_is_identical_on_every_platform() {
    let bytes = to_bytes(&generate(&GenParams::preset(WorldSize::Demo), 42));
    assert_eq!(crc32fast::hash(&bytes), DEMO_FINGERPRINT);
}

fn check_budgets(size: WorldSize, max_save: Duration, max_load: Duration, max_heap: usize, max_file: Option<usize>) {
    let world = generate(&GenParams::preset(size), 42);
    let path = temp_path(&format!("{size:?}"));
    let t = Instant::now();
    save(&world, &path).unwrap();
    let saved = t.elapsed();
    let file = std::fs::metadata(&path).unwrap().len() as usize;
    let t = Instant::now();
    let loaded = load(&path).unwrap();
    let loaded_in = t.elapsed();
    std::fs::remove_file(&path).unwrap();
    eprintln!("{size:?} : sauvegarde {saved:?}, chargement {loaded_in:?}, fichier {} Mo, mémoire ~{} Mo",
        file / MB, loaded.approx_heap_bytes() / MB);
    assert!(saved < max_save, "sauvegarde {saved:?}");
    assert!(loaded_in < max_load, "chargement {loaded_in:?}");
    assert!(loaded.approx_heap_bytes() < max_heap);
    if let Some(max) = max_file { assert!(file < max, "fichier {} Mo", file / MB); }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "budget mesuré en --release")]
fn standard_world_meets_budgets() {
    check_budgets(WorldSize::Standard, Duration::from_secs(2), Duration::from_secs(2), 800 * MB, Some(50 * MB));
}

#[test]
#[cfg_attr(debug_assertions, ignore = "budget mesuré en --release")]
fn full_world_meets_budgets() {
    check_budgets(WorldSize::Full, Duration::from_secs(2), Duration::from_secs(10), 3 * 1024 * MB, None);
}
```

- [ ] **Step 2: Lancer et relever l'empreinte**

Run: `cargo test -p ofm-world --test milestone0`
Expected: `demo_world_is_identical_on_every_platform` échoue et affiche la valeur réelle (`left`). Les deux tests de budget sont ignorés en debug.

- [ ] **Step 3: Coller cette valeur dans `DEMO_FINGERPRINT`**

- [ ] **Step 4: Vérifier en debug puis en release**

Run: `cargo test -p ofm-world --test milestone0 && cargo test -p ofm-world --test milestone0 --release -- --nocapture`
Expected: tout passe ; la sortie release affiche les temps mesurés pour Standard et Complet.

- [ ] **Step 5: Commit**

```bash
git add crates/ofm-world/tests
git commit -m "test(world): critère de sortie du jalon 0 et budgets en CI"
```

La CI (Ubuntu + Windows) prouve au premier push que l'empreinte est identique sur les deux systèmes.

---

### Task 10: CLI `ofm` et mise à jour de CLAUDE.md

**Files:**
- Create: `crates/ofm-cli/Cargo.toml`, `crates/ofm-cli/src/main.rs`
- Modify: `CLAUDE.md` (sections « Projet », « Architecture visée », « Commandes »)

**Interfaces:**
- Consumes : `generate`, `GenParams::preset`, `WorldSize`, `save`, `load`, `SaveError`, `World`, `Date::ymd`.
- Produces :
  - `crates/ofm-cli/Cargo.toml` : package `ofm-cli`, `[[bin]] name = "ofm"`, dépendances `ofm-core` et `ofm-world` (workspace).
  - `#[derive(Debug, PartialEq, Eq)] enum Command { New { path: PathBuf, size: WorldSize, seed: Option<u64> }, Info { path: PathBuf } }`
  - `fn parse(args: &[String]) -> Result<Command, String>` : `args` sans le nom du programme ; `Err` contient un message en français.
  - `fn main() -> ExitCode` : 0 si succès ; 1 pour une erreur d'exécution (`erreur : {e}` sur stderr) ; 2 pour une erreur d'usage (message puis usage sur stderr).
- Usage :

```
ofm nouveau <fichier> [--taille demo|standard|complet] [--graine <entier>]
ofm info <fichier>
```

  - `nouveau` : taille par défaut `standard` ; sans `--graine`, graine tirée de l'horloge système puis affichée. Affiche la graine, les nombres de nations, clubs et personnes, le temps de génération, la taille du fichier et le temps de sauvegarde.
  - `info` : charge le fichier (donc le valide) et affiche la graine, la date du monde (`AAAA-MM-JJ`), le nombre de lignes de chaque table et le temps de chargement.

- [ ] **Step 1: Écrire les tests** (module de tests de `main.rs`)

```rust
fn args(s: &str) -> Vec<String> { s.split_whitespace().map(String::from).collect() }

#[test]
fn parses_new_with_options() {
    assert_eq!(
        parse(&args("nouveau monde.ofm --taille demo --graine 42")),
        Ok(Command::New { path: "monde.ofm".into(), size: WorldSize::Demo, seed: Some(42) })
    );
}

#[test]
fn new_defaults_to_standard_without_seed() {
    assert_eq!(parse(&args("nouveau m.ofm")), Ok(Command::New { path: "m.ofm".into(), size: WorldSize::Standard, seed: None }));
}

#[test]
fn parses_info() {
    assert_eq!(parse(&args("info m.ofm")), Ok(Command::Info { path: "m.ofm".into() }));
}

#[test]
fn rejects_bad_input() {
    for bad in ["", "nouveau", "info", "simuler", "nouveau m.ofm --taille geante",
                "nouveau m.ofm --graine abc", "nouveau m.ofm --graine", "nouveau m.ofm --inconnu 1"] {
        assert!(parse(&args(bad)).is_err(), "{bad:?}");
    }
}
```

- [ ] **Step 2: Vérifier l'échec** — Run: `cargo test -p ofm-cli` ; Expected: échec de compilation.

- [ ] **Step 3: Implémenter `main.rs`** : analyse manuelle des arguments, sans dépendance.

- [ ] **Step 4: Vérifier les tests et l'essai réel**

Run: `cargo test -p ofm-cli && cargo run --release -p ofm-cli -- nouveau target/demo.ofm --taille demo --graine 42 && cargo run --release -p ofm-cli -- info target/demo.ofm`
Expected: tests verts ; `nouveau` affiche `graine 42` et `24 clubs` ; `info` affiche `2026-07-01`, `24` clubs et `5000` personnes.

- [ ] **Step 5: Mettre `CLAUDE.md` à jour**
  - « Projet » : `**État : jalon 0 terminé** (modèle de données, générateur, sauvegarde). Prochain : jalon 1 (SPEC §22).`
  - « Architecture visée » : marquer `ofm-core`, `ofm-world`, `ofm-cli` comme existants ; `ofm-rules`, `ofm-sim`, `ofm-match` restent à venir.
  - « Commandes », bloc remplacé par :

```sh
cargo build --workspace
cargo test --workspace                       # debug : les budgets de perf sont ignorés
cargo test --workspace --release             # release : budgets de perf inclus (comme la CI)
cargo test -p ofm-world <filtre>             # un seul test ou un module
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo run --release -p ofm-cli -- nouveau monde.ofm --taille standard --graine 42
cargo run --release -p ofm-cli -- info monde.ofm
```

- [ ] **Step 6: Vérification complète**

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo test --workspace --release`
Expected: tout passe.

- [ ] **Step 7: Commit**

```bash
git add crates/ofm-cli CLAUDE.md
git commit -m "feat(cli): commandes nouveau et info, fin du jalon 0"
```

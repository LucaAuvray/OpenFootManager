# Jalon 18 : troisième championnat réel, plan

> **Exécution :** dans cette session, tâche par tâche, test d'abord (superpowers:executing-plans), relecture finale par l'auteur.

**But :** décrire par des règles une division à plusieurs groupes et des équipes réserves, puis y jouer une saison réelle.

**Conception :** `docs/superpowers/specs/2027-01-01-jalon-18-troisieme-championnat-reel-design.md`

## Contraintes

- Aucun nom réel de club, de joueur ou de championnat dans le dépôt, tests compris. Rien n'est lu hors du dépôt pour écrire le moteur.
- Sans les nouvelles clés, résultat sportif identique ; les empreintes de la démo ne changent qu'avec le format de sauvegarde.
- Clés en anglais, messages en français. `FORMAT_VERSION` = 22.

## À surveiller à la relecture

1. Club parent relégué dans la division de sa réserve, alors que celle-ci est déjà classée, montée, ou en barrage.
2. Réserve et parent ensemble dans la dernière division ; parent qui remonte.
3. Un club qui change de groupe ne change pas de division : salaires, droits et textes de montée ne bougent pas.
4. Une région trop pleine : groupes toujours de la même taille, même tirage au rechargement.
5. Deux groupes qui finissent des jours différents, match d'appui compris : le barrage attend les deux.
6. Clubs de la supercoupe tous en première division, ou vainqueur de coupe venu d'une autre.

## Tâches

### 1. Règles (`ofm-rules`)
- `rules.rs` : `NationProfile { groups: Vec<u8> }`, `NationProfile::groups(tier) -> u32`, `NationProfile::playoff_winners(b: usize) -> Result<u32, String>` (tours valides et équilibre),
  `Tie::ExtraTimeThenBetterRanked`, `CupRules { supercup_round: Option<u8>, seeded_until: Option<u8> }`.
- `format.rs` : `check_nation` par groupe ; `draw_unequal(ranked: &[(u16, u32)], rng) -> Vec<(u32, u32)>`.
- Tests : équilibre avec un et deux groupes, division impaire refusée, zones par groupe, gros contre petits.

### 2. Match (`ofm-match`) : le nouveau départage, avec prolongation et sans tirs au but.

### 3. Monde (`ofm-world`)
- `Club { region: u8, parent: Option<ClubId> }`, `World::parent_of(team) -> Option<ClubId>`, `World::tiers` par rang, `World::open_season` qui répartit les groupes et écarte les réserves de la coupe ;
  `ClubContent { group, reserve_of }` ; noms « …, groupe 1 » ; validation ; format 22.
- Tests : répartition par région et trop-plein, parent résolu, sauvegarde relue.

### 4. Saison (`ofm-sim`)
- `plan.rs` : `division_sizes(w, season)`, `check_entrants` avec réserves et clubs de la supercoupe ; `check_feasibility(.., reserves)`.
- `league.rs` : places de montée et sièges au suivant, relégation forcée, entrées du barrage de tous les groupes.
- `knockout.rs` : plusieurs vainqueurs, tableau gardé, entrée et tirage de la coupe.
- `season.rs` : plusieurs montées, échange d'une réserve rattrapée par son club. `generation.rs` : par rang.

### 5. Contenus et vues (`ofm-content`, `ofm-view`, `ofm-app`, `ofm-cli`)
- Colonnes `group` et `reserve_of`, contrôles ; atelier ; textes de départage et de tour.

### 6. Critère de sortie dans le dépôt : `crates/ofm-sim/tests/milestone18.rs`, `crates/ofm-content/tests/milestone18.rs`.

### 7. Documentation : SPEC §5.5, §10.1, §22, CONTENT-FORMAT, SAVE-FORMAT, SYSTEMS, README, CLAUDE.

### 8. Contenu réel, hors du dépôt : relevé, `clubs.csv`, règles, calendrier, saisons simulées, captures.

# Jalon 3 : marché et finances, plan d'exécution

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** les clubs gagnent, dépensent, engagent, prolongent, prêtent et vendent tout seuls, sans incohérence.

**Architecture:** règles et courbes dans `data/` (`ofm-rules`), tables datées dans `ofm-world`, décisions dans
`ofm-sim` (`finance/`, `market/`, `people.rs`). Réflexion des clubs en parallèle sur le monde du matin,
application une par une dans un ordre fixe.

**Spec:** `docs/superpowers/specs/2026-12-28-jalon-3-marche-finances-design.md`

## Global Constraints

- Entiers partout (i64 pour l'argent) ; aucun flottant dans le marché ni les finances ; aucun `HashMap` itéré.
- Code et clés TOML en anglais, erreurs et CLI en français, valeurs d'équilibrage dans `data/`.
- Trésorerie = ouverture + somme des postes, à l'unité près, après chaque opération.
- L'agenda dérivé des tables égale l'agenda vivant après chaque jour (`Simulation::new(w.clone()).agenda`).
- Budgets : journée < 1 s, sauvegarde < 2 s et < 50 Mo après dix saisons du monde complet.
- `with_drawn_scores` (tests de calendrier) : ni marché ni finances, contrats prolongés d'office.
- Commit par tâche après `gate.sh` (fmt, clippy, tests release).

## Review Focus

1. Rechargement en pleine fenêtre, entre un accord et sa date d'effet : même suite.
2. Joueur prêté dont le contrat d'origine finit, ou dont le club propriétaire est relégué.
3. Monde sans joueurs libres (47 personnes par club) : les effectifs ne se vident pas.
4. Club en découvert et interdit de recruter : garde une équipe complète, saison après saison.
5. Nations sur l'année civile : fenêtre ouverte à l'étranger quand elle est fermée chez le vendeur.

## Tâches

### 1. Place dans la sauvegarde
`columns.rs` : attributs écrits en écart à la moyenne du joueur ; `PSEA` : `person` et `team` en écart à la
ligne précédente. Test : aller-retour identique, attributs extrêmes (1, 20, zéro pour les non-joueurs) ;
`ten_seasons_of_the_full_world_fit_the_file_budget` imprime le gain.

### 2. Règles en données
`ofm-rules/src/economy.rs` : `Curve` (`at(tenths: i32) -> i64`, interpolation entière, une valeur par niveau
de 0 à 20), `Market`, `Finance`, `Registration`, `Control`, `PrizeRules`. `CalendarModel::transfer_windows:
[Window { open, close }; 2]`. `NationProfile::registration()` et `control()` héritent de `defaults.toml`.
Tests : interpolation aux bornes et au milieu ; fenêtre de plus de 12 ou 4 semaines refusée ; courbe
décroissante refusée ; les données livrées passent.

### 3. Tables du monde (format 7)
Types du §4 de la conception ; `World::add_contract`, `end_contract(id, on)`, `loan_of(person, on)`,
`club_contract_at(person, on)`, `clauses_of(contract)`, `account(club)`, `book(club, Line, i64)`.
Index des contrats en `Vec<Vec<_>>`. `squad_at` : prêtés sortis exclus, prêtés entrants inclus.
Tests : prêt vu des deux clubs ; `book` tient l'égalité trésorerie/postes et `validate` la vérifie ;
aller-retour de sauvegarde avec chaque table remplie ; prêt sans contrat d'origine refusé.

### 4. Mondes générés
`division_level(world, nation, tier, tiers)` partagé par le générateur et les finances ; salaires d'un club =
courbe × échelle, somme égale à 95 % du budget ; trésorerie d'ouverture ; premier compte par club.
Tests : masse salariale / budget entre 90 et 100 % pour chaque club ; revenu de D1 du 1er pays dans la cible
du §2 (120 à 405 M€ en moyenne des cinq premiers), décroissant avec le rang et la division.

### 5. Finances
`finance/mod.rs` : `Due::Payday` (dernier jour du mois), `payroll` au jour près, versements, intérêts,
échéances ; `gate` à chaque match à domicile ; `finance/season.rs` : clôture (classement, coupe, apport, aide
de relégation) et ouverture (contrats commerciaux, droits, budgets) ; `finance/prizes.rs` : coupes
continentales. Tests : salaire d'un contrat commencé en cours de mois ; part de salaire d'un prêté ; somme
des droits versés = enveloppe ; une saison entière, égalité trésorerie/postes ; primes d'une phase de ligue.

### 6. Contrats et générations
`market/player.rs` : `answer(world, person, &Terms) -> Answer { parts: [i32; 4], total }` ; `market/renew.rs` ;
`generation.rs` : promotion, arrivées, retraites, clauses de division. `Due::ContractEnd` ne prolonge plus que
le staff. Tests : refus pour chaque raison (salaire, temps de jeu, niveau, attaches) ; durée légale d'un
mineur ; un joueur ambitieux refuse de prolonger ; centre de formation rempli ; aucun retraité sous contrat.

### 7. Marché
`market/scouting.rs` (index), `market/squad.rs` (situation, besoins), `market/deal.rs` (vendeur, clauses,
solidarité, échéances), `market/mod.rs` (journée : réflexion parallèle, application). Tests : clause payée non
refusable ; vendeur sans remplaçant ; surplus prêté ; option et obligation d'achat ; pourcentage à la
revente ; deux clubs, un joueur ; hors fenêtre, seul un joueur libre arrive ; accord à six mois ; club trop
nombreux ramené à la limite ; nombre de fils sans effet ; rechargement en pleine fenêtre.

### 8. Contrôle financier
`finance/control.rs` : bilan de trois saisons, coût de l'effectif, échelle des sanctions ; retrait de points
dans `league_ranking`. Tests : échelle complète sur quatre saisons de pertes ; interdiction de recruter
respectée ; points retirés au classement et au palmarès ; club sain jamais sanctionné.

### 9. Commandes et documents
`ofm transferts`, `ofm finances`, `ofm effectif` ; SPEC §8, §9, §18 ; SAVE-FORMAT ; CLAUDE.md. Tests de
sortie comme pour `joueurs`.

### 10. Critère de sortie et calibration
`crates/ofm-sim/tests/milestone3.rs` : propriétés du §8 de la conception, trois graines, trois saisons du
monde standard ; cibles de réalisme ; budgets. Puis relecture finale, une passe de correction.

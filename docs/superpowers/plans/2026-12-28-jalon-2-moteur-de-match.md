# Jalon 2 : moteur de match — plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** chaque match du monde est joué par un moteur spatial headless, reproductible et expliqué.

**Architecture:** voir la conception §4. `ofm-match` est pur ; `ofm-sim` choisit les équipes, lance les
matchs d'un jour en lots et applique les résultats.

**Tech Stack:** Rust stable, aucune dépendance nouvelle.

**Spec:** `docs/superpowers/specs/2026-12-28-jalon-2-moteur-de-match-design.md`

## Global Constraints

- Valeurs d'équilibrage dans `data/`, entières ; code et clés TOML en anglais, textes en français.
- `f32` : `+ - * /`, comparaisons, `sqrt` seulement. Pas de `HashMap`. Zéro allocation en match.
- Match < 1,5 ms ; journée < 1 s ; sauvegarde du monde standard après une saison < 50 Mo.
- Charte clean-room : rien hors du dépôt.

## Review Focus

- Équipe à court de joueurs (blessés, suspendus) : elle joue avec ses moins de 19 ans, jamais de panique.
- Gardien exclu ou blessé, banc vide : un joueur de champ garde les buts.
- Match retour et prolongation : le score cumulé décide, jamais une prolongation inutile.
- Rechargement en cours de saison : suspensions, condition et feuilles donnent la même suite.
- Règles modifiées par la communauté : une valeur absurde est refusée au chargement avec sa clé.

## Tâches

- [x] **1. Règles** (`ofm-rules/src/{match_rules,tactics}.rs`, `data/match.toml`, `data/tactics.toml`,
  `defaults.toml`, profils, confédération). `MatchRules`, `Tactics { formations, roles }`,
  `Squad { bench, substitutions, windows, extra_time_substitutions }`, `Discipline { first, step,
  second_yellow, red }`. Tests : chargement, héritage, refus de chaque valeur absurde avec sa clé.
- [x] **2. Entrées et trace** (`ofm-match/src/{input,trace}.rs`). `MatchInput`, `Event` ≤ 16 octets,
  `Trace`. Tests : taille, empreinte.
- [x] **3. Moteur** (`ofm-match/src/{engine,movement,decide,duel,restart,shot,bench,shootout}.rs`).
  `Engine::new()`, `Engine::play(&mut self, &MatchInput, &MatchRules) -> &Trace`. Tests :
  déterminisme, invariants de trace (score = buts tracés, 11 joueurs au plus, exclus et remplacés
  n'agissent plus, changements dans les limites), infériorité, gardien sans remplaçant, moins de
  sept, prolongation et tirs au but, zéro allocation.
- [x] **4. Rapport** (`ofm-match/src/{report,rating,explain}.rs`). `Report::new(&MatchInput, &Trace,
  &MatchRules)`. Tests : totaux = trace, composantes = note, buts racontés.
- [x] **5. Calibrage du moteur** (`ofm-match/tests/calibration.rs`) : cibles §10, effet de chaque
  consigne et de chaque famille d'attributs, empreinte figée.
- [x] **6. Monde** (`ofm-world/src/matches.rs`, `save.rs`, `world.rs`) : tables §8, validation,
  `FORMAT_VERSION = 5`, `docs/SAVE-FORMAT.md`. Tests : aller-retour, corruption refusée.
- [x] **7. Simulation** (`ofm-sim/src/{selection,matchday,referees}.rs`, `result.rs` retiré) : onze,
  consignes, lots, application, suspensions, condition, blessures, `with_drawn_scores`. Tests :
  Review Focus, même monde quel que soit le nombre de fils.
- [x] **8. CLI** : `match`, `joueurs`, `calendrier` renvoie vers `match`. Tests de rendu.
- [x] **9. Calibrage du monde** : `calibration_targets_hold`, surprises de coupe, niveau des nations,
  budgets ; empreintes ; durée de la CI.
- [x] **10. Critère de sortie** (`ofm-sim/tests/milestone2.rs`), documents (CLAUDE.md, SPEC, SYSTEMS,
  SAVE-FORMAT, conception), relecture finale par un relecteur neuf, corrections.

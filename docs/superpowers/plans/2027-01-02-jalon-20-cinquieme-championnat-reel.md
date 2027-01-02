# Jalon 20 : plan

> Exécution dans la session, tâche par tâche, test d'abord (superpowers:executing-plans).

**But :** jouer un cinquième championnat réel, avec ses équipes réserves, sa coupe à deux chapeaux et ses barrages.
**Conception :** `docs/superpowers/specs/2027-01-02-jalon-20-cinquieme-championnat-reel-design.md`

## Contraintes

- Aucun nom réel de club, joueur, compétition ou pays dans le dépôt, tests et messages de commit compris.
- Toute clé nouvelle est facultative : sans elle, les résultats d'une graine ne changent pas.
- Code et clés en anglais ; erreurs, documents et commentaires des fichiers de règles en français.
- `FORMAT_VERSION` passe de 23 à 24.

## Tâches

1. **Règles** (`ofm-rules`) : `Criterion::HeadToHeadAwayGoals` ; `CupPots { best: u8, divisions: u8 }` dans
   `CupRules::pots`, refusé avec `bracket`, `division`, `seeded_until`, `regional_until`, `continental_round`,
   `supercup_round` et `lower_tier_home` ; `SupercupRules::at_challenger` ; `PlayoffRound::better_ranked_opens` (deux
   manches) ; `NationProfile::reserves_from: Option<u8>` (2 au moins) ; `Registration::reserves: Option<ReserveAge { free_age, over }>` ;
   `format::draw_pots(best, others, rng)`. Tests dans `rules.rs`, `ranking.rs`, `format.rs`.
2. **Simulation, règles de saison** (`ofm-sim`, `ofm-world`) : numéros des chapeaux à l'ouverture (`plan.rs`, `knockout.rs`),
   tirages et terrains, supercoupe, ordre des manches, réserves qui ne montent pas (`league.rs`, `plan.rs`), version 24.
   `tests/milestone20.rs` et `tests/two-pots/{profile,calendar}.toml`.
3. **Simulation, effectif des réserves** : `market/squad.rs` (places), `renew.rs`, `deal.rs` (durée des contrats),
   générateur (âges). Même test d'intégration, tests d'unité dans `market/tests.rs`.
4. **Contenu et vues** : `cup_rank` avec des chapeaux, `reserve_of` trop haut refusé, texte du critère ;
   `ofm-content/tests/milestone20.rs`.
5. **Relevé** : `german_wiki` (`survey.rs`, `fetch.rs`, `people.rs`, `lib.rs`), `tests/gather.rs`.
6. **Documents** : `CONTENT-FORMAT`, `SPEC`, `SYSTEMS`, `SAVE-FORMAT`, `CLAUDE.md`.
7. **Hors du dépôt** : contenu du pays, relevé, vérifications sur plusieurs saisons et graines.

## À regarder de près

- Un chapeau qui se vide au deuxième tour, ou plus grand que l'autre de plus du double.
- Une réserve première de sa division, ou dans les sièges d'un barrage.
- Une réserve dont quatre joueurs deviennent trop âgés le même été.
- Un prêt du club à sa réserve d'un joueur trop âgé.
- La supercoupe quand le champion a aussi gagné la coupe.

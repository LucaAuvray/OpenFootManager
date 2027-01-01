# Jalon 19 : plan

> Exécution dans la session, tâche par tâche, test d'abord (superpowers:executing-plans).

**But :** jouer un quatrième championnat réel, avec ses barrages, sa coupe à tableau fixe et ses trois calendriers.
**Conception :** `docs/superpowers/specs/2027-01-01-jalon-19-quatrieme-championnat-reel-design.md`

## Contraintes

- Aucun nom réel de club, joueur, compétition ou pays dans le dépôt, tests et messages de commit compris.
- Toute clé nouvelle est facultative : sans elle, les empreintes de `crates/ofm-sim/tests` ne changent pas.
- Code et clés en anglais ; erreurs, documents et commentaires des fichiers de règles en français.
- `FORMAT_VERSION` passe de 22 à 23.

## Tâches

1. **Règles** (`ofm-rules`) : `Pairing`, `PlayoffRound::{pairing, league_cup_seat}`, `Boundary::{playoff_settled_by, playout,
   playout_settled_by}`, `Tie::BetterRankedUnlessLevel`, `LevelOnPoints`, `CupRules::{division, two_legged_final,
   regional_until, bracket}`, `SupercupRules::cup_finalist`, `CalendarModel::{lower: Vec, playout_dates}`, leurs refus.
   Tests dans `rules.rs`, `format.rs`, `calendar.rs`, `schedule.rs`.
2. **Monde** (`ofm-world`) : `CompetitionKind::Playout`, éditions et bilans inventés, adversaire de la supercoupe,
   `ClubContent::cup_rank`, version 23.
3. **Simulation** (`ofm-sim`) : égalité de points (`league.rs`), barrages réglés, de maintien, entre groupes et à têtes de
   série (`knockout.rs`, `league.rs`), coupe à tableau et coupe d'une division (`knockout.rs`), calendriers (`plan.rs`,
   `rest.rs`). `tests/milestone19.rs` et `tests/four-doors/{profile,calendar}.toml`.
4. **Contenu et vues** : `cup_rank`, `fixtures.csv` d'une division à groupes, textes du barrage de maintien ;
   `ofm-content/tests/milestone19.rs`.
5. **Documents** : `CONTENT-FORMAT`, `SPEC`, `SYSTEMS`, `SAVE-FORMAT`, `CLAUDE.md`.
6. **Hors du dépôt** : contenu du pays, relevé, vérifications sur plusieurs saisons et graines.

## À regarder de près

- Une réserve dans les sièges d'un barrage entre groupes, ou gagnante de la coupe de sa division.
- Le vainqueur de la coupe déjà promu, ou déjà assis en barrage.
- Trois clubs à égalité de points sur une ligne décisive.
- Un barrage réglé d'avance : personne n'y entre et la saison se ferme quand même.
- Un match d'appui dont un club a encore une finale à jouer.

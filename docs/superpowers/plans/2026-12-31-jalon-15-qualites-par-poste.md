# Jalon 15 : plan

> Exécuté dans la session, sans sous-agent ; relecture finale par l'auteur.

**But :** les qualités, le niveau, la progression et la taille d'un joueur suivent son poste, et le match en tient compte.

**Conception :** `docs/superpowers/specs/2026-12-31-jalon-15-qualites-par-poste-design.md`

## Contraintes

- Valeurs dans `data/`, code en anglais, textes en français, aucune valeur reprise d'un jeu.
- Même graine, même résultat ; format de sauvegarde 19 ; sauvegarde après dix saisons sous 50 Mo.

## Tâches

1. **Règles** (`crates/ofm-rules/src/positions.rs`, `data/match.toml`). `Positions { height, specialised, needs }` ;
   `level(attrs, at)` en dixièmes, `apart(at, attr)` en millièmes de point, `weights(at)`. Tests : moyenne pesée des écarts nulle ;
   un poste sans besoin est refusé ; une clé inconnue ou une ligne de mauvaise longueur aussi.
2. **Niveau** (`Person::ability(&rules)`, `aptitude`, tous les appelants, `columns.rs`, `settle_level`). Tests : un point utile vaut
   plus qu'un point inutile ; un contenu qui donne un niveau l'obtient au dixième.
3. **Générateur** (`fill_player`). Tests : profils à niveau égal, niveau moyen égal à chaque poste, tailles.
4. **Progression** (`development.rs`). Tests : un joueur garde son profil en dix ans ; le gain annoncé est le gain de niveau pesé.
5. **Moteur** (`ball.rs`, `match.toml`). Tests : un bon marqueur gêne, un bon passeur est moins intercepté, des attaquants en
   défense coûtent des points ; puis recalage sur `statistics.rs`, `tactics.rs`, `milestone1a`.
6. **Critère** (`crates/ofm-sim/tests/milestone15.rs`) et suites complètes, en debug et en release.
7. **Documents** : SPEC §6.1 et §22, SAVE-FORMAT, CONTENT-FORMAT, README, CLAUDE.md.

## À relire de près

- un contenu qui donne toutes les qualités d'un joueur, aucune, ou un niveau hors d'atteinte ;
- un joueur au plancher (1) ou au plafond (20) ;
- un gardien : ses qualités de champ ne comptent pas ;
- un poste secondaire, dans la sélection comme au marché ;
- la taille des sauvegardes.

# Plan du jalon 10 : système de jeu

Conception : `docs/superpowers/specs/2026-12-30-jalon-10-systeme-de-jeu-design.md`. Exécution dans la session, test d'abord.

- [x] **Lot 1, règles** (`ofm-rules`) : `Formation::popularity`, `Formation::squad(keepers, outfield)`, `Tactics::common_squad(keepers, outfield)` (plus
  forts restes, total exact), `coach.faith` ; `Market::{keepers, outfield}` remplace `depth` ; 4-2-3-1 corrigé dans `data/tactics.toml`.
- [x] **Lot 2, monde** (`ofm-world`) : `World::taste_of(coach)`, `World::system_of(club, on)` ; générateur : staff d'abord, effectif du système, jeunes et
  joueurs libres selon les formations courantes, postes voisins ; format de sauvegarde 14, empreintes.
- [x] **Lot 3, simulation** (`ofm-sim`) : onze fidèle au système ; `Squad` : place de chaque joueur, titulaires et doublures du système, besoins,
  statut, prolongations, promotions de jeunes.
- [x] **Lot 4, mesures** : la sonde du début, avant et après ; réglage de `faith` ; arrivées et poids des recrues ; taille de la sauvegarde.
- [x] **Lot 5, interface et CLI** : système sur la page du club et dans `ofm direction`.
- [x] **Lot 6, sortie** : `milestone10`, suites longues, documents (SPEC, CONTENT-FORMAT, SAVE-FORMAT, CLAUDE.md), relecture.

Points de relecture : club sans entraîneur ; humain sans plan, puis renvoyé ; formation d'un contenu sans avant-centre ou sans milieu ; poids
tous nuls ; deux entraîneurs le même jour ; effectif sans gardien.

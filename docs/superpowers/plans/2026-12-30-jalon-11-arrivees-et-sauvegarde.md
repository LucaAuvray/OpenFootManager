# Plan du jalon 11 : arrivées et sauvegarde

Conception : `docs/superpowers/specs/2026-12-30-jalon-11-arrivees-et-sauvegarde-design.md`. Exécution dans la session, test d'abord.

- [x] **Lot 1, alléger** : `generation::retire` (deux ans sans club à tout âge ; un sur quatre par passage sans contrat passé) ;
  `World::retire` efface le corps d'un retraité sans carrière.
- [x] **Lot 2, arrivées** : `Market::newcomers` (règle, contrôle, `data/market.toml`), prolongations bornées, `years_by_level`, contrats de départ,
  `FREE_NOW` ; format de sauvegarde 15, empreintes.
- [x] **Lot 3, mesures** : `milestone11` ; `milestone3`, 5, 9 et 10 ; dix saisons du monde complet, pesées.
- [x] **Lot 4, sortie** : documents (SPEC, SAVE-FORMAT, CONTENT-FORMAT, README, CLAUDE.md), suites longues, budgets, relecture.

Points de relecture : club à court de gardiens quand les joueurs libres se font rares ; joueur libre blessé ou qui vient de jouer ; retraité
encore affiché ou suivi par un manager ; humain dont les joueurs arrivent en fin de contrat ; contenu qui fixe `newcomers` trop haut.

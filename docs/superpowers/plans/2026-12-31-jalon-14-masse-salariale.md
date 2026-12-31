# Plan du jalon 14 : un club paie ce que son budget permet

Conception : `docs/superpowers/specs/2026-12-31-jalon-14-masse-salariale-design.md`. Exécution dans la session.

- [x] **Lot 1, comprendre** : sondes jetables (jamais gardées) qui suivent la masse salariale de chaque club et le sort de ses joueurs trop chers.
- [x] **Lot 2, prêter et vendre** : `Squad::too_dear`, `lends`, `OnOffer`, `weigh`, `Squad::can_spare`, `human::can_borrow`.
- [x] **Lot 3, prolonger et garder des revenus** : `market/renew.rs`, `Finance::loyalty_down`, `World::followed` ; format de sauvegarde 18, empreintes.
- [x] **Lot 4, mesurer** : chaque levier annulé seul, sur le monde standard ; ceux sans effet retirés.
- [x] **Lot 5, tests** : un par correction, vu rouge en annulant la correction ; `milestone14`, vu rouge sur le code du jalon 13 ; les critères précédents.
- [x] **Lot 6, sortie** : documents, suites, relecture.

Points de relecture : club dirigé par un humain qui recrute (il n'offre que ce qu'il a mis sur sa liste) ; club interdit de recrutement tombé sous 18 ;
joueur déjà prêté ; gardien unique ; saison à l'année civile ; club promu puis relégué.

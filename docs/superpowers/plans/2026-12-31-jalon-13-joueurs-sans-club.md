# Plan du jalon 13 : les bons joueurs ont un club

Conception : `docs/superpowers/specs/2026-12-31-jalon-13-joueurs-sans-club-design.md`. Exécution dans la session.

- [x] **Lot 1, comprendre** : sonde jetable (jamais gardée) qui suit les 1 000 meilleurs joueurs et dit pourquoi chaque club ne les prolonge ou ne
  les signe pas.
- [x] **Lot 2, prolonger** : `market/renew.rs` (ordre, réserve, noyau, titulaires, durées), `Market::spread`, `mean_wage` et `level_paid`.
- [x] **Lot 3, signer et vendre** : `Scouting::free`, `Squad::offer`, `Squad::needs`, `Squad::overspends`, `offered`, `weigh`.
- [x] **Lot 4, monde de départ** : gardiens, marge des plus jeunes, courbe des salaires ; format de sauvegarde 17, empreintes.
- [x] **Lot 5, tests** : un par correction, vu rouge en annulant la correction ; `milestone13` ; `milestone3`, 4, 11 et 12 ; dix saisons ; budgets de temps.
- [x] **Lot 6, sortie** : documents, suites, relecture.

Points de relecture : club sans joueur sous contrat au premier jour de la saison ; club trop riche pour le niveau du monde ; humain qui prolonge ou
achète (les bornes des clubs de l'ordinateur ne le concernent pas) ; saison à l'année civile ; monde à une seule nation.

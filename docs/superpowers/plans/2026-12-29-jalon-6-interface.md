# Jalon 6 — interface jouable : plan

> Exécution : superpowers:executing-plans, dans la session, sur la branche `jalon-6`. Chaque lot : test d'abord, vu rouge,
> puis vert ; un commit par lot.

**But :** jouer une saison complète dans une fenêtre, sans jamais être bloqué.
**Conception :** `docs/superpowers/specs/2026-12-29-jalon-6-interface-design.md`

## Contraintes

- Clean-room : rien que `docs/` ; aspect, textes et valeurs sont les nôtres.
- Déterminisme : sans humain, le monde du jalon 5 ne change pas d'un octet hors format ; avec un humain, mêmes intentions ⇒ même monde.
- `ofm-sim` et `ofm-view` sans dépendance graphique. `ofm-app` seul connaît egui.
- Valeurs d'équilibrage dans `data/` ; code en anglais, textes en français ; clippy sans avertissement.
- Budgets : écran < 16 ms, recherche < 100 ms, sur le monde complet ; sauvegarde < 50 Mo.

## Lots

- [x] **1. Équipe.** `ofm-world` : `Manager.plan: Option<Plan>` (`formation: u8, orders: Orders, eleven: [Option<PersonId>; 11],
      bench: Vec<PersonId>`), format 10, validation. `ofm-sim` : `Intent::Line(Option<Plan>)`, `Refusal::BadPlan` ; `selection::pick`
      respecte le plan, l'adjoint complète ; `lineup(w, club) -> LineUp` (feuille prévue, remplacés et raison).
      Tests : le onze voulu joue ; un blessé est remplacé et signalé ; plan vide = choix de l'adjoint dans cette formation ;
      un joueur parti du club sort du plan ; doublon et joueur d'un autre club refusés.
- [x] **2. Entraînement.** `Manager.training: Vec<(Date, Weeks)>`, `Manager.focus: Vec<Focus>` ; `Intent::Train`, `Intent::Focus` ;
      effet au lundi suivant. Tests : le passé ne change pas ; dur = plus de gain et plus de risque ; travail individuel borné.
- [x] **3. Recrutement.** `Manager.recruits: bool` ; `World.bids` (offres reçues) ; `Manager.listed`, `Manager.haggled` ;
      `Intent::{Offer, Reply, List, Renew, Release, Recruiter}` ; `deal::barrier` dit quelle règle bloque. Tests : indemnité trop basse
      ⇒ prix demandé ; joueur qui refuse ⇒ ses raisons ; accord ⇒ contrat, argent et budgets comme entre ordinateurs ; offre reçue
      acceptée, refusée, expirée ; clause libératoire ; aucun achat automatique quand le manager recrute ; bilan mondial de l'argent nul.
- [x] **4. Vues.** Crate `ofm-view` : textes déplacés de la CLI (sorties inchangées), `Screen`, `View`, `Block`, `Cell`, `Act`, une
      fonction par écran. Tests : chaque écran a un contenu, ses liens mènent à un écran valide, aucune valeur « ? ».
- [x] **5. Fenêtre.** Crate `ofm-app` : `desk.rs` (fil de simulation), `draw.rs` (blocs), `shell.rs` (barre, navigation, historique),
      `start.rs`, `theme.rs`, `pitch.rs` (terrain et film). Montrer une capture à l'utilisateur dès que l'effectif et la tactique s'affichent.
- [ ] **6. Actualités.** `data/news.toml`, `ofm-sim/src/news.rs` ; arrêts de « Continuer ».
- [ ] **7. En match.** `MatchInput.decisions`, table `World.decisions` (rejeu), `Simulation::preview`, `Intent::Decide`. Tests : sans décision, trace
      identique ; avec une décision à t, trace identique avant t ; le match montré est celui qui compte.
- [ ] **8. Critère.** `ofm-app/tests/milestone6.rs`, budgets d'écrans, CI (ubuntu, windows).
- [ ] **9. Documents.** SPEC §13, §17, §22, SAVE-FORMAT, CLAUDE.md, README, conception §« Écarts et résultats ».

## Points à vérifier en relecture

- Le manager change de club, démissionne, est renvoyé : son plan, ses offres et ses réglages ne suivent pas les joueurs de l'ancien club.
- Un joueur du plan vendu, retraité, prêté, suspendu, écarté le matin du match.
- Une offre reçue dont l'acheteur n'a plus l'argent, ou dont le joueur vient de se blesser, au moment du « oui ».
- Une fenêtre fermée pendant un calcul long : partie enregistrée, jamais tronquée.
- Un monde sans humain ouvert dans l'interface : on peut regarder, puis prendre un club.

## Journal


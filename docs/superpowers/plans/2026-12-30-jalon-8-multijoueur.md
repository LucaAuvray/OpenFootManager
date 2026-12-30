# Jalon 8 — multijoueur asynchrone : plan

> Exécution : superpowers:executing-plans, dans la session, sur la branche `jalon-8`. Chaque lot : test d'abord, vu rouge,
> puis vert ; un commit par lot.

**But :** deux managers, sur deux machines, terminent une saison.
**Conception :** `docs/superpowers/specs/2026-12-30-jalon-8-multijoueur-design.md`

## Contraintes

- Clean-room : rien que `docs/`. Aucune crate de simulation ne connaît le réseau.
- Une partie solo se comporte comme avant : les tests du jalon 6 passent sans être assouplis.
- Entrée réseau non fiable : ni panique, ni allocation démesurée, ni action pour un autre. Aucune clé dans un `.ofm`, un journal ou une vue.
- Code et clés en anglais, textes et documents en français ; clippy sans avertissement.

## Lots

- [ ] **1. Un monde, plusieurs humains.** `ofm-world` : `Manager.kick_off: Option<Box<MatchSheet>>`, format 12. `ofm-sim` : équipes figées à la
      première décision ; `live` rend `None` entre deux humains ; `Refusal::Taken` ; `Reaction::Sent(until)` et offre transmise ;
      `Story::Answered` ; identifiants inconnus refusés par `submit`, écran inconnu rendu par `view`.
- [ ] **2. Une partie à plusieurs places.** Crate `ofm-play` : `Game`, `Seat`, `Desk`, `Order`, `Ask`, `Answer`, `Head { going, others }` ;
      la fenêtre s'en sert. Tests : les jours attendent tout le monde ; un absent ne retient personne ; solo inchangé.
- [ ] **3. Réseau.** Vues et intentions sérialisables ; `wire.rs`, `places.rs`. Tests : aller-retour d'un écran ; mauvaise clé, message géant,
      tronqué ou falsifié refusés ; places relues à l'identique.
- [ ] **4. Hôte et invité.** `host.rs`, `guest.rs`. Tests sur de vraies connexions : rejoindre, reprendre sa place, nom déjà pris, coupure et
      reconnexion, identifiants hors du monde, hôte relancé.
- [ ] **5. CLI et fenêtre.** `ofm heberger` ; « Rejoindre une partie », « Inviter », liste des managers. Tests au clic, captures regardées.
- [ ] **6. Critère et documents.** `milestone8.rs` : deux managers, par le réseau, chacun son tour, un hôte relancé en cours de saison. SPEC §21,
      SAVE-FORMAT, CLAUDE.md, README, « Écarts et résultats ».

## Points à vérifier en relecture

- Deux managers qui achètent le même joueur le même jour ; un club ou un joueur parti pendant qu'une offre attend.
- Un invité qui ferme sa fenêtre en plein match, ou pendant que les jours passent ; deux fenêtres pour la même place.
- L'hôte limogé, l'hôte qui démissionne, un manager qui veut le club d'un autre.
- Une sauvegarde partagée rouverte seul, ou sans son fichier `.places`.
- Une invitation mal collée (espaces, retour à la ligne, adresse sans port), un hôte éteint, une version différente du jeu.

## Journal


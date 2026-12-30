# Jalon 7 — contenus communautaires : plan

> Exécution : superpowers:executing-plans, dans la session, sur la branche `jalon-7`. Chaque lot : test d'abord, vu rouge,
> puis vert ; un commit par lot.

**But :** un contenu communautaire se vérifie, se charge, s'édite et se partage.
**Conception :** `docs/superpowers/specs/2026-12-30-jalon-7-contenus-design.md`

## Contraintes

- Clean-room : rien que `docs/` ; aucun nom de base ou de jeu tiers ; exemple entièrement fictif.
- Sans contenu, le monde du jalon 6 ne change pas d'un octet hors format.
- Entrée non fiable : ni panique, ni allocation démesurée, ni chemin hors du dossier.
- `ofm-sim` ne connaît ni les contenus ni Rhai. Un greffon ne modifie jamais le monde et ne voit que ce que l'interface montre.
- Code et clés en anglais, textes et documents en français ; clippy sans avertissement.

## Lots

- [x] **1. Règles surchargées.** `ofm-rules` : `RuleSet::load_layers(dir, &[&[(String, String)]]) -> Result<RuleSet, RulesError>`, ajouts en fin
      de liste. Tests : une clé change, ses voisines restent ; profil ajouté ; chemin inconnu et règle invalide refusés, fichier nommé.
- [x] **2. Monde.** `ofm-world::content` (`Content`, `NationContent`, `DivisionContent`, `ClubContent`, `PlayerContent`, `PackRef`), `generate_with`,
      `World.packs`, section `PACK`, format 11. `ofm-sim` : `new_game_with`, `check_feasibility` sur les tailles réelles. Tests : contenu vide =
      même monde ; clubs et joueurs donnés présents, le reste complété ; places et forces ; saison jouée.
- [x] **3. Contenu.** Crate `ofm-content` : `Pack::{read, read_dir, read_file, write_dir, write_file}`, `assemble(data, &[Pack]) -> Result<Setup, Vec<Problem>>`.
      Tests : aller-retour dossier ↔ fichier ; toutes les erreurs d'un coup, situées ; fichier tronqué, corrompu, géant refusé. CLI
      `nouveau --contenu`, `contenu verifier|empaqueter|deballer`. Exemple `examples/orvanie/`.
- [x] **4. Import.** `adapter.rs`, CLI `contenu importer`. Tests : base étrangère à colonnes, dates et notes différentes → contenu chargeable.
- [x] **5. Greffons.** `Simulation::lend`, `Screen::Plugin`, `plugins.rs`, `api.rs`, CLI `greffon`. Tests : écran, liens, événements ; boucle infinie,
      données sans fin, erreur de script bornées ; potentiel vrai jamais donné ; monde inchangé.
- [x] **6. Fenêtre.** Écran de départ, menu des greffons, fil d'actualités, atelier. Tests au clic (egui_kittest).
- [x] **7. Critère et documents.** `milestone7.rs`, `docs/CONTENT-FORMAT.md`, SPEC §20 et §22, SAVE-FORMAT, CLAUDE.md, README, empreintes, « Écarts et résultats ».

## Points à vérifier en relecture

- Un tableur français : `;`, virgule décimale, BOM, dates `JJ/MM/AAAA` dans un contenu (refus clair) et dans un import (format dit).
- Deux contenus qui définissent le même pays, le même club, la même règle.
- Un contenu de joueurs sans gardien, avec trente attaquants, ou avec un club absent.
- Une partie ouverte sans les contenus qui l'ont créée ; un écran de greffon gardé dans l'historique après retrait du contenu.
- Un dossier de contenu illisible, vide, ou modifié pendant que l'atelier l'édite.

## Journal

- Lot 1 à 4 (30/12/2026) : comme prévu. Le lecteur CSV signale chaque ligne trop courte au lieu de s'arrêter à la première.
- Lot 5 : le paquet standard de Rhai contient `sleep` ; les paquets sont choisis un à un, et une horloge d'une seconde double le compte
  des opérations, qui ne borne pas le temps à lui seul.
- Lot 6 : l'atelier travaille sur un brouillon (`Draft`) qui rend tel quel tout fichier non modifié, commentaires compris.
- Lot 7 : un contenu déballé à côté de son `.ofmpack` comptait deux fois ; de deux contenus du même `id`, le premier trouvé compte.
  Les exemples de `docs/CONTENT-FORMAT.md` sont exécutés par un test : l'un d'eux nommait une clé qui n'existe pas.
- Après la première CI : dans un CSV aux fins de ligne Windows, chaque erreur était annoncée une ligne trop haut (la bibliothèque compte
  avant d'avoir lu le `\n`). Invisible en local, où les fichiers avaient des fins de ligne Unix ; les fins de ligne sont désormais ramenées à
  une seule avant la lecture.

# Jalon 5 : vestiaire, réunions, médias, direction — plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** un manager humain peut perdre son vestiaire, et chaque club juge, renvoie et remplace son entraîneur.

**Architecture:** deux nombres par joueur (`mood`, `trust`) et un siège par club ; les raisons sont recalculées à la
demande. Le vestiaire et la direction avancent après chaque match de l'équipe, en parallèle, puis s'appliquent dans
l'ordre des équipes. Les actes d'un humain passent par `Simulation::submit`.

**Tech Stack:** Rust stable, TOML, postcard + zstd.

**Spec:** docs/superpowers/specs/2026-12-29-jalon-5-vestiaire-medias-direction-design.md

## Global Constraints

- Charte clean-room ; valeurs dans `data/`, jamais dans le code ; code en anglais, CLI et `docs/` en français.
- Déterminisme : `Stream::People = 14`, clés < 2^48, ordre stable, même monde quel que soit le nombre de fils.
- Budgets de CLAUDE.md : journée < 1 s, sauvegarde < 50 Mo après dix saisons.
- TDD : chaque test est vu rouge avant le code.

## Review Focus

- Humain renvoyé : ses commandes doivent répondre « sans équipe », et il doit pouvoir reprendre un club.
- Joueur vendu, prêté ou retraité avec une promesse en cours : elle s'éteint sans erreur ni rancune.
- Blessé longue durée : il ne réclame pas de temps de jeu, et la promesse qui le concerne est suspendue.
- Club sans entraîneur, ou sans match pendant des semaines : staff, moral et ultimatum restent définis.
- Partie rechargée pendant un intérim ou un ultimatum : même suite que sans rechargement.

## Tâches

### 1. Règles — `crates/ofm-rules/src/life.rs`, `data/dressing_room.toml`, `data/press.toml`
Produit : `Life { mood, trust, influence, support, talks, board, fans, coaches }`, `Press { tones, contexts }`,
`RuleSet::life`, `RuleSet::press`. Tests : fichiers livrés valides ; valeur hors bornes, ton inconnu, contexte vide ou en
double refusés avec le fichier et la clé.

### 2. Monde — `crates/ofm-world/src/life.rs`, `model.rs`, `matches.rs`, `save.rs`, `columns.rs`, `generate/`
Produit : `Person::{mood, trust}`, `TeamSheet::{spirit, drive}`, `Seat`, `Notice`, `Episode`, `Cause`, `Promise`, `Pledge`, `Departure`,
`Exit`, `BoardMarks`, `Manager`, `Conference` ; tables et accès par personne ou par club ; entraîneurs libres et
réputation à la génération ; objectif fixé par `open_accounts`. Format 9. Tests : aller-retour, intégrité, empreintes.

### 3. Moteur — `ofm-match`
`TeamInput::spirit`, `PlayerInput::drive`. Tests : un vestiaire perdu coûte des points sur 400 matchs ; à zéro, les empreintes
du moteur ne bougent pas.

### 4. Vestiaire — `crates/ofm-sim/src/life/mood.rs`
Produit : `mood_reasons`, `trust_reasons`, `influence`, `support`, `cohesion`, `after_matches`. Tests : chaque raison dans le bon
sens avec son attente chiffrée ; contagion des cadres ; blessé patient.

### 5. Paroles — `life/talks.rs`
Produit : `talk`, `meeting`, `set_aside`, `reinstate`, échéance des promesses, entraîneurs de l'ordinateur, demandes de départ et
leur effet sur le marché. Tests : promesse tenue, rompue, éteinte ; joueur écarté absent des feuilles.

### 6. Direction — `life/board.rs`, `life/coaches.rs`
Produit : `confidence`, `expected_points`, ultimatum, renvoi, intérim, `Due::Hire`, choix du remplaçant, retraites,
demandes, supporters et affluence. Tests : seuils, rechargement en plein intérim.

### 7. Humain et presse — `life/intent.rs`, `life/press.rs`
Produit : `take_charge`, `submit`, `Intent`, `Reaction`, `Refusal`, conférence. Tests : refus motivés, non-répétition, expiration.

### 8. CLI — `crates/ofm-cli/src/life.rs`
`diriger`, `vestiaire`, `direction`, `parler`, `reunion`, `ecarter`, `reintegrer`, `presse`, `demander` ; moral dans `joueur`.

### 9. Critère de sortie, calibrage, documents
`milestone5.rs`, tests des jalons 2 à 4, budgets, `SPEC.md`, `SAVE-FORMAT.md`, `CLAUDE.md`, `README.md`.

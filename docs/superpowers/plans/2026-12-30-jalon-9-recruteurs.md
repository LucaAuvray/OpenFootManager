# Jalon 9 — recruteurs et rapports : plan

> Exécution : superpowers:executing-plans, dans la session, sur la branche `jalon-9`. Chaque lot : test d'abord, vu rouge,
> puis vert ; un commit par lot.

**But :** un joueur inconnu est une fourchette, un joueur suivi est connu, et tous les clubs peuvent se tromper.
**Conception :** `docs/superpowers/specs/2026-12-30-jalon-9-recruteurs-design.md`

## Contraintes

- Clean-room : rien que `docs/`. Chiffres dans `data/scouting.toml`, aucun recopié.
- Sans humain, rien de plus n'est stocké que le responsable du recrutement ; sauvegarde du monde complet sous 50 Mo après dix saisons.
- Recherche sur le monde complet sous 100 ms, écran sous 16 ms, journée la plus chargée sous 1 s.
- Aucune vue, aucun greffon ne donne le niveau exact d'un joueur d'un autre club, pas même dans la clé de tri d'une cellule.

## Lots

- [x] **1. Règles et jugement.** `ofm-rules/src/scouting.rs` (`ScoutingRules`), `data/scouting.toml`, `Stream::Scouting`, `Job::HeadScout`.
      `ofm-sim/src/scouting.rs` : `Judgement`, `judge`. Tests : la vérité toujours dans la fourchette, ses joueurs exacts, division mieux connue que
      le pays, le pays que l'étranger, vedettes connues, ancien joueur oublié peu à peu, même réponse deux fois.
- [x] **2. Recruteurs d'un humain.** `Manager.reports`, `followed`, `missions`, format 13 ; `Intent::{Follow, Unfollow, Scout, Recall}` ; semaine du lundi ;
      `Story::{Report, ScoutBack}`. Tests : un joueur qui ne joue pas n'apprend rien, moyens limités, profil étroit mieux vu, rapport qui vieillit.
- [x] **3. Marché.** Les clubs de l'ordinateur jugent avec `judge` ; prix, salaire et place estimés pour l'humain. Mesure avant et après.
- [x] **4. Écrans.** Fourchettes partout, écran Recruteurs, fiche, recherche, greffons. Test : aucun écran ne montre un chiffre exact d'un autre club.
- [x] **5. CLI et réseau.** `recruteurs`, `suivre`, `prospecter`, `rappeler` ; protocole 2.
- [x] **6. Critère et documents.** `milestone9.rs`, SPEC §14 et §22, SAVE-FORMAT, CONTENT-FORMAT, CLAUDE.md, README, « Écarts et résultats ».

## Points à vérifier en relecture

- Un joueur suivi qui signe chez nous, prend sa retraite, part à l'étranger ou n'a plus de club.
- Une mission dans une compétition terminée, ou un club dont la réputation baisse alors que tous ses recruteurs sont pris.
- Deux managers sur le même joueur : chacun son erreur, aucun ne voit les rapports de l'autre.
- Un manager renvoyé, puis engagé ailleurs ; un spectateur sans club.
- Une fuite par les bords : clé de tri, valeur, salaire attendu, place promise, filtre de recherche.

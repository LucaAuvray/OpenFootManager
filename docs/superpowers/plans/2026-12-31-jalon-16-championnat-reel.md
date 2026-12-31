# Jalon 16 : plan

Conception : `docs/superpowers/specs/2026-12-31-jalon-16-championnat-reel-design.md`. Exécuté dans la session, test d'abord, sans sous-agent.

## Contraintes

- Aucun nom réel de club, de joueur ou de championnat dans le dépôt, tests compris.
- Les crates de simulation n'ont ni réseau ni plateforme ; `ofm-gather` n'est connue que d'`ofm-cli`.
- Même graine, même monde : un contenu sans les nouvelles colonnes donne exactement le monde d'avant (empreintes inchangées).
- `FORMAT_VERSION` 20 : `Nation.transfers_from`.

## Tâches

1. **Nom unique et effectif fermé** : `players.csv` sans prénom (`person_name` sans espace en trop) ; à partir de 18 joueurs donnés, rien d'inventé
   sauf le deuxième gardien. Tests dans `ofm-content` et `people.rs`.
2. **Pays sans championnat** : `countries.csv`, `Content::countries`, `World::nations_in_play()` ; tout parcours des nations qui suppose une saison
   passe par elle. Test : monde d'une nation jouée et de pays sans championnat, deux saisons, `validate`, sauvegarde.
3. **Calendrier donné** : `fixtures.csv`, `DivisionContent::fixtures`, `plan_season`. Erreurs situées : club inconnu, affiche en double ou manquante,
   date hors saison. Test : les dates sont celles données, la deuxième saison est planifiée normalement.
4. **Mercato déjà fait, entraîneur, rang passé** : `transfers_from` lu par `transfer_window` ; colonnes de `clubs.csv`.
5. **La touche Espace** ne fait plus passer les jours derrière une confirmation (`shell.rs`).
6. **`ofm-gather`** : `source` (relevé), `fetch` (curl, cache), `wiki` (modèles), `results` (calendriers et notes), `estimate`, écriture. Tests sur des
   pages inventées.
7. **Le championnat réel**, hors du dépôt : relevé, clubs, règles, vérification, vingt saisons simulées, corrections.
8. **Critère de sortie** `milestone16.rs`, documents, relecture du diff, suites complètes.

## À surveiller

- Un joueur qui a deux fiches (prêt et club d'origine), un homonyme dans le même club, une date de naissance incomplète.
- Une page sans modèle d'effectif, un serveur qui refuse, un cache à moitié écrit.
- Un club promu, sans résultat dans la division ; un championnat inconnu du relevé.
- Un pays sans championnat choisi dans une liste (atelier, écran des clubs, sélections).

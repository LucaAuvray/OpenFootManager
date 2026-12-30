# Jalon 12 : plan

Conception : `docs/superpowers/specs/2026-12-30-jalon-12-selections-nationales-design.md`. Test d'abord, vu rouge.

1. **Règles** (`ofm-rules/src/international.rs`, `data/international/`) : `International`, `InternationalCompetition`,
   `NationsFormat`. Tests : les fichiers livrés se chargent ; chaque jour d'un tour avant la phase finale tombe dans une
   fenêtre, sur trente ans ; trois jours entre deux journées d'un même groupe ; erreurs situées.
2. **Monde** (`ofm-world`) : `Owner`, `TeamKind::National`, `Season::international`, `CompetitionKind::{International,
   Friendly}`, table `call_ups`, index, validation, génération, format 16. Tests : une équipe par nation à partir de 8,
   aucune en dessous ; `squad_at` d'une sélection est sa liste ; aller-retour de sauvegarde.
3. **Compétitions** (`ofm-sim/src/international/`) : ouverture, tirages, tableaux, montées et descentes, amicaux,
   classement des nations. Tests en scores tirés au sort sur huit ans, mondes de 8 et de 40 nations.
4. **Joueurs** : liste, onze, disponibilité au club, entraînement, cartons, fin de carrière internationale, passé
   inventé. Tests : un convoqué ne joue pas pour son club ; un blessé n'est pas convoqué ; carton purgé en sélection.
5. **Affichage** : écran d'une nation, compétitions, fiche du joueur, effectif, actualités, CLI `selection`, greffons.
6. **Critère de sortie** : `milestone12`, calibrage, mesures (sauvegarde, journée la plus chargée), documents.

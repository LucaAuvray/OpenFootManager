# Jalon 21 : plan

> Exécution dans la session, tâche par tâche, test d'abord (superpowers:executing-plans).

**But :** jouer un sixième championnat réel, avec sa division en deux phases et sa coupe de la ligue réservée.
**Conception :** `docs/superpowers/specs/2027-01-02-jalon-21-sixieme-championnat-reel-design.md`

## Contraintes

- Aucun nom réel de club, joueur, compétition ou pays dans le dépôt, tests et messages de commit compris.
- Toute clé nouvelle est facultative : sans elle, les résultats d'une graine ne changent pas.
- Code et clés en anglais ; erreurs, documents et commentaires des fichiers de règles en français.
- `FORMAT_VERSION` passe de 24 à 25.

## Tâches

1. **Règles** (`ofm-rules`) :
   - `SecondStage { division: u8, pools: Vec<StagePool>, points: Vec<u8> }`, `StagePool { name: String, seats: Vec<[u8; 2]> }`,
     `NationProfile::second_stage: Option<SecondStage>` ; contrôle des places, des points et du barrage ; `check_moves` et `check_nation`
     comptent les places de montée dans la première poule.
   - `StageDates { first_end, second_start }`, `CalendarModel::stages` et `LowerDivisions::stages`, `CalendarModel::stage(second: bool)`.
   - `CupRules::best: Vec<u8>` et `CupRules::lower_tier_home_until: Option<u8>` ; `bracket` admis dans `league_cup` avec `best` ;
     `continental_round` admis dans `cup` ; `cup_shape` compte les clubs de `best`.
   - `Discipline::shortest_step: Option<u8>`.
2. **Monde** (`ofm-world`) : `CompetitionKind::SecondStage` en fin d'énumération, `Competition::stadium: Option<StadiumId>`, poules créées par
   `add_competitions` et ouvertes vides par `open_season`, `World::table_at(team, on)`, stades du contenu, version 25.
3. **Simulation, deux phases** (`ofm-sim`) : calendrier de chaque phase et faisabilité (`plan.rs`), ouverture des poules, classement,
   sorts et bilans (`league.rs`), repos (`rest.rs`), compétition à classement (`knockout.rs`). `tests/milestone21.rs` et
   `tests/two-stages/{profile,calendar}.toml`.
4. **Simulation, coupes** : participants de `best`, jour de tirage d'un tableau, entrée des clubs européens en coupe nationale, lieu des
   premiers tours, stades des finales (`knockout.rs`, `plan.rs`, `rest.rs`). Même test d'intégration.
5. **Contenu et vues** : `supercup_stadium`, `league_cup_stadium`, `cup_rank` avec `best` ; classement d'une poule dans la CLI, la fenêtre et
   l'API des greffons, titre du vainqueur de la première poule ; `ofm-content/tests/milestone21.rs`.
6. **Documents** : `CONTENT-FORMAT`, `SPEC`, `SYSTEMS`, `SAVE-FORMAT`, `CLAUDE.md`.
7. **Hors du dépôt** : contenu du pays, relevé, vérifications sur plusieurs saisons et graines.

## À regarder de près

- Une équipe réserve dans la poule de montée, première ou à la place du barrage.
- Un match de première phase reporté le dernier jour : les poules ne s'ouvrent qu'ensuite.
- Un club de la dernière division engagé en Europe ou en coupe au moment où sa poule naît.
- Un match d'appui entre deux clubs d'une poule : c'est elle qu'il ferme, pas le championnat du groupe.
- Une partie rechargée entre les deux phases : l'agenda se redéduit du monde.
- Le premier de la deuxième division qui est une réserve : la coupe de la ligue prend le club suivant.
- La finale de la coupe de la ligue trois ou quatre jours après des demi-finales.

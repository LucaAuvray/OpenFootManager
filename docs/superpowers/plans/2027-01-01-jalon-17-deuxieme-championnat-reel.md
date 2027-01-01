# Jalon 17 : deuxième championnat réel, plan

> **Exécution :** dans cette session, tâche par tâche, test d'abord (superpowers:executing-plans), relecture finale par l'auteur.

**But :** décrire par des règles un pays à deux groupes de dates et à deux coupes, puis y jouer une saison réelle.

**Conception :** `docs/superpowers/specs/2027-01-01-jalon-17-deuxieme-championnat-reel-design.md`

## Contraintes

- Aucun nom réel de club, de joueur ou de championnat dans le dépôt, tests compris. Rien n'est lu hors du dépôt pour écrire le moteur.
- Sans les nouvelles clés, monde identique : `DEMO_FINGERPRINT`, `DEMO_SEASON_FINGERPRINT` et l'empreinte du moteur ne changent pas.
- Valeurs d'équilibrage dans `data/`. Clés en anglais, messages en français.
- `FORMAT_VERSION` = 21.

## À surveiller à la relecture

1. Coupe de la ligue dans une petite nation : trop peu de clubs pour remplir le tour plein → refus clair à la création, jamais une panique au tirage.
2. Sauvegarde faite entre l'ouverture de la saison et le premier tirage : les engagés doivent entrer après rechargement.
3. Un club de division inférieure engagé en Europe : ses matchs de championnat se décalent, la saison finit à l'heure.
4. Vainqueur de la coupe de la ligue déjà qualifié, ou vainqueur aussi de la coupe nationale, ou relégué.
5. Nation sans coupe continentale dans les règles, avec `continental_round` donné.

## Écarts au plan

- `neutral_rounds` et `semi_final_legs` sont devenus `neutral_semi_finals` et `two_legged_semi_finals` : aucun autre nombre n'a de sens. `late_tie` et `lower.weekend` s'y ajoutent.
- Le critère de sortie est vérifié en deux endroits : la saison dans `ofm-sim`, les fichiers et les places européennes dans `ofm-content`.
- Empreintes : celles du monde et de la saison portent sur les octets de la sauvegarde, donc changent avec son format. Le résultat sportif, lui, est identique.
- En plus : deux jours de repos en dernier recours, points retirés, place de performance donnée, postes mieux lus par le relevé.

## Tâches

### 1. Règles (`ofm-rules`)
- `calendar.rs`, `rules.rs` : `CalendarModel { league_cup_dates, lower: Option<LowerDivisions> }`, `LowerDivisions { from: u8, league_start, league_end, midweek: Option<Weekday>, decider_date, playoff_dates }`,
  `CalendarModel::division(&self, tier: usize) -> Cow<CalendarModel>`, `CalendarModel::is_lower(&self, tier: usize) -> bool`.
- `rules.rs` : `CupRules { divisions, full: Option<FullRound { round, clubs }>, continental_round, neutral_rounds, semi_final_legs, continental_place }`, `NationProfile::league_cup: Option<CupRules>`, `CupRules::of_dates`.
- `format.rs` : `cup_shape(sizes, &CupRules)`, `cup_survivors(entrants: &[u32], full, round) -> Result<u32, String>`, `draw_apart(apart, others, rng)`.
- `access.rs` : `allocate(.., league_cup: Option<u32>, ..)`, `Via::LeagueCup`.
- Tests : dates par division ; 72 clubs et 44 au 3e tour → 8 exemptés, 64 ; 70, 72 et 74 clubs attendus selon 9, 8 ou 7 européens ; refus d'un `clubs` qui n'est pas une puissance de deux ; les clubs à part ne se rencontrent pas ;
  place de la coupe de la ligue prise, rendue, et cumulée avec la coupe nationale.

### 2. Monde (`ofm-world`)
- `Nation::stadium: Option<StadiumId>`, rendu par `national_stadium` ; coupe de rang 1 créée après la supercoupe, sans engagés à l'ouverture ; saison inventée : vainqueur et finaliste ; tenants continentaux donnés ; `FORMAT_VERSION` 21.

### 3. Saison (`ofm-sim`)
- `plan.rs` : dates, semaines et jours réservés par division ; faisabilité des deux groupes et des deux coupes, pour tout nombre d'européens possible.
- `league.rs` : un barrage s'ouvre quand les championnats de ses dates sont clos.
- `knockout.rs` : dates par tour et par manche, entrée des clubs au premier tirage, exemptés, demi-finales à deux manches, tours neutres.
- `rest.rs` : semaines continentales ouvertes aux divisions inférieures et à la coupe de la ligue, décalage d'une semaine pour celle-ci.
- `continental/open.rs`, `finance.rs`, `selection.rs` : place, prime, cartons.

### 4. Contenus et vues
- `ofm-content` : clés et colonnes, contrôle des dates par division, `league_cup` dans l'API des greffons ; atelier ; `ofm-view` : palmarès, raison de qualification.

### 5. Critère de sortie dans le dépôt
- `crates/ofm-content/tests/milestone17.rs`, un pays inventé de cinq divisions (20, 24, 24, 24, 24 clubs), trois saisons.

### 6. Contenu réel, hors du dépôt
- Relevé, `clubs.csv`, règles, calendrier ; saisons simulées ; captures ; premier pays complété par son stade national et son tenant continental.

### 7. Documents
- SPEC §5, CONTENT-FORMAT, SAVE-FORMAT, CLAUDE.md, README, PROVENANCE, SYSTEMS ; mémoire.

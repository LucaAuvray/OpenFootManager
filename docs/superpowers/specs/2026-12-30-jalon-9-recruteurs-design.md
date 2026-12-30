# Jalon 9 — recruteurs et rapports : conception

**But :** un club ne connaît vraiment que ses joueurs. Les autres sont une fourchette, que les recruteurs resserrent en allant les voir.
**Critère de sortie :** dans une partie, un joueur étranger jamais vu n'est connu qu'à deux niveaux près ; suivi une demi-saison, il l'est à
un demi-niveau près. Aucun écran ne montre le chiffre exact d'un joueur d'un autre club. Les clubs de l'ordinateur se trompent aussi, sans que le
marché perde son réalisme.

## Ce que fait le football réel

| Fait | Source | Ce que le jeu en retient |
|---|---|---|
| Un recruteur voit 200 à 250 matchs par saison, 3 ou 4 par semaine | [Stéphane Carnot, Guingamp](https://ligue1.com/fr/articles/l1_article_514-stephane-carnot-a-mes-debuts-je-travaillais-avec-des-vhs) | 4 matchs par semaine et par recruteur, au stade ou en vidéo |
| Deux recruteurs dans un club de deuxième division, une dizaine à une quinzaine en Premier League | même entretien ; [Bournemouth, dix personnes](https://www.inkl.com/news/premier-league-transfers-who-decides-which-players-your-club-buys) | 1 à 12 recruteurs selon la réputation du club |
| Longue liste par la vidéo et les chiffres, puis liste courte vue plusieurs fois, dans des matchs différents | [Hudl](https://www.hudl.com/blog/discovery-to-deal-building-shortlist-wyscout), [FourFourTwo](https://www.fourfourtwo.com/features/what-makes-a-good-football-scout-europes-player-spotters-tell-fft) | deux tâches : prospecter un championnat, suivre un joueur ; chaque match apprend moins que le précédent |
| Les recruteurs sont peu d'accord entre eux, et jugent sur une impression d'ensemble | [FIFA Training Centre](https://www.fifatrainingcentre.com/en/community/research-brief/find/luedin-agreement-between-scouts.php) | l'erreur est surtout un biais d'ensemble, propre à chaque club |
| Les recrues chères jouent 54 à 57 % des minutes la première saison | [Analytics FC](https://analyticsfc.co.uk/blog/2021/10/18/measuring-transfer-success-through-minutes-played/), [ESPN](https://global.espn.com/football/story/_/id/45468954/transfer-trends-portugal-premier-league-pipeline-italy-serie-retirement-home) | repère : l'ajout des erreurs ne doit pas en éloigner le marché (mesures en fin de document) |

Aucune source ne chiffre l'erreur d'un rapport ni le nombre de visites avant une signature : les courbes de `data/scouting.toml` sont nos estimations.

## Ce qu'un club sait

`judge(world, club, person)` rend un `Judgement` : part connue (0 à 1 000), niveau et potentiel estimés, marge. Rien n'est stocké pour les clubs de
l'ordinateur : tout se déduit.

1. **Sans l'avoir suivi** : le plus grand de deux chiffres, d'où il joue (même division, même pays, étranger, sans club) et sa réputation (tout le
   monde connaît les vedettes). Un jeune du centre de formation n'en garde qu'une part. Un ancien du club reste connu, de moins en moins.
2. **Ce que les recruteurs ont vu** : chaque match apprend une part de ce qui reste, selon la compétence du responsable, le temps passé sur le
   terrain et le nombre de joueurs regardés à la fois. Un rapport vieillit et finit oublié.
3. **L'erreur** est tirée une fois par couple club-joueur (`Stream::Scouting`) : un biais pour le niveau, une part propre à chaque attribut. Elle est
   multipliée par la marge. Revenir sur la fiche ou recharger ne la change pas, et la vérité est toujours dans la fourchette.
4. **Ses propres joueurs**, prêtés compris : exacts, comme aujourd'hui.

## Ce que fait un manager

- **Responsable du recrutement** : cinquième métier du staff (`Job::HeadScout`), un par club, avec sa compétence. Le nombre de recruteurs suit la
  réputation du club : ils ne sont pas des personnes, pour tenir dans le budget de sauvegarde (marge de 1,3 Mo).
- **Suivre un joueur** (`Intent::Follow`) : vu une fois par semaine s'il joue. Un recruteur en suit quatre.
- **Prospecter** (`Intent::Scout`) : un recruteur regarde quatre matchs par semaine d'une compétition, pour un poste et un âge au choix, pendant
  4, 8 ou 16 semaines de matchs. Un profil étroit donne de meilleurs rapports. `Intent::Recall` le rappelle.
- Le lundi, les rapports avancent. Le fil d'actualités dit quand un rapport est complet et quand un recruteur rentre.
- Les rapports appartiennent au club : un manager qui part les laisse.

## Ce que montrent les écrans

- Fourchettes au lieu de chiffres pour les joueurs des autres : niveau, potentiel, attributs, valeur, prix et salaire **estimés**, partout (fiche,
  recherche, effectifs, greffons). Le tri et les filtres suivent l'estimation, jamais la vérité.
- Forme, fatigue, risque, moral et raisons de la progression : réservés à ses propres joueurs. Blessures, matchs, buts, notes, contrats : publics.
- Écran **Recruteurs** : moyens, missions, joueurs suivis, rapports. Sur la fiche : avis des recruteurs, « Faire suivre ».
- La CLI reste l'outil de l'observateur et montre la vérité (`joueur`, `effectif`, `joueurs`) ; `recruteurs` montre ce que sait le manager.

## Clubs de l'ordinateur

Avant une offre, un club fait suivre le joueur : sa part connue est celle de cinq visites en plus de ce qu'il savait déjà. Il choisit, propose un
salaire, promet une place et fixe son prix maximum d'après son estimation. Le vendeur, lui, connaît son joueur. Une fois la recrue arrivée, le club
voit son vrai niveau : les déceptions viennent de là, sans règle ajoutée.

## Choix et limites

- La fourchette suit le vrai niveau du joueur même s'il n'est plus suivi ; seule la marge s'élargit avec le temps.
- Pas d'embauche de recruteurs par le manager, pas de frais de voyage, pas de rapport d'avant-match sur l'adversaire.
- Format de sauvegarde 13, protocole réseau 2.

## Écarts et résultats

- **Critère tenu** (`milestone9`, monde standard) : un étranger jamais vu est connu à ±1,9 ou ±2,0 niveaux ; suivi de mi-août à mi-janvier, à ±0,2 à ±0,4
  dès six matchs vus. Celui qui ne joue pas reste un inconnu.
- **Corrigé au jalon 10** : la comparaison ci-dessous mêle toutes les recrues du jeu aux seules recrues à plus de 10 M£ de l'étude ; à périmètre égal, 46 % contre 45 à 54 %.
- **Marché** (monde standard, cinq graines, part des minutes jouées par les recrues d'été, avant puis après) : même pays 28 et 27 %, étranger 31 et
  31 %, dixième le plus cher 44 et 42 %. Les erreurs n'y changent presque rien. L'écart avec le réel (54 à 57 %) existait déjà : les clubs achètent au
  poste sans regarder leur formation. Réserver les achats payants aux titulaires et aux moins de 23 ans a été essayé (33, 37 et 42 %, un cinquième de transferts en
  moins) puis abandonné : c'est un chantier à part.
- **Recherche** : juger les 500 000 joueurs coûtait 136 ms. Seuls ceux qui peuvent être affichés le sont ; quand un niveau est demandé et que la liste est
  coupée à 200, le nombre de joueurs trouvés est donc approché (« environ »).
- **`suivre` a son contraire** : `delaisser`, absent du plan.
- **Prix** : la fiche dit « prix estimé » tant que le vendeur ne l'a pas donné ; une clause, une mise en vente ou un refus chiffré le rendent exact.
- **Sauvegarde** : 49,3 Mo après dix saisons du monde complet, comme avant (budget 50).
- **Un club peut commencer sa saison à 10 joueurs** (un cas sur 16 000 débuts, un à 11 avant ce jalon) : `milestone3` l'admet le premier mois, les moins de
  19 ans complètent les feuilles et le club remonte à 18.
- **Défaut du jalon 8 corrigé au passage** : une demande faite à l'instant où la ligne se coupe partait dans le vide.

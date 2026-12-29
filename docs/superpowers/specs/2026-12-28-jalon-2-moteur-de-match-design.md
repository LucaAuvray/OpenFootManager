# Jalon 2 : moteur de match complet et statistiques — conception

SPEC §11 et §22, SYSTEMS §3.9, §3.10 et §3.19. Critère de sortie : **un match est reproductible et
expliqué**. Consigne de départ : reproduire le football réel ; les choix sont tranchés ici.

## 1. Ce que ça change pour le jeu

- Chaque match du monde est joué par 22 joueurs qui se déplacent, passent, tirent, taclent. Le
  modèle de score grossier disparaît du jeu.
- Chaque club aligne une équipe : formation, titulaires, banc, consignes choisies par l'IA selon
  l'effectif, la fatigue, les suspensions, les blessures et l'adversaire.
- `ofm match` rejoue un match récent à l'identique et l'explique : résumé, statistiques, notes
  décomposées, raisons du résultat. `ofm joueurs` donne les classements de joueurs.

## 2. Approches

1. **Agents sur le terrain, au demi-tick de seconde, ballon mort sauté** (retenue). Fidèle à SPEC
   §11.2, consignes à effet spatial, et environ 1 ms par match si la boucle est vectorisable.
2. Chaîne d'événements par zones (sans positions). Dix fois plus rapide, mais pressing, hauteur et
   largeur deviennent des bonus chiffrés : des placebos que la spec interdit.
3. Deux moteurs, un fin pour les matchs regardés et un grossier pour le reste. Deux vérités à
   calibrer, et un match changerait de résultat selon qu'on le regarde : exclu par l'invariant 9.

## 3. Budgets réels

Le jour le plus chargé du monde complet compte 2 135 matchs ; une saison, environ 99 000. Un match
coûte environ 2 ms sur un fil, bien sous les 15 ms de la spec. Le budget d'une seconde par journée est
compté pour huit cœurs : le test joue la journée sur un fil et divise. À quatre cœurs, comme en CI, la
plus grosse journée de l'année prend un peu plus d'une seconde. Les matchs d'une journée se jouent en lots parallèles (`std::thread::scope`,
sans dépendance) : préparation et match en lecture seule sur le monde, application des résultats
dans l'ordre des rencontres. Le nombre de fils ne change donc rien au résultat.

## 4. Architecture

```
ofm-rules   data/match.toml (réglages du moteur), data/tactics.toml (formations, rôles),
            defaults.toml (remplacements, discipline) avec surcharges nation et confédération
ofm-match   MatchInput -> Engine::play -> trace -> Report. Dépend de core et de rules seulement.
ofm-world   MatchSheet, PlayerSeason, Ban : tables, validation, sauvegarde ; forme et blessure
            dans Person (une seule représentation par entité)
ofm-sim     selection.rs (onze, formation, consignes), matchday.rs (lots, application)
ofm-cli     match, joueurs
```

`MatchInput` contient tout ce que le match lit (invariant 9) : deux équipes (formation, consignes,
jusqu'à 11 + 12 joueurs avec attributs, familiarité, condition), terrain neutre ou non, météo,
sévérité de l'arbitre, enjeu, règle de départage et score des manches précédentes, règles de
remplacement, graine. Le moteur ne connaît ni le monde ni la date.

### Déterminisme

- Quatre générateurs dérivés de la graine du match : jeu (décisions, passes, tirs), duels,
  arbitrage, blessures.
- Calculs en `f32` avec seulement `+ - * /`, comparaisons et `sqrt`, exacts selon IEEE 754 sur
  toutes les plateformes ; ni `exp`, ni `powf`, ni `mul_add`. L'empreinte figée de la saison de démonstration le vérifie
  sous Linux et Windows. Les réglages en données sont des décimaux lus en `f32`, bornés au
  chargement (ni NaN ni infini).
- Zéro allocation pendant le match : `Engine` porte ses tampons, réutilisés de match en match ; un
  test compte les allocations.

## 5. Le moteur

**Temps.** Tick d'une demi-seconde. Le ballon mort est sauté : l'horloge avance de la durée de la
remise en jeu, les joueurs se replacent. Deux mi-temps de 45 min plus le temps additionnel (buts,
changements, blessures, cartons), prolongation de 2 × 15 min, tirs au but joueur par joueur.

**Espace.** Terrain de 105 × 68 m. Chaque poste de la formation a une position de base ; la cible
d'un joueur dépend du ballon, de la phase (possession ou non), des consignes et de son rôle. Vitesse
et accélération viennent des attributs et de l'énergie. En défense : un ou deux joueurs pressent, les
autres tiennent le bloc et serrent l'adversaire de leur zone. En attaque : appuis, largeur, appels
limités par la ligne du hors-jeu. Quand le ballon arrive dans le dernier tiers, milieux et ailiers
entrent dans la surface (`arrival`) : sans cela, les avants-centres marquaient 80 % des buts.

**Porteur.** À chaque prise de décision, il compare passe à chaque coéquipier, conduite, tir,
centre, dégagement. Utilité = probabilité de réussite × valeur de la zone atteinte − risque ; un
bruit décroît avec l'attribut Décisions, la vision des passes difficiles croît avec Créativité.

**Duels.** Passe interceptée sur sa trajectoire, contrôle, tacle, dribble, duel aérien, tir contre
gardien. Probabilité = cote de base × croissance selon l'écart d'attributs. Plus un joueur est placé
haut dans la formation, moins il tacle (`challenge.forwards`) : un attaquant gêne et oriente. Sans
cela, les avants-centres étaient les plus fautifs et les plus avertis. `skill_weight`
règle l'effet du niveau. Un gros écart entre les deux équipes ne se ressent pas en entier (`underdog`) :
le petit se surpasse, le favori gère. C'est ce qui garde les exploits de coupe. Les deux sont calibrés
sur les résultats du monde.

**Seul face au gardien.** Un joueur lancé derrière le dernier défenseur vaut une vraie occasion
(`clear_run`), ne s'arrête pas pour réfléchir et court à fond. C'est le prix d'un bloc haut.

**Arbitrage.** Faute (attributs, zone, fatigue, enjeu, sévérité), avantage du terrain léger, jaune,
second jaune, rouge direct, coup franc, penalty, hors-jeu, corner, touche, sortie de but. Moins de
sept joueurs : match arrêté sur-le-champ, perdu 0-3 (loi 3) ; le temps de jeu s'arrête là. Hors-jeu possible sur coup franc, jamais sur touche,
corner ni sortie de but (loi 11).

**Changements.** Cinq en trois arrêts, plus la mi-temps ; un changement et un arrêt de plus en
prolongation (loi 3). L'IA remplace le blessé et le plus fatigué ; à la mi-temps, seulement qui est nettement dépassé.
Un remplaçant entré ne ressort que blessé, ou pour faire entrer un gardien après une expulsion.
On touche peu à la défense : le remplaçant d'un défenseur central ou d'un latéral doit apporter plus
(`bench.centre_back`, `bench.full_back`). Un blessé qui reste sur le terrain garde son handicap, même s'il change
de poste, et sort au changement suivant s'il est dépassé.
Gardien blessé ou exclu : gardien du banc, sinon un joueur de champ prend les gants.

**Adaptation.** Selon le score, le temps restant et le nombre de joueurs, l'équipe monte ou recule
son bloc et son pressing par rapport à ses consignes de départ.

**Trace.** Un événement compact (20 octets au plus) : instant, type, équipe, acteur, second acteur,
position de départ et d'arrivée, issue et **probabilité de l'action**. Statistiques, notes, résumé et
explication ne lisent que la trace. Les images nécessaires à la vue 2D (jalon 6) seront tirées d'un
nouveau passage du moteur : elles ne sont pas stockées.

## 6. Tactique

- **Formations** (`tactics.toml`) : onze postes avec position et rôle.
- **Rôles** : un poste et des tendances de −2 à 2 (monter, liberté, tir de loin, marquage).
- **Consignes collectives** de −2 à 2 : hauteur, pressing, largeur, rythme, construction (du court au
  direct). **Individuelles** : les mêmes tendances que les rôles, ajoutées joueur par joueur.
- Chaque consigne a un test d'effet mesuré sur plusieurs centaines de matchs (hauteur : hors-jeu
  provoqués et ballons gagnés plus haut ; pressing : récupérations hautes et fatigue ; largeur :
  centres ; rythme : passes par minute ; construction : longueur des passes ; tendances
  individuelles : zone moyenne, tirs de loin).
- **Aucune consigne ne gagne à elle seule** : entre équipes égales, chacune, poussée à fond, change le
  résultat de moins de 0,35 point par match (`no_order_is_a_free_win`). La hauteur ne joue que sur le
  bloc défensif ; un rythme élevé fait choisir moins bien ; un marquage serré ouvre des espaces.
- **IA** : la formation qui aligne le meilleur total, puis des consignes selon l'écart de niveau et le
  terrain, d'un cran au plus : au-delà, elles coûtent plus qu'elles ne rapportent. Aptitude à un poste = attributs clés du poste comptés double × familiarité × condition.

## 7. État des joueurs entre les matchs

- **Condition** : celle de la fin du match, puis récupération par jour calculée à la demande
  (`since`), sans balayage quotidien.
- **Blessure en match** : gravité tirée dans une table en données, joueur indisponible jusqu'à une
  date. Familles, rechute, staff et progression restent au jalon 4.
- **Suspensions** (données, surchargeables, table `Ban`) : purgées dans le même genre de compétition
  (championnat et ses barrages, coupe nationale, coupes continentales), au besoin la saison suivante.
  National : un match au 5ᵉ jaune puis tous les 5 ; second jaune : un match ; rouge direct : un à
  trois. Continental : au 4ᵉ jaune puis tous les deux ; jaunes effacés à l'entrée de la phase de ligue
  puis après les quarts ; rouge : au moins un match (UEFA, règlement 2026-27, art. 63).
- **Banc** : 9 au niveau national, 12 en coupe continentale. Moins de joueurs disponibles que
  nécessaire : le club puise chez les moins de 19 ans.
- **Arbitre** : une personne du monde, de la nation du match (d'une autre nation en coupe
  continentale), un seul match par jour, sévérité stable d'une saison à l'autre.
- **Météo** : tirée selon le mois ; pluie, vent, chaleur jouent sur contrôle, passes longues, énergie.

## 8. Ce qui est gardé

- **Feuille de match** (`MatchSheet`) : les entrées choisies (joueurs, condition, formation,
  consignes, arbitre, météo) et l'empreinte de la trace, pour les `match_sheet_days` derniers jours
  (30). Rejouer = refaire le match depuis la feuille ; l'empreinte prouve l'identité. Garder toute la
  saison coûterait 17 Mo par an au monde complet.
- **PlayerSeason** : par joueur, équipe et édition : matchs, minutes, buts, passes décisives, tirs,
  passes, tacles, arrêts, cartons, somme des notes. À la clôture de la saison, seuls restent les
  compteurs d'historique (matchs, minutes, buts, passes décisives, cartons, note).
- Un match arrêté, une suspension ou une blessure se retrouve dans ces tables, jamais ailleurs.
- `FORMAT_VERSION = 5`, sans migration (avant la première version publique).
- La sauvegarde du monde complet pesait 46 Mo à la création et 4,2 Mo de plus par saison : elle dépassait
  50 Mo dès la deuxième. Corrigé au début du jalon 3 (format 6, `docs/SAVE-FORMAT.md`).

## 9. Notes et explication

**Note** de 1 à 10 : base, plus quatre composantes affichées (offensive, défensive, discipline,
efficacité), chacune somme d'actions de la trace pondérées en données.

**Explication** du résultat, du plus lourd au plus léger : écart de niveau des onze, avantage du
terrain, qualité des occasions (somme des probabilités moyennes de but), réussite (buts moins cette
somme), infériorité numérique. Chaque but est raconté : minute, buteur, passeur, origine de
l'action, distance, chances de marquer.

## 10. Cibles de calibrage

Ordres de grandeur publics des grands championnats, par match : buts 2,4 à 3,0 ; tirs 21 à 29 ; tirs
cadrés 7 à 10,5 ; corners 8 à 12 (réel : 178 par équipe et par saison en 2024-25) ; fautes 18 à 28 ;
jaunes 3 à 5 ; rouges 0,1 à 0,35 ; penaltys 0,2 à 0,4, marqués à 72-82 % (réel : 76 à 79 %) ; hors-jeu
2,5 à 5,5 ; passes tentées 750 à 1 200, réussies à 75-88 % ; ballon en jeu 50 à 62 min ; 51 à 60 % des
buts en seconde mi-temps ; buts des avants-centres 30 à 50 % (un à deux par formation), des joueurs de
côté 15 à 35 %, des milieux 12 à 30 %, des défenseurs 7 à 16 % ; un titulaire joue 76 à 84 min en
moyenne ; par titulaire, un avant-centre commet 0,4 à 1,5 faute et reçoit un jaune dans 5 à 18 % des
matchs, un défenseur central dans 10 à 25 %, au moins autant que l'avant-centre (l'ordre vient d'une étude
de la Ligue des champions 2017-18, les fourchettes sont nos estimations) ; 15 à 40 blessures pour 1 000 heures de jeu. Résultats du monde : les
cibles existantes de `calibration_targets_hold` et de `nation_levels_are_calibrated`
restent la loi. Changements choisis : 6 à 10 par match, à la 65ᵉ-73ᵉ minute en moyenne (réel : 69 ± 15) ; un
défenseur central titulaire sort dans 3 à 15 % des matchs, un latéral dans 20 à 38 %, un autre joueur de champ
dans 40 à 60 % (l'ordre vient d'études sur la Ligue des champions et le championnat de Chine 2023 : joueurs de
côté et attaquants d'abord ; les fourchettes sont nos estimations, aucune étude lue ne donne la part par poste).
Exploits en coupe sur un match : 24 à 38 % contre une équipe d'une division au-dessus (réel : 32 % en Coupe
d'Angleterre depuis 1996-97, relevé de presse), 7 à 23 % à partir de deux divisions dans le monde ; 4,5 à 15 % pour trois divisions d'écart sur le banc
d'essai du moteur. Ces nombres sont des cibles de mesure ; les réglages
qui les atteignent sont les nôtres, trouvés par simulation de masse.

## 11. Tests longs

Les tests qui vérifient le calendrier sur vingt saisons jouent des millions de rencontres sans
s'intéresser au football : ils tirent leurs scores d'un tirage simple, réservé aux tests
(`Simulation::with_drawn_scores`). Le moteur est compilé optimisé même en mode debug.

## 12. Hors périmètre, avec le jalon qui le prend

Entraînement, progression, familles de blessures (4) ; morale et causeries (5) ; interface, vue 2D,
consignes données par un humain pendant le match (6) ; VAR, commissions de discipline, appels.

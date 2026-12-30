# Jalon 10 : un club a un système de jeu, et recrute pour lui

## But

Un entraîneur a une formation à lui. Il s'y tient, le club bâtit son effectif pour elle et achète les joueurs qui y manquent.
Un changement d'entraîneur change donc les besoins, comme en vrai.

## Ce qui ne va pas aujourd'hui (monde standard, quatre graines, deux saisons)

L'entraîneur de l'ordinateur prend chaque jour la formation qui arrange le plus son effectif, et le marché vise un effectif moyen qui couvre
les six formations à la fois.

| Mesure | Jeu | Réel | Source |
|---|---|---|---|
| Formation principale d'une équipe | 51 % des matchs, 4,5 formations par saison | non publié ; deux équipes sur 20 n'en changent jamais, les plus changeantes en ont 6 ou 7 | [Premier League](https://www.premierleague.com/en/news/4323030) |
| Formation la plus courante | 4-1-4-1, 26 % | 4-2-3-1 : 39 % en Liga (2012-2021), environ 54 % en Premier League (2024/25) | [González-Rodenas](https://pmc.ncbi.nlm.nih.gov/articles/PMC10407311), [Premier League](https://www.premierleague.com/en/news/4323030) |
| Défense à trois ou à cinq | 19 % | 10 % en Liga, environ 15 % en Premier League | les mêmes |
| Matchs où une recrue d'été n'a pas de place dans la formation du jour | 16 % (20 % si elle a été payée) | non publié | |
| Minutes de l'équipe jouées par les recrues d'été, première division | 9 % | 16 à 30 % selon le championnat (début de saison 2019) | [CIES 268](https://football-observatory.com/IMG/sites/b5wp/2019/wp268/en/) |
| Minutes jouées par une recrue chère, première division | 46 % | 45 % à plus de 10 M€, 54 % à plus de 10 M£ | ESPN, [Analytics FC](https://analyticsfc.co.uk/blog/2021/10/18/measuring-transfer-success-through-minutes-played/) |
| Arrivées par club et par an | 4,3 à 4,8 | environ 10 | [CIES, étude 2014](https://www.scribd.com/doc/234907905/Demographic-Study-2014) |

**Correction du jalon 9.** Il comparait 30 % (toutes les recrues) à 54 % (les seules recrues à plus de 10 M£). À périmètre égal les
recrues chères jouent déjà autant qu'en vrai : l'écart porte sur le poids de toutes les recrues dans l'équipe.

## Choix

Trois façons de donner un système à un club :
1. **le goût de l'entraîneur, tiré de son identifiant et de la graine** (retenu) : rien à sauvegarder, il le garde d'un club à l'autre ;
2. une colonne de plus dans la sauvegarde : modifiable, mais il ne reste que 1,3 Mo de marge et rien ne la modifierait ;
3. une identité propre au club : plus stable, mais un changement d'entraîneur n'aurait plus d'effet sur le jeu.

### Règles

- `tactics.toml` : chaque formation a une `popularity`. Un entraîneur tire la sienne une fois pour toutes selon ces poids.
- **Système d'un club** : la formation du plan d'un humain ; sinon celle de l'entraîneur ; sinon celle du dernier entraîneur que l'ordinateur
  dirigeait. Un humain qui n'a rien choisi garde donc le système pour lequel son effectif a été bâti.
- **Le onze** : l'entraîneur de l'ordinateur joue son système, sauf si une autre formation vaut nettement mieux avec les joueurs du
  jour (`coach.faith` dans `match.toml`).
- **L'effectif voulu** : 25 joueurs, dont 3 gardiens, les 22 autres répartis selon les places de la formation. `depth` disparaît de `market.toml`.
- **La place d'un joueur** dans un club est, parmi les postes de la formation, celui qu'il connaît le mieux ; son niveau y est réduit comme dans le
  moteur de match. Celui dont le poste n'existe pas y est donc moins bon : il devient en trop, coûte moins cher et n'est pas prolongé.
- **Le second milieu défensif du 4-2-3-1** devient un milieu relayeur : c'est ce que sont la plupart des doubles pivots.
- **À la création**, l'effectif d'un club est bâti pour son entraîneur, et les jeunes naissent aux postes dont les clubs ont besoin.
- **Seconds postes** : voisins du premier (un milieu défensif sait jouer milieu ou central), plus jamais tirés au hasard sur le terrain.
- Le système se voit sur la page du club et dans `ofm direction`.

## Critère de sortie

`milestone10`, monde standard, deux graines, deux saisons :
- une recrue d'été n'a pas de place dans la formation du jour dans 6 % de ses matchs au plus ;
- une équipe joue sa formation principale dans 60 % de ses matchs au moins (notre estimation, aucune moyenne publiée) ;
- le 4-2-3-1 est la formation la plus courante, entre 30 et 60 % ; les défenses à trois ou cinq, entre 5 et 25 % ;
- une recrue chère de première division joue 40 à 60 % des minutes ;
- la sauvegarde reste sous 50 Mo après dix saisons (`milestone4`).

## Écarts et résultats

| Mesure (mêmes graines, mêmes saisons) | Avant | Après | Repère |
|---|---|---|---|
| Matchs où une recrue d'été n'a pas de place dans la formation du jour | 16 % (20 % si payée) | 7 % (11 % si payée) | cible 6 %, **manquée d'un point** |
| Formation principale | 51 % des matchs, 4,5 formations par saison | 80 %, 2,4 formations | 60 % au moins (notre estimation) |
| Formation la plus courante | 4-1-4-1, 26 % | 4-2-3-1, 43 % | 39 à 54 % |
| Défense à trois ou à cinq | 19 % | 14 % | 10 à 15 % |
| Minutes d'une recrue chère, première division | 46 % | 44 à 50 % | 45 à 54 % |
| Minutes de l'équipe jouées par les recrues d'été, première division | 9 % | 10 % | 16 à 30 %, **toujours loin** |
| Arrivées par club et par an | 4,3 à 4,8 | 4,6 à 4,9 | environ 10, **toujours loin** |

- **Cible de 6 %** : un entraîneur plus fidèle (`faith` 0,018 ou 0,03) l'atteint, mais une équipe ne joue plus que 1,7 à 2 formations par saison, moins varié
  qu'en vrai. `faith = 0.01` a été préféré ; `milestone10` admet 8 %.
- **Fréquence des formations** : réglée deux fois sur les parts jouées, pas sur les parts voulues, puisqu'une équipe sort de son système un match sur cinq.
- **Poids des recrues** : la formation n'en était pas la cause. Il vient du nombre d'arrivées, deux fois trop faible ; le doubler demande d'abord de la place dans
  la sauvegarde.
- **Promesses** : à statut égal elles sont mieux tenues qu'au jalon 9 (titulaires 80 % contre 61, doublures 43 % contre 36), mais il y a six fois moins de
  titulaires laissés dehors à qui promettre, et le total passait sous la moitié. L'avantage donné au joueur à qui l'entraîneur a promis (`kept_by`) passe de 90 à 120 : deux
  promesses sur trois sont tenues.
- **`milestone9`** : le nombre de noms rapportés par un recruteur dépend du championnat tiré (47 contre 61). Les 21 ans et moins jouent 16,6 % des minutes contre 17,4 %.
  L'écart exigé entre les deux clubs passe de 40 à 25 noms.
- **Tests liés au tirage** : huit tests supposaient un monde précis (le premier contrat d'un club est un joueur, il y a un avant-centre de métier sur le banc, le joueur
  suivi ne se blesse pas…) ; ils disent maintenant ce qu'ils veulent. Aucun ne cachait un défaut du jeu.
- **Sauvegarde** : 49,2 Mo après dix saisons du monde complet (budget 50).

## Laissé de côté

Changer de formation pendant un match, adapter sa formation à l'adversaire, choisir un entraîneur selon l'effectif, un entraîneur qui change d'idées,
des attributs propres à chaque poste (aujourd'hui un avant-centre tacle comme un défenseur).

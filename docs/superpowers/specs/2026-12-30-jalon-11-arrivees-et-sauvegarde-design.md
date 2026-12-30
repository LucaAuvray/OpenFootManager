# Jalon 11 : une sauvegarde allégée, deux fois plus d'arrivées

## But

Un club renouvelle un tiers de son effectif chaque année, comme en vrai. Pour en avoir la place, la sauvegarde cesse de garder en activité
des centaines de milliers de joueurs que plus personne n'appellera.

## Ce qui ne va pas aujourd'hui

**La sauvegarde.** Monde complet, dix saisons : 48,65 Mo pour un budget de 50. Les personnes en font 47 %. 503 000 joueurs sans club y sont
encore « en activité », avec tous leurs attributs : 11,5 Mo, 23 octets chacun, contre 10 pour un retraité. La règle ne fait arrêter que ceux
de 28 ans et plus, deux ans après leur dernier contrat ; un joueur qui n'a jamais signé attend ses 34 à 40 ans. Changer le rangement des
colonnes ou le niveau de compression ne gagne presque rien (essayé : 4 % au mieux, trois fois plus lent).

**Les arrivées** (monde standard, 2028-2030).

| Mesure | Jeu | Réel | Source |
|---|---|---|---|
| Arrivées par club et par an | 4,8 en première division, 4,6 ailleurs | environ 10 | [CIES, étude 2014](https://www.scribd.com/doc/234907905/Demographic-Study-2014) |
| Recrues de l'année dans l'effectif au 1er octobre, première division | 16 % | 44,8 % en moyenne sur 31 pays en 2017, 31 % en Allemagne, 33 % en Angleterre | [CIES, rapport 29](https://football-observatory.com/IMG/sites/mr/mr29/en/) |
| Minutes jouées par les recrues d'été, première division | 11,5 % | 16 à 30 % selon le championnat | [CIES 268](https://football-observatory.com/IMG/sites/b5wp/2019/wp268/en/) |
| Durée moyenne d'un contrat signé | 3,1 ans en première division, 1,7 ailleurs | un peu moins de deux ans | [FIFPRO 2016](https://fifpro.org/en/articles/2019/11/mens-football-global-report-2016) |
| Part des arrivées : libres, achats, prêts | 55, 32, 13 % | 64, 22, 14 % (transferts internationaux de l'été 2023, retours de prêt mis à part) | [FIFA, par CGTN](https://news.cgtn.com/news/2023-09-09/Records-set-in-2023-mid-year-transfer-window-FIFA-report-1mXkeCtDOk8/index.html) |

Cause : un club ne recrute que pour remplacer, et presque personne ne part. Il prolonge tous ceux qui valent encore leur place, jusqu'à
22 joueurs sur 25 : il ne lui reste que trois places.

## Choix

**Alléger.** Trois façons : moins de personnes au départ (contraire à SPEC §3), une compression plus forte (gain faible, écriture plus lente),
ou **des joueurs qui arrêtent quand ils n'ont plus de club** (retenu : c'est aussi ce qui se passe en vrai).

- Un joueur sans club depuis deux ans arrête, quel que soit son âge.
- Un joueur qui n'a jamais signé n'a pas de date de départ : à chaque passage, deux fois par an, un sur quatre arrête. Les deux tiers ont
  arrêté au bout de deux ans, sans vague unique.
- Un retraité sans aucune carrière (ni contrat, ni match) ne garde que son nom, sa naissance et son pays.

**Doubler les arrivées.** Quatre leviers essayés un par un : durées plus courtes seules (7 arrivées, mais des contrats de 1,2 an en bas),
seuils de niveau plus sévères à la prolongation (presque sans effet), argent restant réparti entre les places vides (sans effet une fois le
reste réglé), et **places réservées aux recrues** (retenu) :

- `newcomers = 9` dans `data/market.toml` : quand il prolonge, un club s'arrête à 25 - 9 joueurs, les meilleurs d'abord.
- `years_by_level` un peu plus court : un contrat moyen dure 2,3 ans en première division et 1,35 ailleurs. Les contrats du monde de départ
  suivent la même règle au lieu de durer jusqu'à cinq ans partout.
- Un club préfère davantage un joueur libre (note de moment 36 au lieu de 15) : sinon, 40 % des arrivées seraient payantes.
- Un joueur libre est jugé sur ce qu'il donne aujourd'hui : la note de valeur est la plus haute de 22 à 29 ans et ne compte plus son potentiel.
  Le potentiel et la jeunesse ne valent que pour un achat, qu'on peut revendre. Sans cela, les effectifs rajeunissaient d'année en année
  (24,4 ans alignés hors première division après six saisons, contre 26,0 avant).
- Un club ne cède plus un joueur, même en trop à son poste, s'il lui en reste 18 ou moins : c'est une feuille de match. Seule une clause
  libératoire peut l'y forcer.

Mesuré une fois tout réglé, sur deux graines : 9,2 et 9,4 arrivées par club et par an, dont 64 % de joueurs libres, 24 % d'achats et 11 % de prêts ;
21 à 23 % des minutes pour les recrues d'été ; joueurs alignés de 27,4 ans en première division (27,2 en moyenne dans 53 premières divisions,
[CIES 434](https://football-observatory.com/IMG/sites/b5wp/2023/wp434/en/)).

## Critère de sortie (`milestone11`)

Monde standard, deux graines : 8 à 12 arrivées par club et par an ; recrues d'été : 16 à 30 % des minutes en première division ; moins de
joueurs sans club que sous contrat. Sauvegarde du monde complet après dix saisons : sous le budget de 50 Mo (`milestone4`), avec une vraie marge.

## Hors périmètre

Retours de prêt plus nombreux, clubs relégués qui gardent des salaires trop lourds (18 joueurs, déjà le cas avant), négociation d'un joueur
qui va au bout de son contrat pour partir libre.

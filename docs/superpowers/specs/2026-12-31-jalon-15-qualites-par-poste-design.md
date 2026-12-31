# Jalon 15 : des qualités selon le poste

Date : 2026-12-31. Décidé sans questions de règles, à la demande de l'utilisateur : reproduire le football réel, choisir, puis
signaler les choix. Accord donné sur le sujet (« les qualités selon le poste »).

## 1. Le défaut

Le générateur tire les 25 qualités d'un joueur de champ autour de son niveau, sans regarder son poste : à niveau égal, un
attaquant tacle comme un défenseur central, et un défenseur tire comme un attaquant. Même chose pour la taille, tirée entre 165
et 195 cm pour tous. La progression renforce la plus faible de deux qualités : elle effacerait tout profil avec les années. Le
niveau est la moyenne simple des 25 qualités, si bien qu'un point de tacle vaut autant chez un attaquant que chez un défenseur.

Le moteur de match a sa part. Mesure sur 400 000 matchs entre équipes de même niveau, qualités tirées au hasard, régression de
l'écart de buts sur chaque qualité à chaque poste (en millièmes de but par point) :

| Poste | Un point partout | Ce qui compte | Ce qui ne compte pas |
|---|---|---|---|
| gardien | 72 | arrêts (70) | prise de balle, sorties |
| défenseur central | 15 | anticipation, tacle, placement | **marquage (-0,6)** |
| latéral | 18 | anticipation, accélération | marquage, passe |
| milieu défensif | 39 | anticipation, placement, tacle | marquage, **passe (1,3)** |
| milieu central | 52 | anticipation, accélération | passe (1,7) |
| ailier | 100 | accélération, tir, dribble | |
| attaquant | 62 | tir, accélération | |

Un recruteur avisé n'achèterait que des ailiers et un gardien. Dans le vrai football, un bon marqueur gêne, et un bon passeur
trouve les intervalles.

## 2. Ce que disent les sources

- Taille : gardiens 188,8 cm, milieux 179,1 cm, tous joueurs 182,1 cm (CIES, 31 premières divisions, 2009-2016) ; défenseurs
  centraux autour de 188 cm en 2025, ailiers les plus petits (Driblab, cinq grands championnats).
- Course : les joueurs de côté atteignent les vitesses les plus hautes, les milieux courent le plus, les centraux le moins
  (revues de la recherche ; les tableaux des articles n'ont pas pu être lus).
- Aucune table publiée et lisible des gestes par poste n'a été trouvée : les besoins de chaque poste sont **nos** estimations,
  confrontées à notre moteur. Aucune valeur ne vient d'un jeu.

## 3. Choix

**Une seule table, `[positions.needs]` (`data/match.toml`)** : ce que chaque poste demande de chaque qualité, de 0 à 9. Elle sert à
tout, pour que rien ne se contredise :

- le **niveau** d'un joueur est la moyenne de ses qualités pesées par les besoins de son meilleur poste ;
- le niveau à un autre poste est la même moyenne avec les besoins de cet autre poste, moins sa méconnaissance ;
- le **profil** d'un poste s'en déduit : une qualité s'écarte du niveau de `specialised` × (besoin − besoin moyen pesé). La
  moyenne pesée des écarts est nulle, donc un attaquant et un défenseur de niveau 12 sont vraiment de même niveau ;
- la **progression** renforce la qualité la plus en retard sur ce profil : le profil survit aux années.

Autres solutions écartées : garder la moyenne simple et n'ajouter que des écarts (un point inutile vaudrait autant qu'un point
utile, et un vrai joueur importé serait mal jugé) ; deux tables, besoins et écarts (deux vérités à tenir d'accord).

**La taille** suit le poste : `[positions] height`, plus ou moins 12 cm, plus souvent près du milieu.

**Le moteur** : trois effets, chacun comparant deux joueurs, pour que rien ne dérive avec le niveau :

- `marking` : au moment du tir, la gêne du défenseur le plus proche grandit avec son marquage, moins la façon dont le tireur protège sa balle ;
- `lapse`, `lapse_step` : un défenseur s'éloigne moins de sa place quand son marquage dépasse les appels de l'homme qu'il suit ;
- `precision` : le risque qu'un adversaire coupe une passe dépend de sa lecture du jeu, moins la qualité de passe du passeur.

Puis les réglages existants sont recalés sur les mêmes cibles réelles.

## 4. Critères

1. À la création et après cinq saisons, à niveau égal : les centraux taclent et marquent mieux que les attaquants d'au moins 4 points,
   les attaquants tirent mieux que les centraux d'au moins 4 points, les ailiers sont plus rapides et les centraux plus grands.
2. Le niveau moyen d'un effectif ne dépend pas du poste.
3. En match, les qualités les plus demandées à un poste valent plus que les moins demandées, et mettre des attaquants de même
   niveau en défense coûte des points.
4. Toutes les cibles déjà tenues le restent (buts, tirs, passes, marché, progression, sauvegarde sous 50 Mo, budgets de temps).

## 5. Résultats

Ce qui n'a pas marché, et pourquoi :

- faire peser le marquage sur toute la gêne du porteur, ou sur le contrôle du receveur, ne changeait rien : le porteur choisit une autre action quand il se
  sait gêné. L'effet n'existe que là où le joueur ne peut plus choisir, au moment du tir ;
- compter la passe contre un 10 fixe faisait monter les buts avec le niveau (3,2 par match au plus haut niveau, contre 2,4 avant). Contre
  l'adversaire, plus de dérive (3,3, 2,6 et 2,5 buts aux niveaux 6, 13 et 17, contre 3,2, 2,5 et 2,4 avant) ;
- un bon passeur ne se fait pas couper moins de passes : il en tente de plus difficiles. Ce qui change, ce sont les occasions (+12 % de buts attendus
  quand les défenseurs centraux et les milieux passent de 6 à 18 en passe ; aucun effet avant).

Valeur d'un point partout, en millièmes de but (régression sur 160 000 matchs) : central 34 (15 avant), latéral 36 (18), milieu défensif 58
(39), milieu central 66 (52), ailier 94 (100), attaquant 68 (62). Attaquants alignés en défense à niveau égal : 7 % de buts attendus de plus pour
l'adversaire ; centraux alignés devant : 8 % de buts attendus en moins.

Dans le monde (`milestone15`, deux graines, à la création puis cinq saisons plus tard) : tacle +5,0 à 5,2 et marquage +5,7 à 5,9 pour un
central sur un attaquant, tir +5,3 à 5,6 pour l'attaquant, vitesse +3,0 à 3,4 pour l'ailier, 9,6 à 9,9 cm de plus pour le central ; le niveau d'un
poste ne s'écarte pas de plus de 0,3 niveau de celui de l'effectif.

Deux recalages rendus nécessaires, et une règle corrigée :

- **vestiaire** : les mécontents étaient tombés à 1,9 % (déjà 2,1 % au jalon 14, pour 4 % visés) et les promesses de temps de jeu étaient rompues une fois sur
  deux. Un joueur accepte moins bien de ne pas jouer, et l'entraîneur favorise davantage celui à qui il a promis : 2,6 %, deux promesses tenues sur trois ;
- **vétérans** : 95 des 3 000 meilleurs joueurs étaient sans club, surtout des plus de 33 ans qui attendaient deux ans avant d'arrêter. Dans ses quatre
  dernières années de carrière, un joueur attend maintenant six mois : il en reste 33 à 52.

Le niveau d'un gardien repose surtout sur ses arrêts : il varie davantage d'une année à l'autre (2,6 niveaux au plus, 1,4 pour un joueur de champ, mesuré
sur dix saisons). `milestone4` accepte donc 2,9 pour un gardien et garde 2,5 pour les autres.

La sauvegarde du monde complet pèse 46,6 Mo après dix saisons (45,1 au jalon 14).

## 6. Hors périmètre

Pied fort selon le côté, rôles avec leurs propres besoins, entraînement à un nouveau poste, vrais joueurs (prochain chantier :
import d'un contenu séparé).

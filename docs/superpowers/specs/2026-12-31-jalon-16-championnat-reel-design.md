# Jalon 16 : un championnat réel

Date : 2026-12-31. Demandé par l'utilisateur : à terme, simuler une saison réelle avec les vraies équipes et les vrais joueurs (qualités,
mensurations, pays, biographie). Accord donné sur le premier pas : un championnat complet, dans un contenu séparé, hors du dépôt.

## 1. Ce qui manque

Un contenu sait déjà donner un pays, ses divisions, ses clubs et ses joueurs. Pour jouer une **vraie** saison, il lui manque :

| Manque | Effet aujourd'hui |
|---|---|
| un calendrier donné | les dates et les affiches sont tirées au sort |
| des pays sans championnat | un joueur dont le pays n'est pas dans le monde reçoit la nationalité d'un pays inventé |
| des effectifs fermés | le jeu ajoute des inconnus aux postes qu'il juge vides, même à un club de 28 joueurs |
| un mercato déjà fait | les effectifs donnés sont ceux d'après l'été, et le jeu en refait un dès le 1er juillet |
| un entraîneur, un classement passé | l'entraîneur est inventé ; les places européennes viennent d'une saison inventée |
| un joueur à nom unique | prénom et nom sont tous deux obligatoires |
| de quoi savoir le niveau | personne ne publie librement le niveau d'un joueur : il faut l'estimer |

## 2. Sources

Mesuré le 31/12/2026 sur une première division de 18 clubs :

| Source | Licence | Ce qu'elle donne |
|---|---|---|
| openfootball | CC0 | calendrier complet avec dates, résultats des saisons passées |
| Wikipédia en anglais | CC BY-SA 4.0 | effectifs du moment (24 à 30 joueurs par club), carrière de chacun : clubs, années, matchs, buts, sélections |
| Wikidata | CC0 | le championnat de 594 des 618 anciens clubs, le nom des pays |

450 joueurs sur 481 ont une date de naissance, un poste et une carrière. On relève des **faits** (dates, clubs, matchs, buts), jamais un texte ;
le contenu produit cite ses sources. Aucune note, valeur ou estimation d'un jeu ou d'un site d'évaluation n'est lue.

Écartés : les sites de statistiques et de valeurs marchandes, dont les conditions interdisent la copie.

## 3. Choix

### Format des contenus (tout est facultatif, le format reste 1)

- `fixtures.csv` : `nation`, `division`, `round`, `date`, `home`, `away`. Le calendrier de la **première** saison d'une division, au complet : chaque
  équipe reçoit chaque autre autant de fois que le profil le demande. Les saisons suivantes sont planifiées comme avant. La date
  donnée fait foi, même un jour que notre calendrier laisserait libre ; seul un match trop près d'un autre est déplacé, par la règle de repos qui existe
  déjà.
- `countries.csv` : `code`, `name`, `strength`. Les pays inventés prennent ces noms et ces codes, le plus fort d'abord ; ceux qui restent
  entrent dans le monde **sans championnat**. Ils n'ont ni club, ni saison, ni sélection : ils donnent leur nationalité.
- `players.csv` : `first_name` peut être vide. Un club à qui l'on donne 18 joueurs ou plus n'en reçoit pas d'inventés, sauf pour avoir deux
  gardiens.
- `clubs.csv` : `coach_first`, `coach_last`, `coach_birth`, `coach_nationality`, et `last_season`, son rang la saison passée dans la première division.
- `nations/*.toml` : `transfers_from`, une date avant laquelle ses clubs n'achètent, ne vendent ni ne prêtent.

### Un relevé, à part du moteur

Une crate `ofm-gather`, connue de la seule CLI : `ofm contenu relever <releve.toml> --vers <contenu>`. Elle lit les sources, garde tout ce qu'elle
lit dans un cache, puis écrit `players.csv` et `fixtures.csv`. Le reste du contenu s'écrit à la main. Elle demande les pages par `curl`, présent sur
Windows, macOS et Linux : aucune dépendance réseau n'entre dans le projet. Une requête à la fois, et l'attente que le serveur demande.

Le dépôt n'a **aucun nom réel** : le relevé (`releve.toml`, qui nomme les clubs, les pages et les championnats) reste avec le contenu. Les
tests lisent des pages inventées.

### Estimer un niveau à partir de faits

En dixièmes de niveau, sur l'échelle des clubs inventés.

1. **La force d'un club** vient de ses résultats : une note par équipe, en buts, qui explique au mieux les écarts de score des dernières saisons,
   les récents comptant plus. Un but d'écart vaut 16 dixièmes de niveau, mesuré sur notre moteur. La moyenne de la division est celle qu'aurait une
   division inventée du même rang.
2. **Chaque passage en club** dit quelque chose du joueur : le niveau de ce championnat, corrigé par la part des matchs qu'il y a joués, puis par
   l'âge (il a progressé ou décliné depuis). Un passage compte d'autant plus qu'il est long et récent.
3. **Les sélections** sont un autre indice, selon la force du pays et le nombre de matchs.
4. **Les buts** d'un attaquant, comparés à ce qu'on attend à son poste, règlent son niveau un peu, son tir davantage.
5. Les niveaux d'un club sont décalés ensemble pour que son meilleur onze ait la force trouvée en 1 : la hiérarchie des clubs vient des résultats,
   celle des joueurs de leur carrière.
6. **Le potentiel** vient de l'âge, et de l'avance qu'un jeune a sur les joueurs de son âge.

C'est une estimation honnête, pas une vérité : elle voit bien un titulaire et un remplaçant, un buteur et un attaquant muet ; elle distingue mal deux
défenseurs titulaires du même club. Chaque valeur se corrige à la main dans `corrections` du relevé, avec sa raison.

## 4. Hors périmètre

Contrats et salaires réels (aucune source libre) ; joueurs des autres pays ; sélections des pays sans championnat ; compositions et minutes match par
match ; mise à jour en cours de saison ; blasons, photos et maillots (droits d'auteur et marques).

## 5. Critère de sortie

- **Dans le dépôt, sur un contenu inventé** : chaque match donné se joue à sa date ou est déplacé pour une raison connue ; aucun inconnu dans un
  effectif fermé ; aucun transfert avant la date ; chaque nationalité donnée est la bonne ; même graine, même monde.
- **Sur le championnat réel, hors du dépôt** : sur vingt graines, la corrélation de rang entre le classement moyen simulé et la force réelle des
  clubs dépasse 0,9 ; le meilleur club réel est champion plus souvent que tout autre ; aucun joueur donné ne manque.

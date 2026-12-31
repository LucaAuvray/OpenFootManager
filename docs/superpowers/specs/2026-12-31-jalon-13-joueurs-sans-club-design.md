# Jalon 13 : les bons joueurs ont un club

## But

En vrai, une fois le marché d'été fermé, presque aucun très bon joueur n'est sans club : fin août 2024, le joueur libre le mieux coté valait
environ 30 M£ ([SportBible](https://www.sportbible.com/football/premier-league/top-10-valuable-free-agents-transfer-829836-20240830)). Aucune étude
trouvée ne donne la part de l'élite sans club : la cible (1 % des 1 000 meilleurs) est la nôtre.

## Ce qui n'allait pas

Monde standard, graine 42, joueurs sans club au 5 septembre :

| Parmi les meilleurs | 2027 | 2028 | 2029 |
|---|---|---|---|
| 320 | 40 | 72 | 81 |
| 1 000 | 95 | 183 | 216 |
| 3 000 | 188 | 360 | 411 |

Sept causes, trouvées en suivant les joueurs un par un :

1. **Un plafond aveugle.** Un club cessait de prolonger dès 16 joueurs engagés pour la saison suivante : 218 des 220 bons joueurs en fin de contrat
   partaient pour cela, dont 150 parmi les cinq meilleurs de leur club.
2. **Les remplaçants servis d'abord.** Prolongés plus tôt dans l'année, ils prenaient la place et le salaire des titulaires.
3. **Des salaires de référence trop hauts.** Les clubs payaient 63 % de la référence en moyenne, mais un joueur en exigeait 90 % au moins.
4. **Des joueurs libres invisibles**, parce que meilleurs que la fourchette cherchée.
5. **Un niveau visé trop haut.** Le club calculait comme si ses 25 joueurs se valaient ; les cadres coûtent bien plus cher.
6. **Trop de gardiens au sommet** (20 % des 320 meilleurs pour 12 % des places) : leur niveau est la moyenne de quatre attributs seulement.
7. **Un monde qui progresse à budget fixe** : les jeunes de 15 et 16 ans avaient trop de marge.

## Choix

Un plafond qui ne vaut plus que pour le banc, une réserve pour qui n'a pas répondu, une courbe des salaires recalée sur ce que les clubs paient
vraiment, des joueurs libres vus de tous, un niveau visé qui compte l'écart entre cadres et remplaçants (`spread`), des gardiens moins hasardeux.

Seules, ces corrections faisaient tomber les arrivées à 6 ou 7 par club et par an, sous la cible du jalon 11 : des clubs qui gardent mieux recrutent moins.
Mesuré un levier à la fois, ce qui les a ramenées à 9 :

- un club qui paie plus que son budget vend d'abord, même avec un effectif court : sinon il ne peut plus signer personne ;
- un club qui a de la place salariale cherche mieux que son niveau : son effectif trié au mérite, il n'avait plus besoin de personne ;
- un titulaire qui ne vaut pas le meilleur tiers d'un effectif de ce niveau n'est pas prolongé, sauf s'il est l'un des cinq meilleurs du club ;
- la moitié de la durée possible pour ceux sur qui le club ne bâtit pas ;
- `newcomers` à 12 au lieu de 9 (0,4 arrivée de plus par club et par an).

Un joueur libre demande aussi un peu moins (`free`) : la moitié en moins de joueurs sans club parmi les 3 000 meilleurs. Essayés et écartés, faute
d'effet mesurable : plus d'argent pour les salaires ou les transferts, titulaires vendus moins cher. Moins compter le prix dans l'intérêt pour un joueur
raréfie les arrivées. Faire réfléchir les clubs plus souvent aide un peu (0,3 arrivée), au prix de journées plus longues.

## Mesuré

| | Avant | Après |
|---|---|---|
| Sans club parmi les 1 000 meilleurs, septembre 2029, graine 42 | 216 | 1 |
| Le même chiffre après dix saisons | non mesuré | 13, au plus haut |
| Arrivées par club et par an, graines 1 et 2 | 9,2 et 9,4 | 8,9 et 8,7 |
| Minutes aux recrues d'été, première division | 21 à 23 % | 18 et 17 % |
| Joueurs mécontents, mars 2029, graine 1 | 2,1 % | 2,0 % |
| Sauvegarde du monde complet après dix saisons | 43,8 Mo | 44,5 Mo |

## Critère de sortie (`milestone13`)

Monde standard, deux graines, chaque 5 septembre de 2027 à 2031 : au plus 3 des 320, 10 des 1 000 et 90 des 3 000 meilleurs joueurs sans club.
`milestone11` tient toujours.

## Limites connues

- Plus de clubs paient plus que leur budget de salaires. En septembre 2032, graine 1 : 34 % en première division (10 % avant), 56 % en deuxième
  (37 %), 52 % en troisième (46 %), 62 % en quatrième (54 %). Garder ses titulaires coûte cher.
- Des effectifs encore courts en bas, comme avant : 22,8 joueurs en moyenne en quatrième division, 29 % des clubs sous 22 (40 % avant).
- Pas de résiliation négociée, et les exigences ne suivent pas le marché d'une année à l'autre.

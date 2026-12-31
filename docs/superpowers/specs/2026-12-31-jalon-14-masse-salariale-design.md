# Jalon 14 : un club paie ce que son budget permet

## But

En vrai, les salaires prennent 64 % des revenus des cinq grands championnats et 93 % en deuxième division anglaise
([Deloitte](https://www.deloitte.com/uk/en/about/press-room/deloittes-annual-review-of-football-finance)), et un club qui descend se déleste en un été : la
masse salariale de Southampton est passée de 122 à 81 M£ ([Swiss Ramble](https://swissramble.substack.com/p/southampton-finances-202324)). Aucune étude trouvée ne
dit combien de clubs dépassent leur budget : la cible est la nôtre.

## Ce qui n'allait pas

Monde standard, graine 1, code du jalon 13. En septembre 2031, 27 % des clubs payaient plus de 5 % au-dessus de leur budget, et le pire 3,6 fois son
budget. Parmi les clubs descendus depuis un an, 34 % dépassaient de plus de 5 % sur les cinq premiers étés. Causes, trouvées en suivant les clubs et
les joueurs un par un :

1. **Des joueurs trop chers que personne n'appelle.** Trois sur quatre ne recevaient aucune offre de l'été : un club n'étudiait pas un joueur gagnant
   bien plus que ce qu'il paie, et le club trop lourd ne prêtait pas ses cadres.
2. **Des prolongations en cours de saison.** Le nouveau salaire se paie dès le lendemain ; le club ne regardait que le budget de la saison suivante.
   La part des clubs qui dépassent augmentait ainsi de septembre à juin, jusqu'à doubler.
3. **Un effectif bloqué à 18 joueurs.** Un club trop lourd n'avait pas le droit de vendre sous 18, et n'avait pas de quoi recruter au-dessus.
4. **Des sponsors perdus d'un coup.** Un relégué repartait avec les seuls sponsors de sa nouvelle division.

## Choix

- **Le prêt avec partage du salaire.** Un club qui dépasse son budget prête ses joueurs trop bons ou trop chers pour lui, quels que soient leur âge et
  leur statut, et paie ce que l'emprunteur ne paie pas. Il les signale : les autres les étudient alors sans regarder ni leur salaire ni leur prix. La
  règle est la même pour un manager humain qui emprunte (`lends`). Un joueur en dernière année de contrat ne se prête pas, mais il est signalé aussi : il
  peut accepter moins d'un meilleur club. Ne pas le signaler coûte un point de dépassements de plus, sur cinq graines.
- **Une augmentation attend.** Tant qu'il reste plus de six mois de contrat, un club ne prolonge que s'il peut payer l'augmentation tout de suite. Après,
  il prolonge comme avant : les autres peuvent lui prendre le joueur.
- **Vendre avant d'acheter.** Un club trop lourd peut descendre à 15 joueurs ; il se complète en quelques jours, comme tout club sous 18.
- **Des sponsors qui partent moins vite.** Un relégué garde au moins 65 % de ses revenus commerciaux l'année de la descente (`loyalty_down`). Ceux de
  Southampton sont passés de 18,4 à 12,6 M£ (Swiss Ramble, même article).

Chaque choix annulé seul, part des clubs qui dépassent de plus de 5 %, de 2029 à 2031, graine 1 (3,8 % et 7,1 % avec tous) :

| Sans | Tous les clubs | Relégués |
|---|---|---|
| le prêt des joueurs trop chers | 7,5 % | 18,6 % |
| l'augmentation qui attend | 12,9 % | 28,3 % |
| l'effectif à 15 | 6,0 % | 10,7 % |
| les sponsors qui restent | 5,1 % | 20,4 % |

Essayés et écartés, faute d'effet mesurable : proposer seulement ce qu'il faut pour revenir au budget, brader davantage quand on dépasse beaucoup, baisser
les salaires de 40 ou 45 % à la descente au lieu de 35 %. Rompre des contrats n'a pas été nécessaire.

## Mesuré

| Graine 1 | Avant | Après |
|---|---|---|
| Clubs à plus de 5 % au-dessus du budget, 2029 à 2031 | 21,9 % | 2,2 % |
| Clubs à plus de 25 % | 3,0 % | 0,3 % |
| Relégués à plus de 5 %, cinq étés | 34,1 % | 4,2 % |
| Relégués à plus de 25 %, cinq étés | 8,5 % | 0,3 % |
| Arrivées par club et par an | 8,9 | 10,4 |
| dont prêts | 13 % | 19 % |

Salaires sur revenus : 64 % en première division, 71 à 73 % ailleurs. Sur cinq graines, 2,2 à 4,1 % des clubs dépassent de plus de 5 %. Sur dix ans, avec
une version très proche du code final, la part des clubs à plus de
5 % monte à 5,6 % en 2032 puis redescend à 2,4 % en 2037.

## Critère de sortie (`milestone14`)

Monde standard, deux graines, chaque 5 septembre de 2027 à 2031 : au plus 6 % des clubs paient plus de 5 % au-dessus de leur budget, et 1,5 % plus de 25 % ;
parmi les clubs descendus depuis un an, 12 % et 3 %. `milestone3` accepte qu'un club vienne de vendre jusqu'à trois joueurs, le temps de les remplacer.

## Limites connues

- Quelques clubs restent très au-dessus de leur budget après deux descentes de suite : leurs joueurs ne trouvent pas preneur.
- Le relégué garde le salaire qu'il paie sur un prêt jusqu'à la fin de la saison, même s'il se redresse avant.
- Pas de résiliation négociée, et les exigences ne suivent pas le marché d'une année à l'autre.

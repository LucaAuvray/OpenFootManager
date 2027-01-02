# Jalon 21 : un sixième championnat réel

But : jouer la saison 2026-27 d'un sixième pays, ses trois premières divisions, avec ses vraies règles. Comme pour les
cinq premiers, les données réelles restent hors du dépôt ; ici, seulement ce que le jeu ne savait pas dire. Tout est
facultatif : sans ces clés, une graine donne exactement les mêmes résultats qu'avant.

## Ce que ce pays demande

| Règle | Ce que le jeu faisait | Ce qu'il apprend |
|---|---|---|
| Troisième division en deux phases : deux groupes de dix, puis une poule de montée de huit et deux poules de maintien de six | un championnat par groupe, du début à la fin | `second_stage` dans le profil, `stages` dans le calendrier |
| La poule de montée part de zéro, les autres avec un nombre de points selon leur rang | un classement part de zéro, moins les points retirés | `second_stage.points` |
| Coupe de la ligue réservée à huit clubs : les six premiers de la première division de la saison passée, les deux premiers de la deuxième, dans un tableau fixe | une coupe de la ligue ouverte à des divisions entières, au tirage | `league_cup.best = [6, 2]` avec `bracket` |
| Ses demi-finales et sa finale la même semaine | au moins huit jours entre deux tours | un tour de tableau commence dès que le précédent est joué |
| Coupe nationale : les clubs engagés en Europe entrent au tour des 32 | la clé `continental_round` seulement dans la coupe de la ligue | la même clé dans `cup` |
| Coupe nationale : le club de la plus basse division reçoit au premier tour seulement | à tous les tours, ou à aucun | `lower_tier_home_until` |
| Cartons jaunes : un match au 5e, au 9e, au 12e, au 14e, puis tous les deux | un premier palier, puis un pas fixe | `discipline.shortest_step` |
| Supercoupe et fin de la coupe de la ligue chacune dans son stade | toutes les finales au stade national | `supercup_stadium`, `league_cup_stadium` dans le pays du contenu |

## Choix

- **La seconde phase est une compétition à part.** Chaque poule est une compétition du pays, d'une nouvelle sorte, créée avec le
  monde et ouverte vide à chaque saison. Ses participants et ses matchs naissent le jour où le dernier groupe finit. L'autre voie, tout
  mettre dans le championnat du groupe, ne tient pas : une poule mêle deux groupes.
- **Qui va où est écrit en entier** : chaque poule liste ses places, `[groupe, rang]`. Pas d'algorithme de répartition à nommer, et un
  contrôle simple : chaque place de la division une fois et une seule.
- **Points de départ** : une liste dans l'ordre de la division après la première phase : le rang dans le groupe, puis les points, la
  différence de buts et les buts entre clubs de même rang.
- **Le championnat reste celui du groupe.** La division d'un club, son objectif et ses recettes se lisent toujours là. Son bilan
  n'est écrit qu'à la fin de la seconde phase : sa place est celle du groupe, son sort (montée, barrage, maintien) celui de sa
  poule. Le reste du jeu lit donc les mêmes bilans qu'avant.
- **La première poule décide** : les montées et les sièges de barrage de la division s'y comptent. Son premier est le champion.
- **Une seule division en deux phases, la dernière du pays.** Des descentes demanderaient de dire quelle poule les donne ; aucun pays
  du jeu n'en a besoin.
- **Égalité parfaite en première phase** : tirage au sort, même si le pays joue un match d'appui. Il faudrait une date entre les deux
  phases pour un cas que cinq critères rendent presque impossible. La seconde phase garde le match d'appui.
- **Coupe réservée** : les numéros suivent les divisions, puis les places de la saison passée, sans équipe réserve. La première saison les
  prend dans `cup_rank` (`clubs.csv`) ; ce qui manque va aux mieux classés connus, puis aux plus réputés de la division.
- **Coupe nationale avec clubs européens** : comme pour la coupe de la ligue, les participants sont fixés au premier tirage, une fois la
  saison continentale ouverte. Personne n'est exempté d'office au premier tour : les derniers appariés du tirage passent.
- **Un tour de tableau sans attendre** : rien à tirer au sort, donc les matchs naissent le lendemain du tour précédent si la semaine habituelle
  n'y est pas. Il faut le repos minimum entre les deux dates.

## Hors du périmètre

- Les quatre descentes de la dernière division : il n'y a pas de division en dessous.
- La remise à zéro des cartons jaunes entre les deux phases n'est exacte que pour ceux qui n'ont pas encore cinq cartons ; les autres
  repartent aussi de zéro, alors que la vraie règle garde leur compte.
- Cinq équipes réserves au plus en deuxième division, et les joueurs formés localement.
- Le nouveau format de la coupe de la ligue, à vingt-six clubs, voté dans son principe pour la saison d'après.

## Critère de sortie

`crates/ofm-sim/tests/milestone21.rs`, sur un pays inventé qui a toutes ces règles : plusieurs saisons finissent, les divisions
gardent leur taille, chaque poule a ses clubs et ses points de départ, la première phase finit avant la seconde et la seconde avant les
barrages, montées et barrage viennent de la première poule, la coupe de la ligue a ses huit clubs et son tableau, les clubs européens
entrent au bon tour, les finales ont leurs stades, et deux exécutions donnent le même monde.
`crates/ofm-content/tests/milestone21.rs` : les stades et `cup_rank` lus, écrits et refusés où il faut. Hors du dépôt : les trois
divisions du pays, leurs clubs, leurs joueurs et leur calendrier.

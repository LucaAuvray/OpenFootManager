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
  saison continentale ouverte. Personne n'est exempté d'office au premier tour : les derniers appariés du tirage passent. Au tour
  où ils entrent, deux clubs européens peuvent se rencontrer, comme cette saison au vrai quatrième tour ; dans la coupe de la ligue, le
  jeu continue de les séparer.
- **La direction juge la place dans le groupe**, comme avant : un club qui manque la poule de montée de peu, puis gagne la sienne, garde le
  jugement de sa première phase. L'objectif annoncé en début de saison parle de ce classement-là.
- **Clubs européens et supercoupe** : `continental_round` et `supercup_round` ne vont pas ensemble, un club ne peut pas entrer à deux tours.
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

## Résultats

Dans le dépôt, le critère tient sur huit saisons. Sans les nouvelles clés, calendriers, effectifs, comptes et transferts d'une saison et
d'un mois sont ceux d'avant, sur le pays de démonstration comme sur les cinq pays réels déjà faits. Les deux empreintes changent avec le
numéro du format et les clés nouvelles des règles.

Hors du dépôt, avec le contenu réel :

- aucun des 1 584 joueurs donnés ne manque ; aucun en double avec les cinq autres pays ;
- sur seize graines, le calendrier de la première division se joue à 302 matchs sur 306 à sa vraie date, les autres un ou deux jours à côté, pour
  le repos autour de la coupe de la ligue ;
- six saisons sur deux graines : tailles constantes, aucune réserve en coupe ni au-dessus de son club ;
- les six pays réels jouent ensemble : une saison en dix secondes, 3,8 Mo après six saisons ;
- quatre des cinq places européennes sont les vraies. Le deuxième du championnat passe par un tour préliminaire, alors qu'il est entré
  directement en phase de ligue : il y a reçu la place libre du tenant de la deuxième coupe, qui va au meilleur coefficient. Le jeu a cette
  règle, mais les coefficients des clubs y sont inventés, et un autre la reçoit. Un contenu ne peut pas encore les donner ;
- corrélation de rang avec le niveau sur seize graines : 0,95 en première division, **0,59** en deuxième, 0,83 et 0,93 dans les groupes de la
  troisième. Les dix-huit clubs de la deuxième tiennent en un point de niveau, et un joueur sur trois y est peu connu.

Seul dans un petit monde, le pays a le rang de force 1 : ses clubs y gagnent trois à quatre fois trop. Avec les cinq autres, ou dans un monde
complet, il est septième et les comptes redeviennent plausibles.

Le contenu réel a trouvé deux défauts : le tirage de la coupe nationale séparait les clubs européens, et une correction du relevé visait tous
les joueurs du même nom (elle peut maintenant dire le club). Un tiers des joueurs, 528, n'a de date de naissance dans aucune source libre : leur
année est estimée, au 1er janvier, et la correction de chacun le dit.

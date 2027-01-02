# Jalon 20 : un cinquième championnat réel

But : jouer la saison 2026-27 d'un cinquième pays, ses trois premières divisions, avec ses vraies règles. Comme pour les
quatre premiers, les données réelles restent hors du dépôt ; ici, seulement ce que le jeu ne savait pas dire. Tout est
facultatif : sans ces clés, une graine donne exactement les mêmes résultats qu'avant.

## Ce que ce pays demande

| Règle | Ce que le jeu faisait | Ce qu'il apprend |
|---|---|---|
| Une équipe réserve ne monte jamais au-dessus de la 3e division, où que joue son club | toujours une division sous son club | `reserves_from = 3` |
| Une équipe réserve est faite de joueurs de moins de 23 ans, trois plus âgés au plus | le même effectif que les autres clubs | `registration.reserves = { free_age = 22, over = 3 }` |
| Coupe : au premier tour, les 32 meilleurs de la saison passée contre les autres, qui reçoivent | gros contre petits par division de cette saison, lieu tiré au sort ou chez le club de la plus basse | `cup.pots = { best = 32, divisions = 2 }` |
| Coupe : au 2e tour, les clubs des deux premières divisions contre ceux d'en dessous ; ensuite tirage libre, un club d'en dessous reçoit toujours | le même tirage jusqu'à un tour donné, puis libre | la même clé |
| Supercoupe chez l'adversaire du champion | au stade national | `supercup.at_challenger = true` |
| Barrage entre la 1re et la 2e division : le club du haut reçoit à l'aller | le moins bien classé reçoit toujours à l'aller | `better_ranked_opens = true` sur le tour |
| Départage aux buts à l'extérieur des confrontations directes | pas de critère de ce nom | `head_to_head_away_goals` |
| Effectifs et fiches d'une partie des joueurs seulement dans la langue du pays | relevé en anglais, français et espagnol | `german_wiki` dans le relevé |

## Choix

- **Chapeaux de la coupe.** Chaque club a un numéro : sa place de la saison passée, division puis rang. La première saison
  le prend dans `cup_rank` (`clubs.csv`), comme pour une coupe à tableau ; les autres clubs remplissent les numéros
  libres, par division et réputation. Les numéros 1 à `best` forment le premier chapeau.
- **Premier tour incomplet.** Les clubs amateurs que le vrai premier tour invite ne sont pas dans le jeu. Chaque club du second
  chapeau a son adversaire ; les clubs du premier qui n'en ont pas passent sans jouer, tirés au sort (clé `full`).
- **Chapeaux inégaux** : le surplus se tire entre soi.
- **Qui reçoit.** Au premier tour, le second chapeau, même si c'est un club de 2e division. Ensuite, le club classé sous
  `divisions` cette saison ; entre deux clubs du même côté, le premier tiré.
- **Âge des joueurs d'une réserve** : il se compte au premier jour de la saison, pas au jour du contrat : un joueur ne
  devient pas trop vieux en cours de route. La vraie règle limite à trois les plus âgés en même temps sur le terrain ; le jeu
  limite l'effectif, plus simple à expliquer. Un contenu réel donne donc plus de places que trois, pour garder ses vrais
  joueurs : une réserve peut alors, certains jours, en aligner quatre.
- **Une réserve ne garde pas qui vieillit** : ses contrats s'arrêtent avant la saison où le joueur serait de trop, et elle ne
  prolonge pas au-delà de ses trois places. Son effectif inventé a déjà cet âge.
- **Supercoupe et coupe le même week-end** : les deux clubs de la supercoupe jouent leur premier tour plus tard, à la date
  `supercup.late_cup` du calendrier. Sans elle, deux dates à moins de trois jours restent refusées.
- **Barrage entre deux divisions aux dates différentes** : permis avec une place pour un club du haut si son championnat finit avant
  la première manche, vérifié saison par saison. Il était refusé d'office. Le barrage attend que les deux championnats soient finis.
- **Réserve dans le relevé** : une équipe réserve qui a sa propre page garde le niveau de son championnat ; les autres valent celui de
  leur club, moins un écart.
- **Réserve et club dans la même division** : sous la dernière division il n'y a rien, ils y restent ensemble. Déjà le cas.
- **Relevé en allemand** : les dates de naissance et les fins de contrat des effectifs, et la fiche des joueurs sans page en
  anglais (taille, poste, clubs, matchs). L'anglais reste la source première.

## Hors du périmètre

- Les quatre descentes de la dernière division, et les clubs amateurs en coupe : il n'y a pas de division en dessous.
- Douze joueurs nationaux sous contrat : les vrais clubs y comptent leurs jeunes, que l'équipe de jeunes du jeu a toujours.
- Quatre joueurs de moins de 23 ans sur la feuille de match en 3e division ; les joueurs formés localement.
- Le plafond de coût des effectifs, pas encore en vigueur.

## Critère de sortie

`crates/ofm-sim/tests/milestone20.rs`, sur un pays inventé qui a toutes ces règles : plusieurs saisons finissent, les
divisions gardent leur taille, aucune réserve ne dépasse la 3e division ni n'a plus de trois joueurs trop âgés une fois le
marché fermé, chaque tour de coupe respecte ses chapeaux et ses terrains, la supercoupe se joue chez l'adversaire du champion,
le barrage commence chez le club désigné, et deux exécutions donnent le même monde. `crates/ofm-content/tests/milestone20.rs` :
`cup_rank` avec des chapeaux et `reserve_of`, lus, écrits et refusés où il faut. `crates/ofm-gather/tests/gather.rs` : un
effectif et une fiche en allemand, inventés. Hors du dépôt : les trois divisions du pays, leurs clubs, leurs joueurs et leurs
calendriers.

## Résultats

Dans le dépôt, le critère tient sur dix saisons. Sans les nouvelles clés, calendriers, effectifs, comptes et transferts d'une saison et
d'un mois sont ceux d'avant, sur le pays de démonstration comme sur les quatre pays réels déjà faits. Les deux empreintes changent avec le
numéro du format et les clés nouvelles des règles.

Hors du dépôt, avec le contenu réel :

- aucun des 1 589 joueurs donnés ne manque ; aucun en double avec les quatre autres pays ;
- les sept places européennes sont les vraies, avec leur raison, dans un monde complet. Dans un monde standard, à huit pays, la
  troisième coupe ne se joue pas (jalon 1b) et le septième n'a rien ;
- sur seize graines, 985 des 992 matchs au moins se jouent à leur vraie date, les autres un jour après, pour le repos ;
- six saisons sur deux graines : tailles constantes, aucune réserve en coupe ni au-dessus de la troisième division, aucune trésorerie
  négative ;
- corrélation de rang avec le niveau sur seize graines : 0,96, 0,95 et **0,86**. Le seuil de 0,9 est manqué dans la dernière division, comme aux
  jalons 18 et 19 et pour la même raison : ces clubs se tiennent.

Le contenu réel a trouvé un défaut que le pays d'essai n'avait pas : un barrage s'ouvrait dès la fin de la division du bas, même si celle du
haut jouait encore le lendemain. Le pays d'essai a maintenant ces dates.

Trente-huit joueurs sans page, dont la moitié dans les deux réserves, ont une année de naissance estimée ; la correction de chacun le dit.

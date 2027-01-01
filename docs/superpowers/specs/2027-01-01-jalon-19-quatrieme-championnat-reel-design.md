# Jalon 19 : un quatrième championnat réel

But : jouer la saison 2026-27 d'un quatrième pays, ses trois premières divisions, avec ses vraies règles. Comme pour les
trois premiers, les données réelles restent hors du dépôt ; ici, seulement ce que le jeu ne savait pas dire. Tout est
facultatif : sans ces clés, une graine donne exactement les mêmes résultats qu'avant.

## Ce que ce pays demande

| Règle | Ce que le jeu faisait | Ce qu'il apprend |
|---|---|---|
| Égalité de points pour le titre ou le maintien : match d'appui **avant** tout autre critère, aller-retour pour le maintien | match d'appui après tous les critères, sur un match | `level_on_points = { title = 1, relegation = 2 }` : nombre de manches, en première division |
| Barrage de montée de la 2e division : tableau fixe, le gagnant de 5-8 joue le 4e ; pas de barrage si le 3e a 15 points d'avance | meilleur contre moins bon à chaque tour ; toujours joué | `pairing = "bracket"`, `playoff_settled_by = 15` |
| Finale de ce barrage : à égalité, le mieux classé monte, sauf si les deux ont fini à égalité de points | une règle par tour | `tie = "better_ranked_unless_level"` |
| Barrage de maintien entre le 16e et le 17e, en plus du barrage de montée | un seul barrage par frontière | `playout` à côté de `playoff`, ses dates à lui |
| Barrage de montée de la 3e division : deux tours dans chaque groupe, puis deux tours à têtes de série, puis tirage libre | sièges par rang, tous groupes mêlés | `pairing = "groups"`, `"seeded"`, `"open"` |
| Le vainqueur de la coupe de 3e division entre dans ce barrage au 3e tour | aucun lien | `league_cup_seat = 15` sur le tour : la pire place qu'il peut avoir |
| Coupe nationale à tableau fixe : 44 clubs, leur numéro vient de la saison passée, les 8 premiers entrent en huitièmes | tirage à chaque tour, entrée par division | `bracket = { order, entrants }` |
| Quatre clubs de 3e division y entrent : le vainqueur de leur coupe et les mieux classés | entrée d'une division entière | ce qui manque au tableau vient de la division d'en dessous |
| Coupe réservée à la 3e division, réserves comprises, finale aller-retour, premier tour entre voisins | coupe de la ligue depuis la 1re division, sans réserves | `division = 3`, `two_legged_final`, `regional_until` |
| Supercoupe : si un club a les deux titres, son adversaire est le finaliste de la coupe | le 2e du championnat | `supercup.cup_finalist = true` |
| Trois divisions, trois calendriers | deux jeux de dates | `[[lower]]` : une liste |
| Calendriers publiés des trois divisions, dont une seule dans un format que le relevé sait lire | une adresse | un fichier à côté du relevé |
| Calendriers publiés des trois groupes | une division à groupes n'avait pas de calendrier donné | `fixtures.csv` accepte ses matchs |
| Deux paires de clubs partagent un stade | deux clubs chez eux le même week-end | clubs d'un même stade en opposition dans les calendriers du jeu |

## Choix

- **Un barrage de maintien est une compétition à part** (`CompetitionKind::Playout`), pas une moitié de l'autre : ses
  dates sont celles de la division du dessus, et il peut se jouer pendant que l'autre attend.
- **Match d'appui dès l'égalité de points** : celui du titre se joue chez le mieux classé, celui du maintien en deux manches à quatre jours
  d'écart. Il n'a pas lieu si l'un des deux clubs a encore un match ailleurs, une finale européenne par exemple. À plus de
  deux clubs à égalité, les critères disent lesquels rejouent. Ce n'est pas un trophée : le fil ne l'annonce plus ainsi.
- **Barrage déjà réglé.** `playoff_settled_by` et `playout_settled_by` comparent les deux premiers sièges : à cet écart de points, le premier a ce que le
  barrage donnait, les autres ce qu'il coûtait. Le bilan du championnat le dit (une place de plus), et personne n'entre
  en barrage. Seulement entre divisions d'un seul groupe.
- **Égalité sur deux manches en barrage** : passe celui qui reçoit au retour. C'est le mieux classé, ou la tête de série.
- **Sièges d'un barrage entre groupes** : pour les tours `groups` et `seeded`, les clubs de même rang se départagent aux
  points, puis à la différence de buts, puis aux buts. Un barrage d'avant garde son ordre (rang, puis groupe).
- **Club de la coupe** : le vainqueur, sinon le finaliste (si le premier a déjà mieux), sinon le 4e du groupe du
  vainqueur. S'il avait déjà un siège, le suivant de son groupe le prend.
- **Numéros de la coupe** : le tenant, puis par division de cette saison et rang de la précédente, les promus après ceux
  qui étaient là. La première saison les prend dans `cup_rank` (`clubs.csv`). Le mieux classé reçoit.
- **Réserves** : pas dans la coupe nationale, mais dans celle de leur division.
- **Entre voisins** : les clubs d'un même groupe de championnat cette saison-là, qui est déjà géographique.
- **Dates.** Les dates d'un barrage de maintien ne bloquent pas celles des autres compétitions : deux clubs seulement y jouent, et leurs matchs
  se déplacent au besoin. Pour une division qui a ses dates, un tour de coupe après la fin de son championnat ne bloque plus les
  barrages : seuls des clubs du haut y sont encore.
- Une coupe a ses clubs dès l'ouverture de la saison quand elle a un tableau : ses numéros dépendent de classements que
  la saison suivante n'a plus.

## Hors du périmètre

- Les descentes de la dernière division et ses barrages de maintien : il n'y a pas de division en dessous.
- Le plafond de salaires, les règles de liste propres à chaque division, le partage de joueurs entre un club et sa réserve.
- Le stade de la supercoupe : elle se joue au stade national.
- Le finaliste malheureux du barrage garde son rang de championnat dans les numéros de la coupe des saisons suivantes.

## Critère de sortie

`crates/ofm-sim/tests/milestone19.rs`, sur un pays inventé qui a toutes ces règles : plusieurs saisons finissent, les
divisions gardent leur taille, chaque barrage suit son tableau et ses règles d'égalité, le match d'appui passe avant les
critères, la coupe suit son tableau et ses numéros, et deux exécutions donnent le même monde.
`crates/ofm-content/tests/milestone19.rs` : `cup_rank` et les matchs d'une division à groupes, lus, écrits et refusés où
il faut. Hors du dépôt : les trois divisions du pays, leurs clubs, leurs joueurs et leurs calendriers.

## Résultats

Dans le dépôt, le critère tient sur dix saisons et trente graines. Sans les nouvelles clés, calendriers, effectifs, comptes et transferts d'une
saison et demie sont ceux d'avant, sur le pays de démonstration comme sur les trois pays réels déjà faits. Les deux empreintes changent avec le numéro du
format et les clés nouvelles des règles.

Hors du dépôt, avec le contenu réel :

- aucun des 2 844 joueurs donnés ne manque ; avec les trois autres pays, 8 985 joueurs, aucun en double ;
- les sept places européennes sont les vraies, avec leur raison ;
- 1 887 des 1 900 matchs se jouent à leur vraie date, les autres un jour avant ou après, pour le repos ;
- six saisons sur deux graines : tailles constantes, aucune réserve en coupe ni au niveau de son club, sauf dans la dernière division, aucune
  trésorerie négative ;
- corrélation de rang sur seize graines : 0,95, **0,81**, puis 0,90, **0,85** et **0,86** dans les trois groupes. Le seuil de 0,9 y est manqué comme au jalon 18, et
  pour la même raison : ces clubs se tiennent en un niveau et demi.

Dans la dernière division, la plupart des joueurs n'ont pas de page : près de mille années de naissance sont estimées, et la correction de chacun le dit. Leurs
qualités viennent alors du niveau de leur club et de leur âge, sans plus.

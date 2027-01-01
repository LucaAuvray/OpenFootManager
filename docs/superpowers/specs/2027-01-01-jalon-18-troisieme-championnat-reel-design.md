# Jalon 18 : un troisième championnat réel

Date : 2027-01-01. Demandé par l'utilisateur : simuler une saison réelle avec les vraies équipes et les vrais joueurs. Accord donné pour un troisième
pays, trois divisions et 82 clubs, dans un contenu séparé, hors du dépôt, qui s'ajoute aux deux premiers. Règle de conduite inchangée : reproduire le
football réel, décider soi-même, dire ce qui a été décidé.

## 1. Ce qui manque au moteur

| Dans la réalité | Aujourd'hui dans le jeu |
|---|---|
| la troisième division se joue en **deux groupes** de 20, selon la région | une division est un seul championnat |
| le premier de chaque groupe monte ; les 2e à 5e des deux groupes se croisent dans deux tableaux, qui donnent deux montées | un barrage a un seul vainqueur |
| des **équipes réserves** jouent dans les divisions 2 et 3 : elles ne montent jamais dans la division de leur club, y cèdent leur place, et descendent s'il y arrive | chaque club est indépendant |
| elles ne jouent pas la coupe | toutes les équipes y entrent |
| les quatre clubs de la supercoupe entrent en coupe aux seizièmes de finale | l'entrée ne dépend que de la division |
| jusqu'aux huitièmes, les plus gros clubs tirent les plus petits | tirage entièrement libre |
| barrage à égalité : prolongation, puis le mieux classé passe | prolongation et tirs au but, ou mieux classé sans prolongation |

## 2. Choix

Tout est facultatif : sans ces clés, le résultat sportif d'une graine ne change pas. Rien ne nomme un pays.

### Groupes : un championnat chacun

Le profil d'un pays dit combien de groupes a chaque division : `groups = [1, 1, 2]` (un seul au-delà de la liste). Un groupe est une compétition de
championnat comme une autre, du même rang que les autres groupes de sa division. Classement, statistiques, écrans, droits de diffusion, objectifs et calendrier
marchent donc sans rien changer. Ce qui raisonnait « une division = un championnat » raisonne désormais par rang.

`down`, `up` et les sièges de barrage se comptent **par groupe**. Le nombre de vainqueurs du barrage ne s'écrit pas : il se déduit de ses tours, et l'équilibre entre
les deux divisions est contrôlé (`descentes × groupes du dessus + sièges du dessus = montées × groupes du dessous + vainqueurs`). Les groupes d'une division ont la
même taille.

Les têtes de série d'un barrage suivent le rang, puis le groupe : deux groupes se croisent (2e de l'un contre 5e de l'autre). Un tour sans nouveau siège
garde son tableau : le vainqueur d'un match rencontre celui du match opposé, au lieu d'un nouveau classement des qualifiés.

Un club a une **région** (colonne `group` de `clubs.csv`) : le groupe où il joue, ou jouerait s'il descendait. À chaque saison, chacun va dans le groupe
de sa région ; quand il est plein, les derniers vont dans un autre.

Écarté : un groupe à l'intérieur d'un championnat, avec son numéro sur chaque participation. Il aurait fallu le connaître partout où l'on classe.

### Équipes réserves : un club avec un parent

Une réserve est un club, avec ses joueurs, ses comptes et son entraîneur, qui a un club parent (colonne `reserve_of`). Ses règles :

- elle n'entre dans aucune coupe du pays ;
- elle ne monte pas, ni directement ni par le barrage, dans une division où joue son club : sa place passe au suivant du classement ;
- quand son club arrive dans sa division, elle descend et prend l'une des places de relégation : un relégué de moins. Si le classement était
  déjà clos, l'échange se fait à la fin de la saison. Dans la dernière division, où l'on ne peut pas descendre, elle reste.

Un pays qui a des réserves doit dire à quel tour sa coupe est pleine (`full`), pour que le nombre de tours ne dépende pas de la division où elles jouent, et n'a
pas de coupe de la ligue (aucun des pays visés n'a les deux).

Écarté pour ce jalon : le partage de joueurs entre un club et sa réserve. Ce sont deux clubs qui se vendent des joueurs comme les autres.

### Coupe

- `supercup_round` : tour d'entrée des clubs de la supercoupe de la saison ;
- `seeded_until` : jusqu'à ce tour compris, le plus gros club tire le plus petit : clubs de la supercoupe d'abord, puis par division, au sort dans une même division.

### Départage `extra_time_then_better_ranked`

Prolongation, puis le mieux classé passe, sans tirs au but. Réservé, comme `better_ranked`, aux barrages.

### Sauvegarde

Un club gagne sa région et son parent, les règles de nouvelles clés : `FORMAT_VERSION` passe à 22, sans migration.

## 3. Hors périmètre

Quatrième division et descentes de la troisième ; clubs amateurs de la coupe ; critère géographique des premiers tirages ; calendrier donné pour une division à
groupes (aucune source) ; joueurs partagés avec la réserve ; limite des joueurs étrangers hors Union européenne.

## 4. Critère de sortie

1. Dans le dépôt, un pays inventé de trois divisions (20, 22, 2 × 20 clubs) avec des réserves joue trois saisons : tailles constantes, quatre montées de la
   troisième division (une par groupe, deux par barrage entre les deux groupes), aucune réserve dans la division de son club ni en coupe, 32 clubs aux seizièmes dont ceux de
   la supercoupe. Même graine, même monde.
2. Sans les nouvelles clés, les résultats sont ceux d'avant.
3. Avec le contenu réel, sur vingt graines : aucun joueur donné ne manque, le classement moyen de chaque championnat suit la force réelle des clubs (corrélation de
   rang au-dessus de 0,9), les places européennes de la première saison sont les vraies, et les trois pays réels se jouent ensemble.

## 5. Résultats

Dans le dépôt, le critère tient, sur huit saisons au lieu de trois : `crates/ofm-sim/tests/milestone18.rs` et `crates/ofm-content/tests/milestone18.rs`.
Sans les nouvelles clés, classement, palmarès, transferts et coefficients d'une saison du monde standard sont ceux d'avant.

Hors du dépôt, avec le contenu réel :

- aucun des 6 141 joueurs donnés des trois pays ne manque, aucun n'est dans deux clubs ;
- les huit places européennes sont les vraies, avec leur raison ;
- six saisons sur trois graines : tailles constantes, aucune réserve en coupe ni au niveau de son club, sauf dans la dernière division ;
- corrélation de rang sur vingt graines : 0,92 et 0,91 dans les deux premières divisions, **0,74** et **0,87** dans les deux groupes de la troisième. Le seuil de 0,9 y est
  manqué : la plupart de leurs clubs se tiennent en un niveau, moins que ce que la profondeur de l'effectif et le hasard déplacent.

Trouvé en route, et corrigé dans l'outil de relevé : un joueur cité par deux effectifs (prêteur et emprunteur, club et réserve) était créé deux fois, et un nom sans
lien prenait la fiche d'un homonyme. Le deuxième pays y a perdu 37 joueurs, qui étaient restés chez leur prêteur.

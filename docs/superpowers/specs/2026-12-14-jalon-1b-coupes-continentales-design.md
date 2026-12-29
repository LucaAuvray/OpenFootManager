# Jalon 1b — coupes continentales : conception

Date : 2026-12-14. Statut : consigne du porteur, « prendre exactement ce qui se passe en réalité,
pareil de A à Z », sans autre question. Les choix que la réalité ne tranche pas sont faits ici et
listés au §8 pour relecture.

## 1. Intention

Le jalon 1a fait vivre chaque nation seule. Le jalon 1b relie les nations par leurs coupes
continentales, **comme le football européen réel d'aujourd'hui** : le système du cycle 2024-2027,
tel qu'il se joue en 2026-27 (annexe A). Trois compétitions par saison, qualification par le
classement national, la coupe et les coefficients, tours préliminaires d'été, phase de ligue à
36 clubs, phase finale à élimination directe, finale sur terrain neutre, coefficients qui
redistribuent les places deux saisons plus tard.

On reproduit les **règles et comportements** réels, jamais les noms : les compétitions, la
confédération et les stades restent fictifs (charte). Toutes les règles vivent en données
(invariant 7) : un autre système continental (une confédération à poules, par exemple)
s'écrirait en fichier.

La conception du 1a prévoyait « poules puis élimination directe ». La réalité a changé en
2024-25 : la phase de poules a laissé la place à une phase de ligue unique. Conformément à la
consigne, 1b suit la réalité actuelle.

## 2. Objectifs, non-objectifs, anti-objectifs

### Objectifs

1. **Trois compétitions continentales** jouées chaque saison, de juillet à juin : C1 (la plus
   prestigieuse), C2, C3, avec leurs vrais formats, plus la **supercoupe continentale** (vainqueur
   de C1 contre vainqueur de C2, à la mi-août).
2. **Qualification réelle** : liste d'accès par rang de nation au coefficient, places par position
   en championnat et pour le vainqueur de coupe, tenants du titre, places de performance
   européenne, réattribution d'une place inutilisée au suivant du championnat, repêchage des
   éliminés vers la compétition inférieure.
3. **Tours préliminaires réels** : jusqu'à quatre tours aller-retour (Q1, Q2, Q3, barrage), voie des
   champions et voie de la ligue, têtes de série au coefficient des clubs, rééquilibrage quand une
   place se libère.
4. **Phase de ligue** : 36 clubs, chapeaux au coefficient, 8 matchs contre 8 adversaires (6 en C3),
   protection des nations, classement unique avec les critères réels.
5. **Phase finale** : barrages pour les 9e à 24e, tableau fixe jusqu'à la finale, aller-retour sans
   but à l'extérieur, prolongation puis tirs au but, finale sur un seul match dans un stade fixé
   à l'avance.
6. **Coefficients réels** : coefficient des nations sur 5 saisons, dont le classement fixe la liste
   d'accès de la saison n+2 ; coefficient des clubs sur 5 saisons, au moins 20 % de celui de la
   nation ; barèmes réels (annexe A).
7. **Calendrier réel** : dates continentales communes à tout le monde, C1 le mardi et le mercredi,
   C2 et C3 le jeudi. Les nations laissent ces semaines libres de leurs matchs en semaine. Un match
   national d'un club engagé est **décalé** pour lui garder 3 jours de repos, comme dans la réalité
   (le club du jeudi joue le dimanche).
8. **Nations sur l'année civile** qualifiées par leur dernière saison terminée, comme les nations
   nordiques réelles.
9. **Des nations fortes et des nations faibles**, comme en Europe : sans cela, les coefficients ne
   mesureraient que le hasard.
10. **Explicabilité** (invariant 10) : pourquoi un club est qualifié (place, ligne de la liste
    d'accès, rang de sa nation) et pourquoi il ne l'est pas ; quel critère sépare deux clubs du
    classement de la phase de ligue ; pourquoi un match national a été décalé.

### Non-objectifs

- Primes, droits et recettes des coupes : jalon 3 (finances).
- Coupe du monde des clubs et autres confédérations : un monde = une confédération au jalon 1b ;
  le format en données permettra d'en déclarer d'autres plus tard.
- Plafond de clubs par nation en C1, restrictions politiques de tirage, licences de club,
  exclusion d'une nation : absents du monde fictif.
- Critère disciplinaire du classement de la phase de ligue : il n'y a pas de cartons avant le
  moteur de match (jalon 2). Le critère est déclaré, et sans effet tant qu'aucun carton n'existe. *Fait au
  jalon 3 : un jaune compte 1 point, une expulsion 3 (`discipline.points`), sur les seuls matchs du classement.*
- Tirage d'un tour avant que le précédent soit joué, avec des « vainqueurs du match X » : le tirage
  se fait le lendemain du dernier match du tour précédent. Même règle de têtes de série, date
  différente (§8).

### Anti-objectifs

- Une compétition jouée avec des places vides, des clubs fantômes ou un tirage qui échoue.
- Un club qui joue deux matchs à moins de 3 jours d'écart, toutes compétitions confondues.
- Une règle continentale codée en dur : liste d'accès, barèmes, dates et formats sont en données.
- Un nom, un logo ou un visuel réel (C1, C2 et C3 portent des noms inventés).
- Un monde où la même nation gagne tout pour toujours, ou au contraire où la hiérarchie des
  nations change à chaque saison.

## 3. Contraintes

- Invariants de `CLAUDE.md`, en particulier : identifiants stables, relations datées, file
  d'échéances (un jour ne balaie pas le monde), déterminisme (flux RNG par sous-système, ordre
  stable, entiers pour tout ce qui influe sur le résultat), règles en données, explicabilité,
  sauvegarde versionnée.
- Coefficients en **millièmes entiers** : la réalité les tronque à trois décimales, ce qui tombe
  juste (2,666 → 2 666).
- Budgets inchangés (`--release`) : journée complète < 1 s même un soir de phase de ligue dans le
  monde complet, chargement et écriture de sauvegarde < 2 s.
- Les trois tailles de monde de la SPEC §3 restent valides : démo (1 nation), standard (8),
  complet (40).

## 4. Approches envisagées

La réalité fixe les règles, mais pas l'échelle : la liste d'accès réelle est écrite pour
55 nations. Nos mondes en ont 1, 8 ou 40.

| Approche | Principe | Pour | Contre |
|---|---|---|---|
| **A. Système réel, places réelles par rang, tailles réelles quand le monde peut les remplir** (retenue) | la nation de rang r reçoit les places de la nation réelle de rang r ; les rangs au-delà du nombre de nations sont vides, et le rééquilibrage réel comble les tours | chaque nation vit sa vraie qualification (le 4e d'une grande nation va en C1, le vainqueur de coupe en C2) ; le monde complet remplit ses trois phases de ligue de 36 | le monde standard (8 nations) n'a pas assez de clubs : ses compétitions se jouent plus petites |
| B. Tailles réelles partout, en étendant les places vers le bas des classements | 36 clubs par phase de ligue même à 8 nations | les compétitions ont leur taille réelle | dans le monde standard, 108 des ~150 clubs d'élite joueraient l'Europe (70 %, contre ~15 % en réalité) : le 14e d'un championnat irait en coupe d'Europe |
| C. Poules de 4 (prévues en 1a) | format classique | plus simple | ce n'est plus la réalité depuis 2024-25 |

**Retenue : A.** Le monde complet est à l'échelle de l'Europe ; les petits mondes gardent la
vérité vue d'un club (sa place, sa qualification), au prix de compétitions plus petites (§5.7).

## 5. Conception

### 5.1 Découpage

- `ofm-rules` : types des règles continentales (désérialisées depuis TOML), validation, et
  algorithmes purs : résolution des places nationales, plan des tours (rééquilibrage), tirage de la
  phase de ligue sous contraintes, répartition en journées, tableau de la phase finale, barèmes de
  coefficient, critères de classement de la phase de ligue.
- `ofm-world` : saison et compétitions sans nation, raisons de qualification, tables de
  coefficients, niveau des nations, historique inventé au départ, sauvegarde v4.
- `ofm-sim` : ouverture et clôture de la saison continentale, tirages, création des rencontres,
  décalage des matchs nationaux pour le repos, coefficients de fin de saison.
- `ofm-cli` : commandes nouvelles ou enrichies (§5.13).

### 5.2 Données (`data/`)

Un fichier de confédération, `data/continental.toml` (ou un dossier, au choix du constructeur),
copié dans la partie à sa création comme les autres règles :

- les **compétitions** : nom fictif, rang (1 à 3), jours de match, format de la phase de ligue
  (taille, chapeaux, adversaires par chapeau, nombre de journées), format de la phase finale ;
- la **liste d'accès** (annexe B) : chaque ligne donne une compétition, un tour, une voie, une
  bande de rangs de nation et une place (position en championnat, vainqueur de coupe), ou une
  entrée spéciale (tenant du titre, place de performance, repêchés d'un tour d'une autre
  compétition) ;
- les **dates** de chaque tour et de chaque journée, en règles relatives à l'année (comme les
  modèles de calendrier du 1a), avec les jours de la semaine et leur poids ;
- les **barèmes** de coefficient (annexe A) ;
- l'**historique inventé** au départ (§5.12).

Le niveau des nations (§5.12) rejoint `balance.toml`. Une règle invalide fait échouer
`ofm nouveau` avec le fichier, la clé et le problème, comme au 1a.

### 5.3 Modèle du monde

- **Saison continentale** : une saison sans nation, du 1er juillet au 30 juin, libellée
  « 2026-27 ». Les saisons nationales gardent leur nation ; le type exact (`Option`, portée) est
  laissé au constructeur.
- **Compétitions continentales** : sans nation, d'un nouveau type (continental, avec son rang 1 à
  3), plus la supercoupe continentale. Éditions, participations, rencontres et bilans réutilisent
  les tables existantes. Le tour d'entrée et la voie d'une participation s'y lisent ; la tête de
  série est le rang au coefficient.
- **Raison de qualification** de chaque participation continentale (§5.15).
- **Coefficients** : une ligne par (saison, nation) et par (saison, club), en millièmes, écrite à
  la clôture de chaque saison continentale ; les lignes inventées au départ sont marquées
  synthétiques. La saison en cours se calcule à la demande depuis ses rencontres.
- **Rencontre décalée** : la date d'origine d'une rencontre nationale déplacée pour le repos.
- **Nation** : son rang de force (§5.12).

### 5.4 Le temps

Échéances nouvelles, dans l'ordre fixe d'une journée :

1. **Ouverture de la saison continentale** (mi-juin, date en données) : qualification, plan des
   tours, stade des finales, tirages des tours dont les clubs sont connus.
2. **Tirage** d'un tour continental : le lendemain du dernier match du tour qui le précède (ou de
   ceux d'une autre compétition dont il reçoit les repêchés).
3. Rencontres du jour, puis progression (fin d'un tour, d'une phase, repêchages).

La **clôture** d'une saison continentale (coefficients écrits, classement des nations, liste
d'accès de la saison n+2 figée) se fait à l'ouverture de la suivante, qui a besoin de ses
coefficients : toutes les finales sont jouées, et la validation le garantit.

Comme au 1a, l'agenda se reconstruit depuis les tables au chargement.

### 5.5 Coefficients (barèmes réels, annexe A)

**Points d'un match continental**, pour sa nation : 2 la victoire et 1 le nul dans la compétition
principale (phase de ligue et après), la moitié dans les tours préliminaires ; la prolongation
compte, les tirs au but non (un match réglé aux tirs au but est un nul).

**Bonus**, par club et par saison :

| | C1 | C2 | C3 |
|---|---|---|---|
| Participation à la phase de ligue | 6 | — | — |
| Par place gagnée de la 24e à la 9e | 0,25 | 0,25 | 0,125 |
| Par place gagnée de la 9e à la 1re | 0,25 | 0,25 | 0,25 |
| Chaque tour atteint : 8es, quarts, demies, finale | 1,5 | 1 | 0,5 |

Le 1er de la phase de ligue de C1 touche donc 6 + 4 + 2 = 12, le 25e et au-delà rien de plus que
la participation.

**Coefficient d'une nation pour une saison** : la somme des points et bonus de ses clubs, divisée
par le nombre de clubs qu'elle a engagés, tronquée au millième. Le **coefficient** d'une nation
est la somme de ses 5 dernières saisons. Le classement établi à la fin de la saison n fixe la
liste d'accès de la saison n+2. Les deux nations au meilleur coefficient **de la seule saison n**
reçoivent chacune une **place de performance** en phase de ligue de C1 pour la saison n+1. En cas
d'égalité au classement, la saison la plus récente départage, puis la précédente, puis
l'identifiant.

**Coefficient d'un club** : la somme de ses points sur les 5 dernières saisons, ou 20 % du
coefficient de sa nation sur la même période si c'est plus. Points de club : 2 la victoire, 1 le
nul dans la compétition principale ; les bonus ci-dessus ; en C2 et C3, un minimum de 3 et 2,5
points pour la phase de ligue, plancher qui ne s'ajoute pas. Un club éliminé en tour préliminaire
de C3 reçoit 1 point (Q1), 1,5 (Q2), 2 (Q3) ou 2,5 (barrage). Un éliminé de C1 ou de C2 qui
descend dans la compétition inférieure n'est compté qu'à son élimination finale. Le coefficient
des clubs à la fin de la saison précédente sert de tête de série à tous les tirages.

### 5.6 Liste d'accès et places nationales

La **liste d'accès par défaut** réelle (annexe B) est écrite pour les rangs 1 à 55. La nation de
rang r prend les lignes de rang r ; les rangs au-delà du nombre de nations du monde sont vides.

Les **places d'une nation** pour la saison continentale qui s'ouvre se lisent sur sa dernière
saison terminée : championnat d'élite fini, vainqueur de coupe connu. Pour une nation août-mai, à
la mi-juin, c'est la saison qui vient de s'achever. Pour une nation sur l'année civile, c'est
l'année précédente. Un calendrier national qui finirait son championnat d'élite ou sa coupe après
l'ouverture continentale qualifie de même par sa saison d'avant.

**Attribution**, dans l'ordre :

1. Les places sont rangées par valeur : C1 avant C2 avant C3, puis phase de ligue avant barrage,
   avant Q3, avant Q2, avant Q1.
2. Chaque club ne prend qu'une place, la meilleure à laquelle il a droit : place de tenant du
   titre, place du vainqueur de coupe, place de sa position en championnat. À valeur égale, il
   garde sa place de championnat, puis celle de la coupe : une place de tenant inutile est libérée
   (point 5).
3. Une place de coupe ou de championnat inutilisée **passe au championnat** : les places restantes
   vont, de la meilleure à la moins bonne, aux clubs les mieux classés de l'élite qui ne sont pas
   encore qualifiés. Exemple réel : vainqueur de coupe déjà 3e, sa place de C2 va au 6e et la place
   de C3 du 6e va au 7e.
4. Une **place de performance** ajoute une place de championnat en phase de ligue de C1 (le 5e
   d'une grande nation).
5. Une **place de tenant inutilisée** (le tenant s'est qualifié en C1 par son championnat) est
   libérée et comblée par rééquilibrage (§5.7), selon la compétition gagnée : le meilleur club au
   coefficient de la voie des champions pour le tenant de C1, le meilleur de la voie de la ligue
   pour celui de C2, et pour celui de C3 l'**échelle des vainqueurs de coupe** : chaque nation
   classée après les places directes de coupe lit la ligne de coupe du rang juste au-dessus (la
   8e nation prend la place directe, la 34e passe de C3 en C2).
6. Un **tenant qui entre par son titre** perd sa place nationale moins bonne, et personne n'en
   hérite. Exemple réel : en 2021, le vainqueur de C2 avait fini 7e de son championnat ; il est
   entré en C1 et sa nation n'a eu aucun club en C3.

Tenants du titre : le vainqueur de C1 entre en phase de ligue de C1, celui de C2 aussi, celui de
C3 en phase de ligue de C2. Le vainqueur de coupe peut venir d'une division inférieure, comme dans
la réalité.

### 5.7 Tours préliminaires, rééquilibrage et petits mondes

Les compétitions se planifient à l'ouverture, dans l'ordre C1, C2, C3 : le nombre de repêchés que
C1 envoie à chaque tour de C2 et de C3 découle du plan de C1.

Le plan compte, pour chaque tour et chaque voie (champions, ligue ou principale), combien de
clubs jouent et combien montent sans jouer. La **référence** est la liste d'accès d'un monde plein
(annexe B). Quand il manque des clubs, le plan se rééquilibre **comme l'instance réelle** :

- les tours gardent leur nombre de matchs de référence en partant du haut ; à chaque tour, les
  mieux classés au coefficient montent sans jouer pour combler le tour du dessus, et c'est le
  **tour le plus bas de la voie qui rétrécit**. Exemple réel (2024-25, tenant de C1 déjà qualifié) :
  un champion du barrage monte en phase de ligue, un champion de Q2 en barrage, deux champions de
  Q1 en Q2 ; seul Q1 perd un match ;
- un tour d'une compétition inférieure qui reçoit moins de repêchés se comble de la même façon ;
- s'il y a trop de clubs (seulement dans un petit monde, quand la phase de ligue rétrécit), les
  entrants directs les moins bien classés descendent au dernier tour de la voie principale.

Avec au plus 55 nations, la liste d'accès réelle ne crée jamais de surplus quand la phase de ligue
garde ses 36 places : un monde plus petit n'a que des manques.

**Taille d'une compétition** : 36 clubs en phase de ligue quand le monde les fournit. Sinon, la
phase de ligue réunit le plus grand multiple du nombre de chapeaux que les qualifiés atteignent
(12, 24 ou 36 en C3, où les clubs d'un chapeau se rencontrent aussi deux par deux),
et les tours préliminaires éliminent l'excédent. En dessous de 12 clubs, la compétition ne se joue
pas cette saison : ses qualifiés n'ont pas de coupe d'Europe, ses repêchés non plus. Ordres de
grandeur :

- monde complet (40 nations) : trois phases de ligue de 36, tours préliminaires plus courts en bas
  (les rangs 41 à 55 manquent) ;
- monde standard (8 nations, places des rangs 1 à 8) : C1 d'environ 28 clubs, C2 d'environ 16,
  C3 trop petite, donc non jouée ;
- monde démo (1 nation) : pas de compétition continentale.

**Tirage d'un tour préliminaire ou de barrage** : par voie, la moitié la mieux classée au
coefficient est tête de série et affronte un club non tête de série ; deux clubs d'une même nation
ne se rencontrent pas ; l'ordre des matchs est tiré au sort. Aller-retour ; égalité au cumul :
prolongation au retour puis tirs au but, sans but à l'extérieur. Le perdant descend dans le tour
de la compétition inférieure que la liste d'accès désigne, ou sort.

### 5.8 Phase de ligue

**Tirage**, sur le modèle réel :

- 4 chapeaux de 9 (C1, C2) ou 6 chapeaux de 6 (C3), remplis par coefficient du club ; le tenant
  de C1 est tête du chapeau 1 de C1 ;
- chaque club affronte 2 clubs de chaque chapeau, l'un à domicile, l'autre à l'extérieur (C1, C2),
  ou 1 club de chaque chapeau avec 3 matchs à domicile et 3 à l'extérieur (C3) ;
- jamais un club de sa nation, au plus 2 adversaires d'une même nation ;
- le tirage aboutit toujours : retour arrière sur le flux de tirage seedé (déterminisme) ; dans un
  petit monde seulement, quand un simple comptage des clubs par nation prouve qu'aucune solution
  n'existe, la contrainte « au plus 2 par nation » puis
  « pas sa nation » se relâche ; `classement` le dit, d'après les rencontres tirées.

**Journées** : 8 (6 en C3). Chaque club joue une fois par journée. Un club ne joue pas trois fois
de suite à domicile ou à l'extérieur, et joue une fois de chaque côté sur les deux premières et
les deux dernières journées. Le tirage ne fait pas recevoir le même soir deux clubs d'une même
ville ; un match déplacé ensuite pour le repos peut l'enfreindre.
Jours réels : en C1, la 1re journée s'étale du mardi au jeudi, les suivantes sur le mardi et le
mercredi, et la dernière se joue tout entière le mercredi ; en C2, la 1re journée se joue le
mercredi et le jeudi, les suivantes le jeudi ; la C3 joue le jeudi.

**Classement** : 3 points la victoire, 1 le nul ; puis différence de buts, buts marqués, buts
marqués à l'extérieur, victoires, victoires à l'extérieur, points cumulés des adversaires,
différence de buts cumulée des adversaires, buts cumulés des adversaires, points disciplinaires
(sans effet avant le jalon 2), coefficient du club ; enfin le tirage au sort, notre dernier
recours. Comme au 1a, le classement dit quel critère a séparé deux clubs voisins.

**Issue** : 1er à 8e en 8es de finale, 9e à 24e en barrages, 25e à 36e éliminés de toute coupe
d'Europe (pas de repêchage en phase finale d'une autre compétition).

### 5.9 Phase finale

Pour une phase de ligue de 24 clubs ou plus (le cas réel) :

- **barrages** : têtes de série 9e à 16e contre 17e à 24e, paires fixes (9e-10e contre 23e-24e,
  11e-12e contre 21e-22e, 13e-14e contre 19e-20e, 15e-16e contre 17e-18e) ; le tirage décide lequel
  des deux ;
- **8es** : le 1er et le 2e contre les vainqueurs des barrages 15e-16e / 17e-18e, le 3e et le 4e
  contre ceux de 13e-14e / 19e-20e, le 5e et le 6e contre ceux de 11e-12e / 21e-22e, le 7e et le 8e
  contre ceux de 9e-10e / 23e-24e ; le tirage place le 1er et le 2e dans deux moitiés différentes
  du tableau, de même pour le 3e et le 4e, le 5e et le 6e, le 7e et le 8e ; le tableau est alors
  fixé jusqu'à la finale ;
- pas de protection des nations en phase finale ;
- aller-retour jusqu'aux demies ; le club qui détient la meilleure place de la phase de ligue
  reçoit au retour, et le vainqueur d'un tie hérite de la place du club qu'il a éliminé ;
- **finale** : un seul match, dans un stade choisi à l'ouverture de la saison (tiré parmi les plus
  grands stades du monde, jamais dans la nation de la finale précédente de la même compétition) ;
  prolongation puis tirs au but. C1 un samedi fin mai ou début juin, C2 et C3 un mercredi, la C3 en
  dernier des deux.

Pour une phase de ligue plus petite (§5.7), le tableau garde la même forme à la taille au-dessous :
de 12 à 23 clubs, les 4 premiers vont en quarts, les 5e à 12e jouent les barrages (paires 5e-6e
contre 11e-12e, 7e-8e contre 9e-10e), les suivants sont éliminés.

### 5.10 Supercoupe continentale

Le vainqueur de C1 contre celui de C2 de la saison précédente, un match unique un mercredi de
mi-août, sur un terrain neutre tiré comme les finales ; en cas d'égalité, tirs au but directs.

### 5.11 Calendrier et repos

**Dates continentales**, sur le modèle réel de 2026-27, avec les pauses internationales déjà en
données (elles suivent le calendrier international réel 2026-2030) :

| Période | C1 (mar-mer) | C2 (jeu) | C3 (mar à jeu, puis jeu) |
|---|---|---|---|
| Juillet-août | Q1, Q2, Q3, barrage, aller et retour | Q1 à barrage | Q1 à barrage |
| Mi-août | supercoupe continentale (mercredi) | | |
| Septembre-janvier | 8 journées, avant la fenêtre de septembre puis de la mi-octobre à la fin janvier | 8 journées, de la mi-septembre à la fin janvier | 6 journées, de la mi-octobre à la mi-décembre |
| Février | barrages (aller, retour) | idem, le jeudi | idem, le jeudi |
| Mars | 8es (avant la fenêtre de mars) | idem | idem |
| Avril-mai | quarts, demies | idem | idem |
| Fin mai-début juin | finale (samedi) | finale (mercredi) | finale (mercredi) |

Les dates exactes sont des règles en données ; la validation vérifie sur les 28 saisons du
contrôle de faisabilité du 1a qu'aucune ne tombe dans une pause internationale et que deux matchs
d'un même club restent à 3 jours ou plus.

**Calendriers nationaux** : le champ `continental_weeks` des modèles disparaît. Chaque calendrier
national bloque pour ses matchs en semaine (soirées de championnat, tours de coupe en semaine) les
semaines continentales, du mardi au jeudi, de toutes les saisons continentales qui recouvrent sa
saison. Les finales et la supercoupe continentale, matchs uniques entre deux clubs, ne réservent
pas leur semaine : le match national d'un finaliste est décalé (voir **Repos**). Les dates de
coupe nationale du 1a sont réancrées dans les semaines que la confédération laisse libres chaque
année (celle qui précède les phases de ligue, celles qui suivent une pause internationale, celle
qui sépare deux journées) ; juillet et août n'en ont aucune, d'où des tours le samedi. Pour loger
38 journées, le championnat sur l'année civile va de fin février à fin novembre, et celui avec
trêve d'hiver commence le 1er août. Le contrôle de faisabilité à la création de la partie couvre
ces nouvelles contraintes.

**Repos** : à chaque création d'une rencontre (tirage continental ou national, journée de
championnat), si un club se retrouve à moins de 3 jours d'un autre de ses matchs, la rencontre
**nationale** en cause est décalée au jour le plus proche (±1, ±2, ±3) où ses deux clubs
respectent le repos avec tous leurs matchs. Le jour doit être hors pause internationale, hors
semaine continentale et, si possible, à 3 jours des dates réservées (tours de coupe, barrages).
Quand aucun jour ne convient, le décalage s'enchaîne : jusqu'à quatre autres rencontres bougent
pour faire de la place, le moins possible. Une rencontre continentale ne change alors que de jour
**dans sa journée** (du mardi au mercredi), comme en réalité : un club qui a joué le jeudi et son
adversaire de championnat attendu le mardi suivant ne peuvent se rencontrer que le dimanche, et le
second joue donc le mercredi. Un match de championnat qu'aucun jour voisin ne peut accueillir est
**reporté** au premier jour libre pour ses deux clubs avant la fin du championnat (cas d'un
finaliste sur l'année civile, qui joue tous les trois jours avant la trêve de juin). Un barrage ou
un match d'appui peut l'être jusqu'à la fin de la saison (cas d'un finaliste continental qui joue sa
montée ou son maintien) : les manches et les tours suivants le suivent, dans l'ordre, avec trois
jours de repos. En dernier essai, le report accepte aussi une date réservée ; un tour de coupe
tiré plus tard fait alors bouger ce match à son tour. Un championnat qui a plusieurs matchs d'appui
les attend tous avant de se clore. Si rien ne convient,
c'est un défaut du moteur (panique explicite), que les tests de masse doivent exclure. La rencontre garde sa date d'origine pour l'affichage.

### 5.12 Niveau des nations et historique inventé

**Niveau** : à la génération, chaque nation reçoit un rang de force, tiré au sort parmi 1 à N.
Le niveau de base de ses divisions s'en trouve décalé, en dixièmes de niveau : interpolation
linéaire entre une valeur pour le rang 1 et une valeur pour le rang 55, en données. La réputation
de ses clubs est décalée de même. L'échelle est **absolue** : les 8 nations du monde standard sont
les 8 plus fortes, avec les places des rangs 1 à 8 (cohérent avec §5.6) ; le monde complet va du
rang 1 au rang 40. Le calcul du score ne dépend que des écarts de force : l'équilibre national du
1a (calibrage par nation) ne change pas, et le test de calibrage du 1a reste vert.

**Historique inventé** au départ (1er juillet 2026), comme le palmarès inventé du 1a :

- coefficients des nations pour les saisons 2020-21 à 2025-26, tirés d'une courbe par rang de force
  (en données) avec un bruit seedé, de sorte que le classement de départ suive à peu près la
  force ;
- coefficients des clubs d'élite pour les mêmes saisons, selon leur réputation et leur nation ;
- tenants du titre 2025-26 de C1, C2 et C3 : trois clubs différents, tirés parmi les quatre plus
  réputés de chaque élite, avec une chance qui croît comme le cube de leurs points de la saison
  (une chance selon la seule réputation donnerait presque autant de titres aux petites nations) ;
- saison nationale précédente : le classement d'élite complet est inventé (le 1a n'inventait que
  les quatre premiers), avec le vainqueur et le finaliste de la coupe ; la chance d'un club croît
  comme le carré de sa réputation au-dessus de la plus basse, pour que le champion inventé soit en
  général parmi les plus réputés, comme dans une saison jouée.

La courbe de départ est calibrée par simulation de masse pour égaler l'équilibre que le jeu
atteint de lui-même. Le classement des nations ne doit pas s'effondrer ni s'inverser dès les
premières saisons.

**Valeurs retenues** (décembre 2026, `nation_levels_are_calibrated` : 40 nations, 4 graines, 10
saisons) : niveau de +3 (rang 1) à −5 (rang 55) ; historique de 23 points au rang 1, −6 % par rang,
bruit de 15 %. Mesures : les 5 nations les plus fortes gagnent 34 C1 sur 40 ; la 1re nation vaut 3,4
fois la 20e ; 38 des 40 nations de force 1 à 10 finissent dans le top 10. Valeur moyenne d'une saison,
inventée puis jouée : 23,7 et 21,2 au rang 1 ; 12,9 et 15,7 au rang 10 ; 7,1 et 5,9 au rang 20 ; 2,1 et 1,5
au rang 40. Au-delà de +5, le rapport ne monte plus par le haut.

### 5.13 Interface en ligne de commande

- `ofm classement --competition <nom>` : classement de la phase de ligue (critère de séparation
  affiché), ou les tours à élimination directe joués.
- `ofm calendrier --club <nom>` : rencontres continentales comprises ; un match décalé l'indique
  (« décalé du samedi 12 »).
- `ofm palmares` : vainqueurs des compétitions continentales.
- `ofm coefficients [--clubs]` : classement des nations (5 saisons et total), places de la saison
  n+2 par nation ; meilleurs coefficients de clubs.
- `ofm qualification --club <nom> [--nation <nom>]` : pourquoi le club est qualifié, et où ; sinon
  pourquoi il ne l'est pas (place obtenue, places de sa nation, ce qu'il aurait fallu).
- `ofm info` : saison continentale en cours, tours à venir.

### 5.14 Sauvegarde

`FORMAT_VERSION` passe à 4, sans migration (avant la première version publique). Nouvelles
tables : coefficients, raisons de qualification, dates d'origine des rencontres décalées, rang de
force des nations ; les règles continentales voyagent dans la section des règles.

### 5.15 Explicabilité

Chaque participation continentale porte sa **raison** : position en championnat (et place reçue),
vainqueur de coupe, place passée au championnat (de qui, pourquoi), tenant du titre, place de
performance, repêché (de quel tour de quelle compétition), exempté, monté par rééquilibrage ou descendu
faute de place. Le tour affiché est le premier que le club joue vraiment.
On garde aussi le rang de la nation et la ligne de la liste d'accès. L'absence de qualification
se calcule à la demande : la dernière place qualificative de la nation, la position du club,
l'écart.

## 6. Critère de sortie et tests

**Critère de sortie du jalon 1b** (SPEC §22) : sur un monde de 40 nations, trois saisons
continentales consécutives se déroulent sans intervention. Les trois phases de ligue réunissent
36 clubs. Chaque engagé porte sa raison de qualification. Aucun club ne joue deux matchs à moins
de 3 jours d'écart. Les coefficients de fin de saison fixent la liste d'accès de la saison n+2.
Deux exécutions de même graine donnent le même état (hash).

Tests attendus, en plus du critère :

- unitaires : attribution des places (vainqueur de coupe déjà qualifié, tenant qualifié par son
  championnat, place de performance, cascade de places) ; plan des tours avec rangs vides
  (exemptions, tour du bas qui rétrécit, descente des entrants directs dans un petit monde) ; tirage de la phase de ligue (contraintes
  vérifiées sur de nombreuses graines, aboutit toujours) ; journées (une fois par journée, pas
  trois matchs de suite au même endroit, villes) ; critères de classement ; tableau final (paires,
  moitiés, retour chez le mieux placé) ; barèmes de coefficient sur des cas calculés à la main ;
  dates continentales sur 28 saisons ;
- monde standard : une saison complète se joue, C1 et C2 réduites, C3 non jouée ;
- monde démo : aucune compétition continentale, rien ne change du 1a ;
- repos : sur tous les clubs et toutes les rencontres d'une saison, l'écart minimal est de 3 jours ;
- calibrage, par simulation de masse sur le monde de 40 nations : sur 10 saisons, les clubs des
  5 nations les plus fortes gagnent au moins 60 % des C1 (la réalité dépasse 90 % depuis 2000) ;
  le rapport entre le coefficient du 1er et celui du 20e reste entre 3 et 6 (environ 4,3 en
  réalité) ; le classement de départ et celui après 10 saisons restent proches ;
- budgets : journée de phase de ligue dans le monde complet < 1 s ; sauvegarde et chargement
  < 2 s.

## 7. Laissé au constructeur

Algorithme exact du tirage sous contraintes et de la répartition en journées (retour arrière,
recherche, pourvu que ce soit seedé et toujours fini), mise en œuvre du plan des tours,
disposition des fichiers de données, type exact de la portée d'une saison ou d'une compétition,
mise en forme de la CLI, valeurs du niveau des nations et de la courbe de départ (calibrées par
les tests du §6).

## 8. Choix faits sans le porteur (à relire)

1. **Référence** : le système européen actuel (cycle 2024-2027, saison 2026-27), parce que nos
   calendriers et le 1a sont européens et que les nations sur l'année civile y vivent comme les
   nations nordiques réelles.
2. **Une confédération = tout le monde généré.**
3. **Petits mondes** : places réelles par rang, compétitions plus petites ; en dessous de
   12 clubs, la compétition ne se joue pas (§5.7). Le monde standard n'a pas de C3.
4. **Niveau des nations** ajouté à la génération (§5.12), sur une échelle absolue de 55 rangs.
5. **Tirages** le lendemain du tour précédent, sans « vainqueur du match X ».
6. **Protection des nations dans les tours préliminaires** : notre lecture de la pratique réelle,
   non confirmée par les sources lues (annexe A).
7. **Plancher des points de club en C2 et C3** : notre lecture de « minimum, ne s'ajoute pas ».
8. **Stade des finales** tiré à l'ouverture de la saison ; la réalité l'attribue des années à
   l'avance.
9. **Noms** : C1 « Coupe des Étoiles », C2 « Coupe Continentale », C3 « Trophée Continental »,
   supercoupe « Supercoupe Continentale » (en données, modifiables).
10. **Pas de plafond de clubs par nation en C1** ni de restrictions politiques.

### Décisions prises pendant la réalisation

Ce qui a été décidé en cours de route, avec le coût si la décision est fausse. « Tâche » renvoie au
plan ; « Revue » à la relecture finale.

- **Tâche 1** : from_continental_texts prend aussi &Defaults (vérification des dates au chargement) — le plan ne fixait pas la signature — coût nul.
- **Tâche 1** : dates en « jour de semaine à partir du » choisies pour donner 2026-27 et rester hors des pauses sur 28 ans (J4 C1 mardi ≥ 28 oct., pas « le plus proche du 30 oct. » qui donnait le 27 oct.) — le plan se trompait — aucun.
- **Tâche 1** : empreintes DEMO_FINGERPRINT et DEMO_SEASON_FINGERPRINT mises à jour dès la tâche 1 (les règles sauvegardées gagnent un champ), état simulé vérifié identique — le plan les prévoyait en Task 9 — aucun.
- **Tâche 2** : continental_weeks exclut finales et supercoupe (matchs uniques ; sinon barrages et matchs d'appui nationaux de fin mai deviennent infaisables) — conception §5.11 mise à jour — coût : un finaliste voit plus souvent un match national décalé.
- **Tâche 2** : test plan.rs `shipped_calendars_leave_continental_weeks_free` non ajouté : `shipped_data_is_feasible_over_a_full_calendar_cycle` couvre déjà (plan_league refuse un jour réservé dans une semaine continentale) — aucun.
- **Tâche 2** : calendar-year de fin février à fin novembre, supercoupe de mi-saison mercredi ≥ 12 nov., match d'appui lundi ≥ 1er déc., barrages entre les semaines de décembre ; autumn-spring-break commence le 1er août — 38 journées sinon infaisables — calendriers moins proches du 1a.
- **Tâche 3** : bracket_size créé dès la tâche 3 dans bracket.rs (le bonus de place d'une phase réduite en dépend) — la tâche 8 complète ce fichier — aucun.
- **Tâche 4** : à valeur égale un club garde sa place de championnat, la place de tenant est libérée (la conception disait l'inverse au point 2 et se contredisait au point 5) — comportement réel, conception corrigée — si faux : tenant compté en titre au lieu du championnat, une place de rééquilibrage en moins
- **Tâche 4** : un tenant entré par son titre perd sa place nationale moins bonne, sans héritier (le plan la faisait descendre) — précédent réel de 2021 (7e, vainqueur de C2 : aucun club de sa nation en C3) ; le texte exact du règlement 2024-27 n'a pas pu être lu — si faux : une place nationale de moins pour cette nation cette saison-là
- **Tâche 4** : `domestic_berths` renvoie `Place { League, Performance, Cup }` au lieu de `Option<u8>` — la place de performance et celle de la coupe étaient indiscernables — sans coût
- **Tâche 4** : le vainqueur de coupe 5e d'une nation à place de performance prend la C1 (le plan la donnait au 6e) — comportement réel — si faux : 5e et 6e échangent leurs places
- **Tâche 5** : une place libre se comble par le bas (tours du haut à leur taille réelle, tour le plus bas qui rétrécit), pas par des exemptions au tour du haut comme le disait le plan — relevé sur les saisons réelles 2024-25, 2025-26, 2026-27 — si faux : mêmes clubs en phase de ligue, seuls les tours préliminaires changent
- **Tâche 5** : place de tenant de C3 libérée = échelle des vainqueurs de coupe par rang de nation (`rebalance = "cup"`) — déduit de 2025-26 (rang 34 passe de C3 en C2, rangs suivants montent) ; le club qui prend la place directe elle-même n'est pas décrit par la source — si faux : la 8e nation gagne une place directe à la place d'une autre
- **Tâche 5** : interfaces `AccessRank`, `Filled`, `next_entry` au lieu de celles du plan ; tâches 12 et 13 à adapter — sans coût
- **Tâche 6** : taille de C3 multiple de 12 (`LeaguePhase::step`) et non de 6 — un chapeau impair avec un seul adversaire par chapeau est impossible à tirer — sans coût (petits mondes seulement)
- **Tâche 6** : une fois à domicile et une fois à l'extérieur sur chaque paire de journées (1-2, 3-4…) — couvre « jamais trois de suite » et la règle réelle des deux premières et deux dernières journées (de mémoire, non vérifiée) — si faux : calendrier un peu plus régulier que le vrai
- **Tâche 6** : relâchement des nations décidé par comptage (preuve d'infaisabilité) avant d'essayer 200 tirages — mesuré : 475 champs en échec sur 2 700, tous infaisables — sans coût
- **Tâche 9** : index `qualification_by_entry` et `continental_by_edition` en `BTreeMap` et non en `Vec<Option<u32>>` — les entrées nationales sont des milliers de fois plus nombreuses, un vecteur parallèle gaspillerait la mémoire — coût si faux : recherche en log n au lieu de O(1).
- **Tâche 9** : `CEDT` est bornée par taille (1 Mio, comme `RULE`) et non par le budget de lignes, car ses lignes contiennent un `Vec` — coût si faux : refus au chargement au-delà d'environ 2 500 saisons.
- **Tâche 10** : tirage du classement national inventé et de la coupe au carré de la réputation au-dessus du minimum, et non à la réputation brute — la réputation brute donnait un champion presque uniforme, contraire aux saisons jouées — coût si faux : première saison européenne un peu trop favorable aux gros clubs.
- **Tâche 10** : tenants inventés tirés au cube des points de la dernière saison parmi les 4 meilleurs clubs de chaque nation — à la réputation brute, une nation de rang 40 gagnait presque aussi souvent que la première — coût si faux : trois tenants initiaux trop souvent issus des nations fortes.
- **Tâche 10** : la réputation baisse depuis 0 pour la meilleure nation (jamais au-dessus de 10 000) au lieu de monter puis d'être bornée — garde l'ordre des clubs — aucun.
- **Tâche 10** : `first_year` = première saison continentale commençant à la date de départ ou après (et non celle qui la contient) — jamais de tour préliminaire dans le passé ; identique pour le 1er juillet 2026 — aucun.
- **Tâche 10** : le test « nation 1 première 9 graines sur 10 » est remplacé par « chaque nation à 6 rangs au plus de sa force, 10 graines » : avec 15 % de bruit et 5 % d'écart entre voisines, le premier test est faux par construction — aucun.
- **Tâche 11** : décalage en chaîne (jusqu'à 4 autres rencontres) et changement de jour d'un match continental dans sa journée, au lieu de « la nationale bouge de ±3 jours, sinon panique » — jeudi puis mardi suivant pour deux adversaires de championnat n'a aucune solution autrement, cas courant dans le monde complet — coût si faux : quelques matchs du mardi joués le mercredi.
- **Tâche 11** : deux rencontres nationales trop proches passent par le même solveur au lieu d'une panique — le test `nothing_moves_without_a_conflict` prouve que le planificateur national n'en crée pas — coût si faux : un défaut du planificateur corrigé en silence.
- **Tâche 11** : les dates réservées sont une préférence (second essai sans elles) — coût si faux : un match déplacé peut l'être à nouveau au tirage d'un tour de coupe.
- **Tâche 12** : la saison continentale est close par l'ouverture de la suivante (mi-juin) et non le 30 juin — les tirages et les places de performance lisent les coefficients de la saison qui s'achève ; `check_continental` refuse désormais une ouverture avant la dernière finale — coût si faux : aucun, la saison est finie depuis début juin.
- **Tâche 12** : pas de refus d'un calendrier national qui finit après l'ouverture : la nation qualifie par sa saison d'avant (spec mise à jour) — coût si faux : qualifiés d'un an de retard pour un calendrier moddé ainsi.
- **Tâche 12** : pas de supercoupe quand la première compétition ne se joue pas (monde à une nation) — aucun.
- **Tâche 13** : les tours sans match sont franchis en lisant leurs sources (`feeders`/`over`), au lieu d'un état stocké — l'agenda reconstruit reste identique à l'agenda vivant — coût si faux : aucun état à migrer.
- **Tâche 13** : deux clubs d'un même pays ne se rencontrent en tour préliminaire que si aucun tirage ne l'évite (couplage biparti) — coût si faux : une affiche nationale rare dans un petit monde.
- **Tâche 13** : l'aide de test de `rest.rs` crée une saison continentale close, sinon le moteur y tirerait des tours sans plan — aucun effet sur le jeu.
- **Tâche 14** : « deux clubs d'une même ville ne reçoivent pas le même soir » est garanti par le tirage, pas après un déplacement pour le repos (le repos passe avant, une solution n'existe pas toujours) — spec mise à jour — coût si faux : un soir commun, rare (0 paire de voisins sur les 760 clubs d'élite du monde complet).
- **Tâche 14** : le tenant tête du chapeau 1 = vainqueur de l'édition précédente de la même compétition, sans test sur le rang (seule la C1 a son tenant dans son propre tableau) — aucun coût.
- **Tâche 14** : les rencontres d'une journée sont toutes créées avant le contrôle de repos (`create_match`), au lieu d'une par une — aucun coût.
- **Tâche 15** : les éliminés de la phase finale reçoivent leur bilan à la fin de leur tour, pas tous après la finale — même résultat final, et l'état « encore en course » se lit partout de la même façon.
- **Tâche 15** : les deux manches d'une affiche se jouent le même soir de leur semaine (mardi-mardi ou mercredi-mercredi), soir tiré au sort — coût si faux : purement cosmétique.
- **Tâche 15** : un match de championnat qu'aucun jour voisin (±3, chaîne de 4) ne peut accueillir est reporté au premier jour libre de ses deux clubs avant la fin du championnat, comme un match reporté réel — trouvé par `a_played_season_keeps_every_team_rested` (finaliste de C2 sur l'année civile) — coût si faux : un match joué des semaines plus tard au lieu d'une panique.
- **Tâche 16** : la saison continentale est close (et ses coefficients écrits) dans `continental::open`, `season.rs` n'est pas touché — suite de la décision de la tâche 12.
- **Tâche 16** : le coefficient de nation compte la saison en cours en direct (comme le classement réel affiché), le coefficient de club seulement les saisons closes, celui des tirages — coût si faux : affichage de la CLI.
- **Tâche 17** : avant le tirage de la phase de ligue, `classement` montre les tours préliminaires ; les scores des deux manches se lisent du point de vue du premier club nommé, avec le qualifié en bout de ligne — cosmétique.
- **Tâche 17** : `info` montre les prochains matchs de chaque compétition plutôt que le prochain tirage — cosmétique.
- **Tâche 17** : `qualification` d'un club non qualifié lit les places réellement prises par sa nation cette saison (la dernière position qui a donné une place), pas la liste d'accès théorique — coût si faux : aucun, c'est le constat exact.
- **Tâche 18** : un barrage ou un match d'appui peut être reporté jusqu'à la fin de la saison, et la suite des barrages le suit (le plan ne prévoyait que ±3 jours) — un finaliste continental qui joue les barrages bloquait la partie — coût si faux : barrages finissant jusque fin juin dans de rares cas.
- **Tâche 18** : le test des clubs d'une même ville jugeait la C1 après son tirage et passait par chance : il ne juge plus que C2 et C3 — coût si faux : aucun, même code pour les trois.
- **Tâche 18** : niveau des nations de +3 à −5 et historique 23 points, −6 % par rang (mesures dans la conception §5.12) — coût si faux : une ligne de données à changer.
- **Revue** : le relâchement du tirage se relit dans les rencontres au lieu d'être sauvegardé — une donnée dérivable ne se stocke pas, le format ne change pas — coût si faux : un tirage assoupli sans effet visible n'est pas signalé.
- **Revue** : taille de sauvegarde du monde complet au-dessus de 50 Mo après plusieurs saisons (écarté par le relecteur) — vient surtout des matchs nationaux du 1a, le budget vérifié en CI porte sur le monde standard — coût si faux : sauvegardes de 55 Mo et plus en longue partie sur le monde complet, à traiter avec l'archivage des vieux matchs.
- **Revue** : création refusée pour 40 clubs par nation sur l'année civile (écarté par le relecteur) — message clair, aucun préréglage concerné — coût si faux : une taille de monde sur mesure à changer.

### Reste à faire, sans urgence

- une nation sur l'année civile à un seul club est qualifiée par sa saison en cours (même club, sans effet)
- une manche de barrage créée plus tard que prévu n'affiche pas « décalé du »
- SAVE-FORMAT.md, la phrase sur l'agenda reconstruit oublie l'ouverture et les tirages continentaux, et l'historique des versions n'est pas dans l'ordre
- rien ne vérifie qu'un barrage repoussé reste avant la fin de saison avec un calendrier moddé
- pas d'avertissement à la création quand un calendrier finit après l'ouverture européenne (la nation est alors qualifiée par l'année d'avant)

## Références

- SPEC §4.1 (nation, niveau de développement), §5 (calendrier), §10 (compétitions), §22 (jalons).
- Conception du jalon 1a (`2026-12-10-jalon-1a-saison-nationale-design.md`) : formats de base,
  calendrier, résultats grossiers, palmarès inventé.
- KNOWN-ISSUES : explicabilité des qualifications, déterminisme.

## Annexe A — Pratiques réelles retenues

Faits publics vérifiés le 2026-12-14 sur les pages encyclopédiques des éditions 2026-27 des trois
compétitions, de leur phase de ligue et des coefficients. « Lecture » signale ce que les sources
lues ne disaient pas en toutes lettres.

| Sujet | Pratique réelle | Effet |
|---|---|---|
| Compétitions | trois coupes de clubs par saison, plus une supercoupe en août | C1, C2, C3, supercoupe |
| Phase de ligue | 36 clubs, 4 chapeaux de 9 au coefficient, tenant tête du chapeau 1 ; 8 matchs, 2 adversaires par chapeau, un à domicile, un à l'extérieur ; pas d'adversaire de sa nation, au plus 2 d'une même nation | §5.8 |
| Phase de ligue C3 | 6 matchs, 6 chapeaux de 6, un adversaire par chapeau (lecture) | §5.8 |
| Départages | différence de buts, buts, buts à l'extérieur, victoires, victoires à l'extérieur, points puis différence puis buts cumulés des adversaires, points disciplinaires, coefficient | §5.8 |
| Issue de la phase | 1-8 en 8es, 9-24 en barrages (9-16 têtes de série), 25-36 éliminés de toute coupe | §5.8 |
| Barrages | paires fixes 9/10-23/24, 11/12-21/22, 13/14-19/20, 15/16-17/18 ; pas de protection des nations | §5.9 |
| 8es et tableau | 1-8 têtes de série contre les vainqueurs des barrages, tableau fixe ; le 1er et le 2e dans deux moitiés (lecture) | §5.9 |
| Aller-retour | cumul, prolongation sans but à l'extérieur, tirs au but ; retour chez le mieux classé, le vainqueur hérite de la place de l'éliminé | §5.9 |
| Finale | match unique, stade fixé d'avance ; C1 samedi 5 juin 2027, C2 mercredi 26 mai, C3 mercredi 2 juin | §5.9 |
| Dates 2026-27 | qualifications 7 juillet-27 août ; C1 journées 8-10 sept., 13-14 oct., 20-21 oct., 3-4 nov., 24-25 nov., 8-9 déc., 19-20 janv., 27 janv. ; barrages 16-17 et 23-24 févr. ; 8es 9-10 et 16-17 mars ; quarts 6-7 et 13-14 avril ; demies 27-28 avril et 4-5 mai | §5.11 |
| Jours | C1 mardi-mercredi (1re journée du mardi au jeudi, dernière un seul jour) ; C2 jeudi ; C3 jeudi, qualifications du mardi au jeudi | §5.8, §5.11 |
| Accès par rang | C1 : rangs 1-5 quatre clubs, 6 trois, 7-15 deux, 16-55 un ; C2 : rangs 1-12 deux, 13-33 un ; C3 : rangs 1-12 un, 13-33 deux, 34-50 trois | annexe B |
| Places de performance | les deux nations au meilleur coefficient de la saison écoulée : une place de plus en phase de ligue de C1 | §5.6 |
| Tenants | vainqueurs de C1 et C2 en phase de ligue de C1 s'ils ne sont pas qualifiés par leur championnat ; vainqueur de C3 en phase de ligue de C2 sauf s'il est qualifié en C1 | §5.6 |
| Rééquilibrage | une place libérée est prise par le club au meilleur coefficient du tour inférieur, en cascade | §5.6, §5.7 |
| Vainqueur de coupe déjà qualifié | sa place passe au mieux classé non qualifié du championnat (lecture, non trouvée en toutes lettres) | §5.6 |
| Coefficient nation | 2 points la victoire, 1 le nul, moitié en qualification ; prolongation comptée, tirs au but non ; bonus du tableau §5.5 ; divisé par le nombre de clubs engagés, tronqué au millième ; somme sur 5 saisons ; le classement de fin de saison n fixe la saison n+2 | §5.5 |
| Coefficient club | max(points du club sur 5 saisons, 20 % du coefficient de sa nation) ; qualification comptée seulement en cas d'élimination (C3 : 1 / 1,5 / 2 / 2,5) ; minimum de phase de ligue 3 (C2) et 2,5 (C3) | §5.5 |
| Tours préliminaires | têtes de série au coefficient ; même nation interdite (lecture) | §5.7 |

## Annexe B — Liste d'accès par défaut (rangs 1 à 55)

Liste réelle du cycle 2024-2027, avant les rééquilibrages propres à chaque saison. « Repêchés »
désigne les perdants d'un tour d'une compétition supérieure.

**C1**

| Tour | Voie des champions | Voie de la ligue |
|---|---|---|
| Q1 (32) | champions des rangs 23 à 54 | — |
| Q2 (24 + 6) | 8 champions des rangs 15 à 22, 16 vainqueurs de Q1 | 6 deuxièmes des rangs 10 à 15 |
| Q3 (12 + 8) | 12 vainqueurs de Q2 | 3 deuxièmes des rangs 7 à 9, le 3e du rang 6, le 4e du rang 5, 3 vainqueurs de Q2 |
| Barrage (10 + 4) | 4 champions des rangs 11 à 14, 6 vainqueurs de Q3 | 4 vainqueurs de Q3 |
| Phase de ligue (36) | tenant de C1, tenant de C2, 2 places de performance, champions des rangs 1 à 10, deuxièmes des rangs 1 à 6, troisièmes des rangs 1 à 5, quatrièmes des rangs 1 à 4, 5 vainqueurs du barrage (champions), 2 (ligue) | |

**C2**

| Tour | Entrants |
|---|---|
| Q1 (18) | vainqueurs de coupe des rangs 16 à 33 |
| Q2 (16) | troisièmes des rangs 7 à 12, le 4e du rang 6, 9 vainqueurs de Q1 |
| Q3 champions (12) | 12 repêchés de Q2 de C1 (champions) |
| Q3 principale (14) | vainqueurs de coupe des rangs 13 à 15, 8 vainqueurs de Q2, 3 repêchés de Q2 de C1 (ligue) |
| Barrage (24) | vainqueurs de coupe des rangs 8 à 12, 6 vainqueurs de Q3 champions, 7 de Q3 principale, 6 repêchés de Q3 de C1 (champions) |
| Phase de ligue (36) | tenant de C3, vainqueurs de coupe des rangs 1 à 7, cinquièmes des rangs 1 à 5, 12 vainqueurs du barrage, 5 repêchés du barrage de C1 (champions), 6 repêchés de Q3 et du barrage de C1 (ligue) |

**C3**

| Tour | Entrants |
|---|---|
| Q1 (58) | vainqueurs de coupe des rangs 39 à 55, deuxièmes des rangs 34 à 54, troisièmes des rangs 30 à 49 |
| Q2 champions (16) | 16 repêchés de Q1 de C1 |
| Q2 principale (88) | vainqueurs de coupe des rangs 34 à 38, deuxièmes des rangs 16 à 33, troisièmes des rangs 13 à 29, quatrièmes des rangs 7 à 15, le 5e du rang 6, 29 vainqueurs de Q1, 9 repêchés de Q1 de C2 |
| Q3 champions (8) | 8 vainqueurs de Q2 champions |
| Q3 principale (52) | 44 vainqueurs de Q2 principale, 8 repêchés de Q2 de C2 |
| Barrage champions (10) | 4 vainqueurs de Q3 champions, 6 repêchés de Q3 de C2 (champions) |
| Barrage principale (38) | sixièmes des rangs 1 à 5, 26 vainqueurs de Q3 principale, 7 repêchés de Q3 de C2 (principale) |
| Phase de ligue (36) | 5 vainqueurs du barrage champions, 19 de la principale, 12 repêchés du barrage de C2 |

Les nombres réels comptent une exception propre à l'Europe : une nation sans championnat, qui n'a
que sa place de coupe. Notre monde n'a que des nations avec championnat ; pour garder les totaux
réels exacts (32 champions en Q1 de C1, 58 clubs en Q1 de C3, tous les tours pairs), **le rang 55
joue ce rôle** : seule sa coupe le qualifie, et les troisièmes de C3 s'arrêtent au rang 49 (choix
du constructeur). Avec ces totaux, un monde de 55 nations remplit exactement les trois phases de
ligue, et un monde plus petit ne peut qu'en manquer (chaque tour est croissant en son nombre
d'engagés) : le rééquilibrage du §5.7 ne fait alors que des exemptions.

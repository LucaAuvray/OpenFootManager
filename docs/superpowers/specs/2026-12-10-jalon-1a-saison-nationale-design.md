# Jalon 1a — saison nationale réaliste : conception

Date : 2026-12-10. Statut : relu, revu sur les pratiques réelles (annexe A), en attente de validation du porteur.

## 1. Intention

Le jalon 0 a produit un monde figé : nations, clubs, ligues, personnes, contrats, au 1er juillet
2026. Le jalon 1 (SPEC §22) le fait vivre : *une saison se déroule sans intervention*.

Le porteur du projet veut que le calendrier se comporte **comme le football réel** : chaque
championnat a son rythme de saison, les vrais jours de la semaine comptent (championnat le
week-end, coupe en semaine, finale à date fixe), les trêves et les pauses internationales sont
respectées, et une saison contient les compétitions d'une vraie saison. Le monde livré reste
fictif (charte) : les nations inventées suivent des modèles de saison inspirés du réel, et les vrais
championnats arriveront par import communautaire (jalon 7). On imite le football réel, jamais un
jeu existant.

Le jalon 1 est découpé en deux, dans cet ordre :

- **1a (ce document)** : la saison nationale réaliste ;
- **1b** : les coupes continentales (qualification par le classement ou la coupe, poules puis
  élimination directe, nations sur l'année civile qualifiées par leur saison précédente).

Le critère de sortie du jalon 1 se vérifie dès 1a. 1b s'appuie sur les fondations posées ici.

## 2. Objectifs, non-objectifs, anti-objectifs

### Objectifs

1. Un **calendrier de saison par nation**, tiré d'un modèle décrit en données. Trois modèles
   livrés : août-mai avec trêve d'hiver ; août-mai sans trêve, avec des journées pendant les
   fêtes ; année civile (du printemps à fin novembre, avec une pause autour de la fenêtre
   internationale de juin).
2. Des **pyramides variées** : taille de l'élite, nombre de divisions, montées et descentes,
   barrages ou non, critères de départage, tout cela décrit par des **profils de nation** en
   données. Le générateur attribue à chaque nation un profil et un modèle de calendrier.
3. Les compétitions d'une saison nationale :
   - **championnat** à N rencontres contre chaque adversaire (2 par défaut) ;
   - **barrages** (duel ou échelle, adversaires désignés par le classement, §5.6) ;
   - **coupe nationale** ouverte à toutes les divisions, entrée échelonnée par division, tirage
     au sort à chaque tour, match unique le week-end ou en semaine selon le tour, finale à date
     fixe sur terrain neutre ;
   - **supercoupe** : champion contre vainqueur de la coupe nationale, en ouverture de saison ou
     en cours de saison, à deux ou à quatre clubs selon le profil.
4. Un **calendrier généré par des règles**, jamais écrit à la main : journée de championnat
   répartie sur son week-end, trêves, pauses internationales bloquées, repos minimum entre deux
   matchs d'une équipe, coupe et championnat qui ne se chevauchent pas.
5. Des **résultats grossiers** : score tiré selon la force de l'effectif et l'avantage du terrain.
   Remplacé par le moteur de match au jalon 2.
6. La **fin de saison** : titres, barrages, montées et descentes appliqués, saison suivante créée
   avec son calendrier, puis enchaînement sans limite de saisons.
7. L'**historique daté** : tous les résultats, et la division de chaque équipe à chaque saison
   (« où jouait ce club en saison 3 ? » se répond sans rejouer l'historique).
8. L'**explicabilité** : un classement dit quel critère a départagé deux équipes à égalité de
   points ; chaque montée, descente, qualification en barrage ou élimination porte sa raison.
9. Une **CLI** pour suivre une saison avant l'interface du jalon 6 : `simuler`, `classement`,
   `calendrier`, `palmares`.
10. **Déterminisme et budgets** : même graine ⇒ même saison au match près, sur toutes les
    plateformes ; budgets de journée et de saison vérifiés en CI.

Chaque règle de ce document s'appuie sur une pratique réelle vérifiée (annexe A), jamais sur un jeu.

### Non-objectifs (1a)

- Coupes continentales : jalon 1b.
- Sélections nationales et matchs internationaux (v3) : les pauses internationales bloquent
  seulement des dates.
- Équipes de jeunes en compétition : seules les équipes premières jouent. Les championnats de
  jeunes existent dans la réalité et viendront plus tard.
- Changement de calendrier d'une nation en cours de partie (passage de l'année civile à août-mai,
  qui arrive dans la réalité).
- Deuxième coupe nationale (coupe réservée à l'élite, etc.) dans les données livrées. Le code de
  coupe travaille par édition et ne suppose pas « une seule coupe ». **Écart assumé à
  l'implémentation** : un profil déclare **une** coupe, qui est donc la coupe qualificative pour la
  supercoupe ; aucune clé de désignation en données tant qu'une deuxième coupe n'existe pas (elle
  demanderait aussi ses propres dates dans les modèles de calendrier).
- Championnats à plusieurs phases (élite scindée en poules de haut et de bas de tableau), poules
  régionales, format suisse : nouveaux formats de base, plus tard.
- Horaires, programmation TV (choix des affiches selon leur attrait), reports, forfaits, matchs à
  rejouer (ils ne subsistent dans la réalité qu'aux tours amateurs de certaines coupes), météo,
  affluence. La règle du but à l'extérieur n'est pas prévue : elle a disparu des compétitions
  réelles.
- Critère de départage disciplinaire (cartons) : pas de cartons avant le moteur de match.
- Enjeu d'une rencontre (SPEC §10.4) : il alimente moral, médias et board, qui n'existent pas encore.
- Suspensions, blessures, fatigue, progression, retraite, transferts, finances, primes.
- Actualités et boîte de réception.
- Langage de règles général (conditions, effets, priorités) et scripts : écartés (§4).
- Import de données réelles : jalon 7.
- Parallélisme des matchs d'une journée : inutile à ce coût de calcul.

### Anti-objectifs (échec même si « ça marche »)

- Reprendre le nom, les formats exacts, les noms ou les valeurs d'un jeu commercial, ou citer un
  tel jeu dans le code ou les documents.
- Un format codé pour une ligue précise (`if nation == …`) : toute différence entre ligues vient
  des données.
- Un jour simulé qui parcourt toutes les équipes, personnes ou rencontres.
- Une partie qui change de comportement parce qu'un fichier de `data/` a changé après sa création.
- Une erreur de règles découverte en cours de saison au lieu de la création de la partie.
- Un calendrier qui demande une correction à la main pour être jouable.

## 3. Contraintes

- Invariants de `CLAUDE.md`, en particulier : identifiants stables (2), relations datées (4),
  file d'échéances (5), déterminisme (6), règles en données (7), explicabilité (10),
  sauvegarde (12).
- Budgets (`--release`, échec du build si dépassement) : journée complète < 1 s ; saison complète
  d'une nation à 3 divisions < 2 min ; sauvegarde du monde standard < 2 s et < 50 Mo, y compris
  avec l'historique d'une saison ; chargement < 2 s.
- Aucune dépendance graphique, réseau ou plateforme dans les crates de simulation.
- Calcul en entiers pour tout ce qui influe sur le résultat (pas de fonction transcendante
  flottante) : le résultat doit être identique sous Linux et Windows.
- Valeurs d'équilibrage dans des fichiers de données, calibrées par simulation, jamais recopiées.

## 4. Approches envisagées

| Approche | Principe | Pour | Contre |
|---|---|---|---|
| **A. Formats de base paramétrés** (retenue) | Un petit vocabulaire codé une fois en Rust (championnat, élimination directe, barrage, supercoupe, passages entre compétitions, départages) ; chaque nation et compétition est un fichier qui les assemble, avec héritage | rapide, testable, explicable ; 1b n'ajoute qu'un format (poules) | une forme inédite (format suisse…) demande un nouveau format de base en Rust |
| B. Langage de règles | conditions, effets, priorités interprétés depuis les fichiers | tout s'écrit en fichier | un interpréteur à écrire et déboguer, plus lent, explications plus dures, coût payé avant le besoin (jalon 7) |
| C. Scripts embarqués | les règles sont du code de script (Lua ou équivalent) | puissance maximale pour les mods | dépendance lourde, déterminisme et sécurité à garantir, règles moins lisibles |

**Choix du porteur : A.** Une nouvelle ligue qui réutilise les formats existants s'ajoute sans
recompiler (invariant 7). B pourra se construire au-dessus de A au jalon 7 si les mods l'exigent.

## 5. Conception

### 5.1 Découpage

- `ofm-core` : ajoute l'**agenda d'échéances** (file triée par date, ordre stable à date égale),
  le **jour de la semaine** d'une `Date`, et de nouveaux flux RNG à valeur explicite (calendrier,
  tirages, résultats).
- `ofm-rules` (nouvelle crate) : types des règles (désérialisés depuis TOML), résolution de
  l'héritage, validation avec erreurs lisibles, et les **algorithmes purs** des formats de base :
  génération des rencontres d'un championnat, appariement d'un tour à élimination directe,
  classement avec départages et explication, résolution des dates. Ne dépend pas de `ofm-world`.
- `ofm-world` : nouvelles tables (§5.3), sauvegarde v2, générateur qui applique les profils.
  Dépend de `ofm-rules` pour stocker les règles résolues.
- `ofm-sim` (nouvelle crate) : la journée de simulation (agenda, matchs du jour, tirages, fin de
  saison, renouvellement des contrats). Dépend de `ofm-core`, `ofm-rules`, `ofm-world`.
- `ofm-cli` : nouvelles commandes.

### 5.2 Données (`data/`)

Lues **à l'exécution** depuis un dossier (`data/` du dépôt par défaut) : modifier un fichier et
relancer `ofm nouveau` suffit, sans recompiler. Au moment de `nouveau`, les règles sont lues,
résolues, validées, puis **copiées dans la partie** : une partie existante n'est plus jamais
affectée par `data/`. Une règle invalide fait échouer `nouveau` avec un message qui nomme le
fichier, la clé et le problème.

Héritage : défauts communs → nation → compétition → phase (SPEC §10.2).

| Contenu | Rôle |
|---|---|
| Défauts communs | points (victoire, nul, défaite), repos minimum (3 jours entre deux matchs d'une équipe, soit au moins 72 h), pauses internationales |
| Modèles de calendrier (3) | dates de la saison, du championnat, trêve, pause d'été, jours fériés joués, jours du week-end sur lesquels se répartit une journée (exemple : vendredi, samedi, dimanche, avec le nombre de matchs par jour), jour des tours en semaine, dates de la supercoupe, de la finale de coupe et des barrages |
| Profils de nation (plusieurs) | pyramide (taille de l'élite, taille visée des divisions inférieures), montées et descentes par frontière, barrages, coupe (tours et division d'entrée), supercoupe, critères de départage |
| Équilibrage des résultats | valeurs du modèle de score (§5.7) |

Les **dates sont des règles** relatives à l'année de la saison (« deuxième samedi d'août »,
« samedi le plus proche du 25 mai »), résolues en dates réelles pour chaque saison. Les pauses
internationales sont des intervalles décrits de la même façon, communs au monde, sur le modèle du
calendrier international réel : quatre fenêtres par an, en mars (9 jours), en juin (9 jours), fin
septembre-début octobre (16 jours) et en novembre (9 jours).

**Un profil s'adapte à la nation, pas l'inverse.** Les effectifs de la SPEC §3 ne changent pas
(500 clubs en standard, 6 000 en complet, répartis par `clubs_per_nation`) : le profil donne la
taille de l'élite et la taille visée des divisions inférieures, et le générateur en déduit le
nombre de divisions et leurs tailles exactes pour le nombre de clubs de la nation (63 en standard,
150 en complet). Tous les clubs sont dans la pyramide : aucun club ne reste sans championnat.

Les modèles de calendrier **réservent dès 1a les semaines continentales** (des milieux de semaine
bloqués, inutilisés en 1a) : 1b y placera ses rencontres sans retoucher l'ordonnanceur. Le modèle de
données d'une compétition sans nation, à cheval sur des saisons différentes, est laissé à 1b :
avant la première version publique, un changement de format ne coûte qu'un `FORMAT_VERSION`.

Les profils et modèles livrés sont les nôtres. Ils s'inspirent de grandes familles réelles
(élite à 18 ou 20, barrage de maintien ou non, trêve ou non), sans reprendre une ligue précise.

### 5.3 Modèle du monde

Nouvelles entités, toutes à identifiant stable, en tables contiguës :

- **Saison** : une nation, un libellé (« 2026-27 », « 2027 »), un début, une fin, son modèle de
  calendrier. Chaque nation a ses propres saisons.
- **Édition** : une compétition pendant une saison (la compétition reste l'entité durable : son nom,
  sa nation, son type, son niveau). Types de compétition : championnat, coupe, supercoupe,
  barrage.
- **Participation** : une équipe dans une édition (avec le tour d'entrée pour une coupe). C'est
  l'**appartenance datée** : la division d'une équipe à une date se déduit de sa participation à
  l'édition de championnat dont la saison couvre cette date. `Team::league` disparaît, remplacé par
  cette relation.
- **Rencontre** : édition, tour ou journée, date, équipe à domicile, équipe à l'extérieur, stade,
  et le résultat une fois joué (score, score après prolongation, tirs au but).
- **Bilan** : le résultat final d'une équipe dans une édition close (position, titre, montée,
  descente, élimination…) avec sa raison (§5.9).
- **Règles résolues** de chaque compétition et des modèles de calendrier, copiées à la création.

Index dérivés (reconstruits au chargement, jamais sauvegardés) : participations par équipe et par
édition, rencontres par édition et par date, saison courante par nation, au minimum.

### 5.4 Le temps

- `Meta.today` avance d'un jour à la fois. Une journée dépile les échéances de ce jour dans un
  **ordre fixe et documenté** (par exemple : fins de saison, débuts de saison, tirages, rencontres
  par identifiant croissant, échéances de contrat).
- Échéances au jalon 1a : début et fin de saison d'une nation, tirage d'un tour de coupe, jour de
  rencontres, fin de contrat.
- L'agenda est **dérivé** des tables (saisons, rencontres non jouées, tirages à venir, fins de
  contrat) et reconstruit au chargement, comme les index : il ne peut pas se désynchroniser du monde.
- Le coût d'un jour est proportionnel au nombre d'échéances du jour : aucun parcours de toutes les
  équipes, personnes ou rencontres.

### 5.5 Calendrier

Généré au début de chaque saison d'une nation :

1. Résoudre les dates du modèle pour cette saison (début et fin du championnat, trêve, supercoupe,
   finale de coupe, barrages) et retirer les dates bloquées (trêve, pauses internationales).
2. Placer les journées de championnat sur les week-ends libres. S'il en manque, ajouter des
   journées en semaine qui respectent le repos minimum. Une journée de week-end se **répartit sur
   ses jours** (par exemple vendredi, samedi, dimanche) selon le nombre de matchs par jour du
   modèle ; l'attribution d'un match à un jour est déterministe et respecte le repos minimum. Une
   journée en semaine se joue sur un ou deux soirs.
3. Réserver les dates des tours de coupe : chaque tour dit s'il se joue le week-end (ce week-end-là,
   les divisions concernées n'ont pas de journée de championnat) ou en semaine. Les premiers tours
   (petites divisions) passent avant l'entrée des grandes, la finale est à sa date fixe.
4. Réserver les dates des barrages entre la dernière journée et la fin de saison.
5. Générer les rencontres du championnat (chaque équipe rencontre chaque autre N fois, domicile et
   extérieur équilibrés, exemptée d'une journée si le nombre d'équipes est impair). Les rencontres
   de coupe naissent au tirage de chaque tour ; celles des barrages quand le classement est connu.

Un modèle impossible à tenir (trop de journées pour la fenêtre) est une erreur de validation à la
création de la partie, pas en cours de saison.

### 5.6 Compétitions

- **Championnat** : points selon les règles ; classement par la liste ordonnée de critères du
  profil. Vocabulaire au jalon 1a : points, différence de buts générale, buts marqués, points en
  confrontations directes, différence de buts en confrontations directes, buts marqués en
  confrontations directes, victoires, victoires à l'extérieur, buts marqués à l'extérieur. Les
  profils livrés n'ont pas tous le même ordre (certains placent les confrontations directes en
  premier, d'autres la différence de buts générale), comme dans la réalité.
- **Dernier recours** (choisi par le profil) : un **match d'appui** sur terrain neutre quand la
  place est décisive (titre, montée, descente, barrage), sinon un tirage au sort ; ou le tirage au
  sort dans tous les cas. Le match d'appui est une édition à élimination directe d'un seul match,
  créée à la volée et datée avant la fin de saison. Il oppose deux équipes : une égalité parfaite
  entre trois équipes ou plus se règle par tirage au sort, même sur une ligne décisive.
- **Élimination directe** : appariement par tirage au sort ou par classement (barrages) ; match
  unique ou aller-retour, au choix par tour ; résolution d'une égalité, au choix par compétition,
  et par tour de barrage : prolongation puis tirs au but, tirs au but directs, ou qualification du
  mieux classé ; option « l'équipe de division inférieure reçoit » ; option « le mieux classé
  reçoit » (barrages) ; exempt tiré au sort si le nombre d'équipes d'un tour est impair.
- **Coupe nationale** : chaque tour déclare les divisions qui y entrent et s'il se joue le week-end
  ou en semaine ; finale chaque année sur le même stade, le plus grand de la nation.
- **Supercoupe** : le champion et le vainqueur de la coupe (celle du profil, §2) de la saison précédente ; si
  c'est le même club, le dauphin du championnat. Un seul match, tirs au but directs en cas
  d'égalité. Le profil choisit la date (ouverture de saison ou en cours de saison) et le format :
  à deux clubs, ou à quatre (champion, dauphin, vainqueur et finaliste de la coupe, demi-finales
  puis finale). Elle se joue **dès la première saison** : le générateur invente le palmarès de la
  saison précédente (§5.8).
- **Barrages** : édition propre, désignée par le classement, sous deux formes réelles :
  - **duel** entre deux divisions (exemple : avant-dernier de l'élite contre troisième de la
    division 2) ;
  - **échelle** sur plusieurs tours : chaque tour déclare quelles positions y entrent, les
    vainqueurs avancent vers les équipes mieux classées (exemple : le 5e de la division 2 va chez
    le 4e en match unique, le vainqueur va chez le 3e, puis le vainqueur affronte l'antépénultième
    de l'élite en aller-retour). Une échelle peut aussi rester interne à une division (barrage de
    montée seul, demi-finales en aller-retour puis finale sur terrain neutre).
  C'est l'élimination directe avec entrée par tour, comme la coupe, mais appariée par le classement.
  Les profils livrés utilisent les deux formes.
- **Passages** : montées et descentes directes par frontière, plus le vainqueur des barrages. La
  validation vérifie que chaque division garde sa taille d'une saison à l'autre.

### 5.7 Résultats grossiers

- **Force d'une équipe** : moyenne du niveau (`Person::level`) du meilleur onze de l'effectif sous
  contrat à la date du match (le meilleur gardien et les dix meilleurs joueurs de champ, un poste
  vide compté au niveau 1), en **dixièmes de niveau** : un entier en virgule fixe ×10, de 10 à 200.
- **Niveau des clubs générés** : chaque division a un niveau de base, compté en dixièmes,
  140 − rang × 80 / nombre de divisions (division entière, rang 0 pour l'élite). Chaque club s'en écarte selon son rang de
  réputation dans sa division : 1,2 niveau au-dessus pour le plus réputé, autant en dessous pour
  le moins réputé, les autres régulièrement répartis entre les deux. Chaque joueur reçoit une
  qualité personnelle, appliquée à tous ses attributs, tirée jusqu'à 1,5 niveau de part et
  d'autre du niveau de son club, puis chaque attribut garde un petit bruit propre. Les moins de
  19 ans suivent leur club, cinq niveaux plus bas. Salaires et réputation des joueurs suivent leur
  niveau. Ces valeurs du générateur restent des constantes nommées dans son code.
  - Pyramide à quatre divisions (le monde standard) : bases 14, 12, 10 et 8 ; deux divisions
    voisines se chevauchent un peu, les meilleurs effectifs d'une division valent les derniers de
    celle du dessus.
  - Ailleurs, l'écart suit la pyramide : le monde démo (deux divisions, bases 14 et 10) ne se
    chevauche pas ; le monde complet (9 ou 10 divisions) perd 0,8 à 0,9 niveau à chaque division
    (bases 14 ; 13,2 ; 12,4… pour dix divisions).
- **Score** : chaque équipe reçoit un nombre d'occasions de base, plus l'avantage du terrain pour
  l'équipe qui reçoit ; la plus forte reçoit en plus des occasions selon l'écart, compté au
  dixième : un nombre d'occasions par niveau pour un petit écart, puis un gain qui s'aplatit vers
  un plafond, pour qu'un club de bien plus bas garde une vraie chance en coupe (avec p = écart en
  dixièmes × occasions par niveau : plafond × p / (p + 10 × plafond), division entière). Chaque
  occasion devient un but avec une probabilité exprimée en millièmes. Calcul en entiers, flux RNG
  dédié aux résultats, graine dérivée de la rencontre.
- **Prolongation** : une fraction des occasions. **Tirs au but** : séries alternées, puis mort
  subite.
- Toutes les valeurs du score dans le fichier d'équilibrage. Cibles de calibrage (les nôtres,
  vérifiées par simulation de masse) : 2,3 à 3,0 buts par match en moyenne ; victoires à domicile
  entre 40 et 50 % ; nuls entre 22 et 30 % ; le champion de l'élite figure parmi les quatre
  effectifs les plus forts dans au moins 70 % des saisons, sans que ce soit systématique. En
  coupe, sur un match sec avec prolongation et tirs au but, une équipe de niveau moyen passe
  contre la moyenne d'une division au-dessus (2 niveaux d'écart) dans 18 à 30 % des cas, contre
  celle de trois divisions au-dessus (6 niveaux) dans 7 à 15 %.

### 5.8 Fin de saison et enchaînement

À la date de fin de saison d'une nation :

1. Toutes les éditions de la saison doivent être terminées (barrages compris) ; sinon c'est un
   défaut du moteur, pas un cas à tolérer.
2. Les bilans sont figés (positions, titres, montées, descentes, éliminations, raisons).
3. La saison suivante est créée : participations de championnat recalculées par les passages,
   participations de coupe, supercoupe, calendrier (§5.5).
4. Les index restent cohérents ; les reconstruire à ce moment est acceptable si le budget tient.

**Contrats** : les dates de contrat suivent la saison de la nation (début et fin de saison), et
non plus le 1er juillet et le 30 juin pour tout le monde. Dans la réalité, un joueur en fin de
contrat part libre ; sans marché des transferts (jalon 3), les effectifs fondraient d'une saison à
l'autre (20 % des seniors finissent en juin 2027). D'ici là, à sa date de fin, un contrat est
**prolongé automatiquement** (durée dans les données). Ce raccourci n'existe pas dans la réalité :
il est marqué `shortcut:` dans le code et remplacé par les négociations du jalon 3.

**Première saison, comme dans la réalité au 1er juillet** :
- les nations août-mai sont en intersaison et commencent leur saison 2026-27 ;
- les nations sur l'année civile sont **en pleine saison** : `nouveau` crée leur saison 2026 à sa
  vraie date de début (au printemps) et simule avec le même moteur les journées jouées jusqu'au
  1er juillet. La partie démarre avec un classement déjà en cours, de façon déterministe ;
- le générateur invente le **palmarès de la saison précédente** de chaque nation : les quatre
  premiers de l'élite (champion, dauphin, troisième, quatrième), tirés au sort parmi ses clubs,
  puis le vainqueur et le finaliste de la coupe, tirés parmi les clubs des deux premières
  divisions ; chaque tirage favorise la réputation. La première supercoupe a ainsi ses
  participants.

### 5.9 Explicabilité

- **Classement** : pour deux équipes consécutives à égalité de points, le classement fournit le
  critère qui les a départagées et les valeurs comparées (« différence de buts : +12 contre +9 »).
  Calculé à la demande par `ofm-rules` à partir des résultats.
- **Bilan** : chaque bilan porte sa raison sous forme compacte (un code et ses données) : champion ;
  montée directe (position, places de montée) ; montée ou maintien par barrage (adversaire,
  score) ; descente (position, places de descente) ; élimination (tour, adversaire, score,
  prolongation ou tirs au but) ; vainqueur de coupe ou de supercoupe.

### 5.10 CLI

- `ofm nouveau <fichier> [--taille …] [--graine …] [--donnees <dossier>]` : applique les profils
  et les modèles de `data/`.
- `ofm simuler <fichier> [--jours <n> | --jusqu-au <AAAA-MM-JJ> | --saisons <n>]` : avance puis
  enregistre (écriture atomique existante). `--saisons n` avance jusqu'à ce que chaque nation ait
  clos n saisons de plus.
- `ofm classement <fichier> [--competition <nom>]` : classement courant, avec les départages.
- `ofm calendrier <fichier> --club <nom> [--nation <nom>]` : rencontres et résultats de la saison
  courante du club ; `--nation` restreint la recherche aux clubs de cette nation.
- `ofm palmares <fichier> [--nation <nom>]` : champions, vainqueurs de coupe et de supercoupe,
  montées et descentes, saison par saison.
- `ofm info` affiche aussi la date du jour et les saisons en cours.

Un nom saisi en ligne de commande est résolu en identifiant (les chaînes ne sont jamais des clés
internes) ; un nom ambigu affiche les candidats, chaque club suivi de sa nation.

### 5.11 Sauvegarde

- `FORMAT_VERSION` passe à 2, sans migration (avant la première version publique).
- Nouvelles sections : règles résolues, saisons, éditions, participations, rencontres, bilans.
  L'agenda et les index ne sont pas sauvegardés.
- Le budget mémoire au chargement (rejet `TooLarge` des tables forgées) couvre les nouvelles tables.
- `World::validate()` couvre les nouvelles références et invariants (rencontre entre deux équipes
  de l'édition, dates dans la saison, résultat présent seulement pour une rencontre passée…).
- `docs/SAVE-FORMAT.md` décrit les nouvelles sections.

### 5.12 Déterminisme

- Nouveaux flux RNG (calendrier, tirages, résultats) à valeur explicite, jamais renumérotés ; clé
  dérivée de l'édition, du tour ou de la rencontre.
- Ordre de traitement fixe ; aucune itération sur `HashMap`/`HashSet` de la std dans du code qui
  influe sur le résultat.
- Sauvegarder en cours de saison, recharger, continuer donne exactement le même monde qu'une
  simulation sans interruption.

## 6. Critère de sortie et tests

Test automatisé du jalon (monde standard, graine fixe, trois modèles de calendrier présents) :
simuler sans intervention depuis le 1er juillet 2026 jusqu'à ce que chaque nation ait clos sa
première saison, puis vérifier :

- chaque équipe de chaque championnat a joué exactement N × (taille − 1) rencontres ;
- chaque coupe et chaque barrage a exactement un vainqueur ; chaque rencontre à élimination
  directe a un qualifié ;
- aucune équipe ne joue deux fois en moins du repos minimum ; aucune rencontre pendant une trêve
  ou une pause internationale ; chaque journée de week-end répartie sur les jours de son modèle ;
- les nations sur l'année civile démarrent la partie avec leurs journées du printemps déjà jouées ;
  chaque nation joue sa supercoupe dès la première saison ;
- montées et descentes appliquées, tailles des divisions conservées, saison suivante créée avec
  son calendrier ;
- chaque bilan a une raison ; chaque égalité de points du classement a son critère ;
- deux exécutions de même graine donnent un monde identique (empreinte) ; sauvegarde à mi-saison
  puis reprise donne le même monde ;
- une empreinte du monde démo après une saison, identique sous Linux et Windows (comme
  `DEMO_FINGERPRINT` au jalon 0).

Budgets (CI, `--release`) : journée la plus chargée du monde complet < 1 s ; saison d'une nation
à 3 divisions < 2 min ; sauvegarde et chargement du monde standard après une saison dans leurs
budgets. Test de calibrage (simulation de masse) sur les cibles du §5.7.

Chaque format de base a ses tests unitaires dans `ofm-rules` (génération d'un championnat pair et
impair, appariement, départages, résolution de dates, validation qui refuse un profil incohérent).

## 7. Documents à mettre à jour avec le code

- SPEC §22 (découpage 1a / 1b), §5 (saisons par nation, pauses internationales), §10 (formats de
  base, explication des départages).
- `CLAUDE.md` : état du projet, bloc d'architecture (`ofm-rules`, `ofm-sim`), commandes.
- `docs/SAVE-FORMAT.md` : version 2.

## 8. Laissé au constructeur

- Syntaxe exacte des fichiers TOML et des règles de date, organisation des fichiers de `data/`.
- Forme et noms des structures, découpage des modules, types d'erreur.
- Algorithmes : appariement du championnat, choix des dates en cas de surplus ou de manque de
  week-ends, adaptation d'un profil à une nation de petite taille (le monde démo, 24 clubs, doit
  fonctionner).
- Valeurs d'équilibrage, calibrées sur les cibles du §5.7.
- Structure de l'agenda, tags des nouvelles sections, présentation des sorties CLI.
- Ordre des tâches du plan.

## 9. Décisions prises par Claude (à vérifier par le porteur)

Revues le 2026-12-10 à la demande du porteur pour coller aux pratiques réelles (annexe A).

1. Trois modèles de calendrier. Au 1er juillet 2026, les nations sur l'année civile sont en pleine
   saison : leurs journées du printemps sont simulées à la création de la partie.
2. Une journée de week-end se répartit sur plusieurs jours (vendredi à dimanche, selon le modèle).
3. Supercoupe dès la première saison, grâce à un palmarès de la saison précédente inventé par le
   générateur ; tirs au but directs ; à deux ou à quatre clubs, en ouverture ou en cours de saison.
4. Dates de contrat alignées sur la saison de la nation ; prolongation automatique à échéance,
   provisoire jusqu'au jalon 3 (pas réaliste, assumé).
5. Seules les équipes premières jouent.
6. Force = meilleur onze ; modèle de score en entiers par occasions.
7. Finale de coupe chaque année sur le même stade, le plus grand de la nation.
8. Règles lues dans `data/` à l'exécution puis copiées dans la partie ; format TOML.
9. Agenda dérivé, reconstruit au chargement, jamais sauvegardé.
10. Départages : ordre des critères propre à chaque profil ; dernier recours au choix du profil
    (match d'appui pour une place décisive, sinon tirage au sort).
11. Égalité en élimination directe, au choix par tour : prolongation puis tirs au but, tirs au but
    directs, ou qualification du mieux classé. Pas de match à rejouer.
12. Les barrages sont des éditions à part entière (historique et bilans).
13. Effectifs de la SPEC §3 inchangés : le profil s'adapte au nombre de clubs de la nation, tous les
    clubs sont dans la pyramide.
14. Semaines continentales réservées dès 1a dans les modèles de calendrier ; modèle de données
    continental laissé à 1b.
15. Barrages en duel et en échelle sur plusieurs tours (au nom du « comme en réalité »).
16. Repos minimum de 3 jours entre deux matchs d'une équipe (au moins 72 h).
17. Pauses internationales sur le modèle réel : quatre fenêtres par an (mars, juin, fin
    septembre-début octobre, novembre).

## Annexe A — Pratiques réelles retenues

Faits publics sur le football réel, vérifiés le 2026-12-10, qui fondent les règles ci-dessus. Ils
décrivent des comportements, pas des données : les profils livrés restent fictifs et aucune ligue
réelle n'est reproduite telle quelle.

| Sujet | Pratique réelle | Effet sur la conception |
|---|---|---|
| Saisons sur l'année civile | championnats d'avril à fin novembre, ou de fin janvier à début décembre, avec une pause pendant la fenêtre de juin les années de grand tournoi | modèle « année civile » ; ces nations sont en cours de saison au 1er juillet |
| Changement de calendrier | une ligue est passée en 2026 de l'année civile à août-juin, avec un tournoi de transition | non-objectif de 1a, noté |
| Pauses internationales | calendrier international 2026-2030 : mars (9 j), juin (9 j), fin septembre-début octobre (16 j, 4 matchs), novembre (9 j) | dates bloquées communes au monde |
| Répartition d'une journée | une journée d'élite s'étale du vendredi au dimanche sur plusieurs créneaux | journée répartie sur les jours du modèle |
| Repos minimum | 72 h entre deux coups d'envoi, recommandé par le syndicat mondial des joueurs et annoncé par l'instance mondiale en 2025 | 3 jours minimum |
| Départages | l'ordre varie : différence de buts générale d'abord dans certains championnats, confrontations directes d'abord dans d'autres ; tirage au sort ou match d'appui sur terrain neutre en dernier recours, ce dernier pour les places décisives | ordre par profil, dernier recours au choix |
| Coupe : entrée échelonnée | les clubs de deuxième division entrent mi-novembre, ceux de l'élite aux 32es de finale en décembre ; ailleurs, tous les clubs pros entrent au premier tour | entrée déclarée par tour |
| Coupe : jour des tours | certains tours se jouent le week-end (pendant ou à côté de la trêve), d'autres le mercredi (huitièmes, quarts, demies) | chaque tour dit week-end ou semaine |
| Coupe : avantage du petit | le club de division inférieure reçoit face à un club de l'élite | option du format |
| Coupe : égalité | les matchs à rejouer ont été supprimés en 2024 dans une grande coupe, hors tours amateurs ; prolongation puis tirs au but dans la plupart des coupes, tirs au but directs dans d'autres | résolution choisie par tour, pas de match à rejouer |
| Supercoupe | match unique sans prolongation, tirs au but directs ; souvent en ouverture de saison, parfois en janvier, parfois à quatre clubs (champion, dauphin, finalistes de la coupe) | date et format par profil |
| Barrage en duel | 16e de l'élite contre 3e de la deuxième division, en aller-retour, prolongation puis tirs au but ; but à l'extérieur abandonné depuis 2021-22 | format duel, pas de but à l'extérieur |
| Barrage en échelle | 5e chez le 4e, vainqueur chez le 3e (matchs uniques, tirs au but directs), puis aller-retour contre le 16e de l'élite ; ailleurs, le mieux classé passe en cas d'égalité, sans tirs au but | format échelle, « le mieux classé reçoit », « le mieux classé passe » |
| Fin de contrat | un joueur en fin de contrat part libre | la prolongation automatique est un raccourci provisoire |

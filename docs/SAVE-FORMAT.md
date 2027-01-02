# Format de sauvegarde

Code : `crates/ofm-world/src/save.rs`. Version du format : **25**.

Une sauvegarde contient le monde canonique et rien d'autre. Les index dérivés (équipes d'un club,
contrats d'une personne…) ne sont jamais écrits : ils sont reconstruits au chargement.

## Disposition

Tous les entiers sont en little-endian.

| Position | Taille | Contenu |
|---|---|---|
| 0 | 8 | `MAGIC` = `OFMSAVE\0` |
| 8 | 4 | `FORMAT_VERSION` (u32) |
| 12 | 4 | nombre de sections (u32) |
| 16 | … | les sections, l'une après l'autre |

Chaque section :

| Taille | Contenu |
|---|---|
| 4 | tag ASCII |
| 4 | longueur des octets stockés (u32) |
| 4 | CRC-32 (IEEE) des octets stockés (u32) |
| longueur | octets stockés |

Octets stockés = taille décompressée (u32), puis une trame zstd (niveau 3). Le contenu décompressé est
la table sérialisée en postcard.

**Tables en colonnes.** `PERS`, `CONT`, `FIXT`, `PSEA` et `ACCT`, les plus lourdes, sont rangées par
colonnes : le nombre de lignes, puis le premier champ de toutes les lignes, puis le deuxième, etc., dans
l'ordre donné par `columnar!` (`crates/ofm-world/src/columns.rs`). Des valeurs de même nature côte à côte
se compressent bien mieux. Un champ oublié dans `columnar!` ne compile pas. Deux transformations réversibles
précèdent la compression :

- *un champ qui se déduit presque des autres de sa ligne* (`Related`) est écrit par écart : attributs
  autour de la moyenne de ceux qui précèdent, réputation autour de 40 par dixième de niveau, potentiel autour du niveau, poids autour de la
  taille moins 105, stade autour de celui de l'équipe à domicile, visiteur autour du receveur, minutes
  autour de 90 par titularisation et de 20 par entrée en jeu, somme des notes par sa moyenne quand elle est entière ;
- *une colonne de nombres* se range de trois façons : telle quelle (`Plain`), par écart avec la ligne du
  dessus (`Step`, pour des identifiants voisins), ou octet par octet (`Bytes` : l'octet de poids faible de
  toutes les lignes, puis le suivant…, pour des nombres dispersés).

À la clôture d'une saison, ses lignes de `PSEA` sont rangées par équipe, joueur et édition, dans les places qu'elles
occupaient ensemble : les compétitions d'un même joueur se suivent, et la table perd un huitième de son poids.

Le monde complet pèse 20 Mo à la création et 43,8 après dix saisons, jouées pour de vrai, pour un budget de 50 (48,7 au jalon 10, 43,6 au
jalon 11, avant les sélections ; 44,5 au jalon 13, 45,1 au jalon 14, 46,6 au jalon 15 et 46,4 au jalon 16, d'après le calcul ci-dessous).
`milestone4` le vérifie à chaque fois à partir de dix saisons du monde standard : la table des personnes est ramenée au nombre de personnes du monde
complet, le reste à son nombre de matchs, et 5 % sont ajoutés, car le vrai monde pèse 4 % de plus que ce calcul (43,9 Mo).
Les personnes n'en font plus qu'un tiers : un joueur sans club finit par arrêter (SPEC §18) et ne garde alors que son nom, sa naissance et son pays s'il n'a
jamais joué, soit 8 octets au lieu de 24. Le reste grandit d'environ 2,6 Mo par saison, dont la moitié pour les saisons des joueurs : toute
table qui grandit avec les saisons doit être pesée avant d'être ajoutée.

## Sections

Écrites dans cet ordre, mais lues dans n'importe quel ordre.

| Tag | Contenu |
|---|---|
| `META` | `Meta` : graine du monde, date du jour |
| `NAME` | la table des noms internés, `Vec<String>` (l'indice est le `NameId`) |
| `NATN` | `Vec<Nation>` |
| `CITY` | `Vec<City>` |
| `STAD` | `Vec<Stadium>` |
| `CLUB` | `Vec<Club>` |
| `TEAM` | `Vec<Team>` : équipes des clubs et sélections nationales |
| `COMP` | `Vec<Competition>` |
| `PERS` | `Vec<Person>` |
| `CONT` | `Vec<Contract>` |
| `RULE` | `RuleSet` : le jeu de règles résolu, stocké dans la partie (pas une table) |
| `SEAS` | `Vec<Season>` : saisons nationales, saisons continentales et éditions des compétitions entre sélections (sans nation) |
| `EDIT` | `Vec<Edition>` : une compétition pendant une saison |
| `ENTR` | `Vec<Entry>` : participations des équipes aux éditions, et points de leurs cartons au classement |
| `FIXT` | `Vec<Fixture>` : rencontres, avec leur score une fois jouées |
| `OUTC` | `Vec<Outcome>` : bilan de chaque équipe dans une édition |
| `QUAL` | `Vec<Qualification>` : pourquoi une équipe participe à une coupe continentale |
| `CEDT` | `Vec<ContinentalEdition>` : stade de la finale, taille et tours d'une édition continentale |
| `NCOE` | `Vec<NationCoefficient>` : valeur d'une saison continentale pour une nation |
| `CCOE` | `Vec<ClubCoefficient>` : valeur d'une saison continentale pour une équipe |
| `SHEE` | `Vec<MatchSheet>` : feuilles des derniers matchs, dans l'ordre où ils ont été joués |
| `PSEA` | `Vec<PlayerSeason>` : ce qu'un joueur a fait pour une équipe dans une édition |
| `BANS` | `Vec<Ban>` : suspensions à purger, triées par joueur |
| `CLAU` | `Vec<Clause>` : clauses des contrats (libération, option, obligation, pourcentage à la revente), triées par contrat |
| `PAYM` | `Vec<Payment>` : échéances d'indemnités à venir, triées ; une ligne payée disparaît |
| `ACCT` | `Vec<Account>` : compte d'un club pour une saison : ouverture, budgets, total de chaque poste |
| `SANC` | `Vec<Sanction>` : sanctions du contrôle financier |
| `TALK` | `Vec<Talk>` : issue des négociations récentes, avec sa raison ; gardées quelques jours |
| `CHNG` | `Vec<Change>` : points d'attributs gagnés ou perdus par les joueurs présents sur une feuille gardée, triés par jour puis par joueur ; le rejeu d'un match les défait, et ils partent avec les feuilles |
| `SEAT` | `Vec<Seat>` : un siège d'entraîneur par club : objectif, résultats récents, crédit, supporters, ultimatum |
| `EPIS` | `Vec<Episode>` : ce que les joueurs retiennent (reproche, promesse, mise à l'écart…), trié par joueur ; effacé après quatre mois |
| `PROM` | `Vec<Promise>` : promesses en cours, triées par joueur |
| `DEPA` | `Vec<Departure>` : entraîneurs partis dans l'année, pourquoi, et qui les a remplacés |
| `MNGR` | `Vec<Manager>` : entraîneurs humains : dernière conférence, questions déjà posées, équipe voulue, semaines d'entraînement, travail individuel, offres reçues, joueurs proposés, options d'achat à lever, blessures récentes, feuille du match commencé, rapports des recruteurs (1 000 au plus), joueurs suivis, missions |
| `DECI` | `Vec<(FixtureId, Decision)>` : ce qu'un humain a décidé pendant ses matchs, dans l'ordre ; le rejeu en a besoin, et les décisions partent avec les feuilles |
| `PACK` | `Vec<PackRef>` : identifiant, nom et version des contenus communautaires avec lesquels la partie a été créée ; pour information, la partie n'a pas besoin d'eux |
| `CALL` | `Vec<CallUp>` : joueurs appelés en sélection à la dernière fenêtre, équipe, premier et dernier jour, triés par joueur |

L'identifiant d'une ligne est son indice dans sa table.

## Lecture

Le chargement ne panique jamais sur un fichier invalide : il renvoie la première erreur rencontrée,
dans cet ordre.

1. Moins de 8 octets, ou `MAGIC` différent → `NotASave`.
2. En-tête de moins de 16 octets → `Truncated`.
3. `FORMAT_VERSION` différent → `UnsupportedVersion`.
4. Pour chaque section, dans l'ordre du fichier :
   - en-tête ou contenu qui dépasse la fin du fichier → `Truncated` ;
   - CRC faux → `Checksum`, vérifié **avant** toute décompression ;
   - tag inconnu → section ignorée ;
   - tag connu déjà lu → `Decode` ;
   - taille décompressée annoncée supérieure à `MAX_SECTION_BYTES` (1 Gio) → `TooLarge`, avant
     toute allocation ;
   - pour `RULE` et `CEDT`, taille décompressée annoncée supérieure à `MAX_NESTED_BYTES` (1 Mio) →
     `TooLarge`, avant toute allocation : leurs lignes contiennent des `Vec` et des `String` dont le
     coût en mémoire ne se déduit pas d'un nombre de lignes, donc la taille seule le borne ;
   - échec de décompression → `Decode` ;
   - pour une table, nombre de lignes annoncé × taille d'une ligne en mémoire, cumulé sur toutes les
     tables, supérieur à 3 Gio (la cible mémoire de la SPEC pour un monde complet) → `TooLarge`,
     avant de décoder la table. Un nom vide tient en 1 octet sur disque mais en plusieurs dizaines
     en mémoire : la taille de la section ne suffit pas à borner la mémoire ;
   - échec de désérialisation → `Decode`.
5. Tag connu absent → `MissingSection`.
6. Le monde assemblé passe `World::validate()` (références hors bornes, dates de contrat, bornes des
   attributs…) → `Integrity`, puis ses index sont reconstruits.

Les octets en trop après la dernière section sont ignorés.

## Tags inconnus

Un tag inconnu est ignoré, pas refusé : une version ultérieure ou un mod peut ajouter une section
sans casser la lecture par cette version.

## Écriture

`save` passe d'abord le monde à `World::validate()`, comme le chargement : un monde que la lecture
refuserait n'est jamais écrit (`Refused`), et le fichier existant reste intact. Puis il écrit dans
`<fichier>.tmp` (même dossier), force l'écriture sur disque (`sync_all`), puis renomme ce fichier
sur la cible. Si une étape échoue, le `.tmp` est supprimé et l'ancienne sauvegarde reste intacte.

Pour un même monde, les octets écrits sont identiques d'une exécution à l'autre et d'une plateforme
à l'autre.

## À côté d'une sauvegarde

Deux fichiers TOML, écrits par `crates/ofm-play/src/places.rs`, portent des clés. Ils ne se donnent à personne ; un `.ofm`, lui, n'en
contient aucune.

- `<partie>.places`, chez l'hôte d'une partie partagée : clé et port de la partie, puis pour chaque manager son nom, sa clé, s'il a fini
  son tour (`going`) et si son adjoint dirige (`away`). Sans ce fichier, la partie s'ouvre comme une partie solo, et les autres
  reprennent leur club par leur nom avec une nouvelle invitation.
- `<nom> en ligne.lien`, chez l'invité : adresse, clé de la partie, clé de sa place. L'adresse se change à la main si celle de l'hôte change.

## Versions

Avant la première version publique, tout changement de format incrémente `FORMAT_VERSION`, sans
migration : une ancienne sauvegarde est refusée avec `UnsupportedVersion`. Les migrations arriveront
avec la première version publique.

## Historique

- **Version 25** (jalon 21) : `CompetitionKind` gagne `SecondStage`, une poule de la seconde phase d'une division, et `Competition` gagne `stadium`, le
  stade de ses matchs neutres quand ce n'est pas celui du pays. Les règles gagnent la division en deux phases et ses dates, la coupe réservée aux
  meilleurs, la fin de l'avantage du terrain au plus petit, et le pas le plus court entre deux suspensions pour cartons jaunes.
- **Version 24** (jalon 20) : les règles gagnent la coupe à deux chapeaux, l'âge des joueurs d'une équipe réserve et la plus haute division où elle
  joue, la supercoupe chez l'adversaire du champion et sa seconde date de coupe, l'ordre des manches d'un barrage, et un départage.
- **Version 23** (jalon 19) : `CompetitionKind` gagne `Playout`, le barrage de maintien. Les règles gagnent la coupe à
  tableau fixe, la coupe d'une seule division, les sortes de tours de barrage, le match d'appui dès l'égalité de points, et
  une liste de jeux de dates (`CalendarModel::lower`).
- **Version 22** (jalon 18) : `Club` gagne `region`, le groupe où il joue de préférence, et `parent`, le club dont il est l'équipe réserve. Les règles
  gagnent les groupes d'une division, l'entrée en coupe des clubs de la supercoupe, les tirages à gros contre petits, un départage et les
  championnats qui jouent pendant les pauses internationales.
- **Version 21** (jalon 17) : `Nation` gagne `stadium`, son stade national. Les règles gagnent une seconde coupe, les dates des divisions inférieures et les
  réglages de coupe qui vont avec ; les finances gagnent `league_cup`. Une sanction peut avoir été prononcée avant la partie (`Ruled`).
- **Version 20** (jalon 16) : `Nation` gagne `transfers_from`, la date avant laquelle ses clubs ne font aucun transfert.
- **Version 19** (jalon 15) : les règles du match portent ce que chaque poste demande (`positions`), et gagnent `marking`, `lapse`, `lapse_step` et `precision`.
- **Version 18** (jalon 14) : les finances gagnent `loyalty_down`.
- **Version 17** (jalon 13) : le marché gagne `spread`.
- **Version 16** (jalon 12) : section `CALL`, joueurs appelés en sélection ; équipes nationales dans `TEAM`, éditions des compétitions de
  sélections dans `SEAS`.
- **Version 15** (jalon 11) : le marché gagne `newcomers`. Un retraité sans contrat ni saison passés n'a plus ni taille, ni poids, ni pied, ni postes,
  ni réputation.
- **Version 14** (jalon 10) : les règles changent de forme. Chaque formation gagne `popularity`, l'entraîneur de l'ordinateur gagne `faith`, et
  `keepers` et `outfield` remplacent `depth` dans le marché. Le système d'un club se recalcule (graine, entraîneur, plan de l'humain) et n'est jamais écrit.
- **Version 13** (jalon 9) : `Manager` gagne `reports` (triés par joueur), `followed` et `missions` ; le staff gagne un cinquième métier, donc un contrat
  de plus par club. Les règles gagnent `scouting` et les sujets d'actualité `report` et `scout_back`. Ce qu'un club de l'ordinateur croit d'un joueur se
  recalcule et n'est jamais écrit.
- **Version 12** (jalon 8) : `Manager` gagne `kick_off`, la feuille de son match du jour dès qu'il a commencé. Les règles gagnent le sujet
  d'actualité `answered`.
- **Version 11** (jalon 7) : ajout de la section `PACK` après `DECI`. Sans contenu, elle est vide et le reste ne change pas.
  Les contenus ont leur propre format : `docs/CONTENT-FORMAT.md`.
- **Version 10** (jalon 6) : ajout de la section `DECI` après `MNGR`. `Manager` gagne `plan`, `regimes`, `focus`, `recruits`, `bids`,
  `listed`, `options` et `infirmary` ; `TeamSheet` gagne les rôles des joueurs. `RULE` porte les sujets du fil
  d'actualités (`news`) et ce qu'un humain peut négocier. Sans humain, le monde simulé ne change pas.
- **Version 9** (jalon 5) : ajout des sections `SEAT`, `EPIS`, `PROM`, `DEPA` et `MNGR` après `CHNG`. `Person` gagne `mood`
  et `trust`, `TeamSheet` gagne `spirit` et `drive`, les notes d'un joueur (`Marks`) gagnent `mood`. `RULE` porte les règles du
  vestiaire (`life`) et de la presse (`press`). Un entraîneur peut avoir une saison de joueur : il en était un.
- **Version 8** (jalon 4) : ajout de la section `CHNG` après `TALK`. `Person` gagne `skill` (staff), `load` (matchs récents, en
  centièmes) et `ailment` (dernière blessure, ligne de `match.toml` plus un) ; `Role::Staff` porte le métier ;
  `MatchSheet` gagne le risque et le point faible de chaque joueur ; `TalkEnd` gagne deux raisons. `RULE` porte les
  règles de progression (`development`) et la liste des blessures. Les lignes `PSEA` d'une saison close sont rangées.
- **Version 7** (jalon 3) : ajout des sections `CLAU`, `PAYM`, `ACCT`, `SANC` et `TALK` après `BANS`.
  `Contract` gagne `kind` (définitif ou prêt) et `fee`, `Role` gagne `Retired`, `Entry` gagne `cards` (points
  de cartons, pour le départage) et `Discipline` gagne `points`.
  `RULE` porte les règles du marché (`market`), des finances (`finance`), les fenêtres de transferts, les
  limites d'effectif et le contrôle financier. Colonnes rangées par écart ou octet par octet. Une saison
  close perd ses plans (`commercial` à `transfer_budget`) et garde des notes leur moyenne au centième.
- **Version 6** (jalon 3) : zstd remplace LZ4 ; `PERS`, `CONT`, `FIXT` et `PSEA` sont rangées par
  colonnes. Le contenu du monde ne change pas.
- **Version 5** (jalon 2) : ajout des sections `SHEE`, `PSEA` et `BANS` après `CCOE`. `Person` gagne
  `energy`, `played_on` et `fit_from`. `RULE` porte les réglages du moteur de match (`matches`), les
  formations et rôles (`tactics`), les règles d'effectif et de discipline, et `match_sheet_days` ; le
  modèle de score grossier en est retiré.
- **Version 4** (jalon 1b) : ajout des sections `QUAL`, `CEDT`, `NCOE` et `CCOE` après `OUTC`. La
  nation d'une `Competition` et d'une `Season` devient facultative : absente, la ligne est
  continentale. `Nation` gagne `strength`, `Fixture` gagne `moved_from` (première date d'un match
  déplacé), `CompetitionKind` gagne `Continental` et `ContinentalSupercup`. `RULE` porte les règles
  des coupes continentales (`continental`).
- **Version 2** (jalon 1a) : ajout des sections `RULE`, `SEAS`, `EDIT`, `ENTR`, `FIXT`, `OUTC` après
  `CONT`, et des champs `profile` et `calendar` dans `Nation`. `RULE` n'est pas une table : elle est
  bornée par sa taille décompressée (`MAX_NESTED_BYTES`, 1 Mio) ; les cinq autres suivent le même
  contrôle de budget que les autres tables. Le champ `league` de `Team` est retiré : le championnat
  d'une équipe se lit dans ses participations datées (`ENTR`). `CompetitionKind` gagne `Cup`,
  `Supercup`, `Playoff` et `Decider` après `League`.
- **Version 3** : le modèle de score (`Balance`, dans `RULE`) gagne `lead_chances_cap` après
  `chances_per_level`.
- **Version 1** (jalon 0) : les dix premières sections.

## Invariants de la version 10

Contrôlés par `World::validate()` avant la reconstruction des index (donc sans les lire) :

- une rencontre porte un score si et seulement si sa date est antérieure à `meta.today` (prochain
  jour à simuler) : `score.is_some() == (date < meta.today)` ;
- une rencontre a lieu pendant la saison de son édition, entre deux équipes inscrites à cette édition ;
- une édition relie une compétition et une saison de la même nation, ou toutes deux continentales ;
- une compétition est sans nation si et seulement si elle est continentale, et son rang existe dans
  les règles ;
- une participation a au plus une ligne `QUAL`, et seulement dans une coupe continentale ; une
  édition a au plus une ligne `CEDT`, et seulement si elle est continentale.
- une feuille porte sur un match joué ; les feuilles sont triées par date puis par rencontre, sans joueur
  en double, avec un arbitre qui en est un, une formation connue et des consignes entre −2 et 2 ;
- un joueur a au plus une ligne `PSEA` par équipe et par édition ;
- une suspension porte sur un match joué, et il lui reste au moins un match à purger ;
- une personne n'a jamais deux contrats définitifs en même temps, ni deux prêts ; un prêt tient dans
  un contrat définitif ;
- les clauses et les échéances sont triées, une échéance n'est jamais passée ;
- l'ouverture d'un compte est la trésorerie du compte précédent du même club ;
- une décision porte sur un match connu, et les décisions d'un match sont dans l'ordre où elles ont été prises.

L'agenda des échéances n'est pas sauvegardé : il se reconstruit au chargement, comme les index, à
partir des tables et de `today` : rencontres non jouées, tirages de coupe en attente, fins de
contrat à venir et fins des saisons non closes.

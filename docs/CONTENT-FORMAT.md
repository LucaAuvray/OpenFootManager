# Format d'un contenu

Un **contenu** ajoute au jeu des pays, des divisions, des clubs, des joueurs, des règles ou des écrans. Tout ce qu'il ne
dit pas, le jeu l'invente : dix lignes suffisent pour un pays jouable.

Code : `crates/ofm-content`. Version du format : **1**. Version des fonctions des greffons : **1**.
Exemple à copier : [`examples/orvanie/`](../examples/orvanie). Exemple d'import : [`examples/import/`](../examples/import).

## Faire, essayer, partager

Dans la fenêtre : « Ouvrir l'atelier » sur l'écran de départ. Tout s'y fait sans toucher aux fichiers.

À la main, un contenu est un dossier posé dans `contenus/`, à côté des parties :
`%APPDATA%\OpenFootManager\contenus` sous Windows, `~/.local/share/openfootmanager/contenus` ailleurs.
L'écran de départ montre ceux qu'il y trouve et leurs erreurs ; on coche ceux de la nouvelle partie.

En ligne de commande :

```sh
ofm contenu verifier mon-contenu                          # toutes les erreurs, avec fichier et ligne
ofm nouveau essai.ofm --taille demo --contenu mon-contenu # une partie avec ; --contenu peut se répéter
ofm contenu empaqueter mon-contenu mon-contenu.ofmpack    # un seul fichier, à donner
ofm contenu deballer mon-contenu.ofmpack un-dossier       # l'inverse
ofm greffon essai.ofm --contenu mon-contenu --ecran buteurs
```

Une partie garde ses pays, ses clubs et ses règles : elle s'ouvre même sans les contenus qui l'ont créée. Changer un contenu
ne change pas les parties commencées. Les greffons, eux, viennent toujours des contenus posés dans `contenus/`.

## Les fichiers

```
mon-contenu/
  pack.toml            obligatoire
  nations/*.toml       un pays par fichier
  clubs.csv
  players.csv
  fixtures.csv         le calendrier de la première saison
  countries.csv        les pays d'où viennent les joueurs
  rules/…              règles maison, aux mêmes chemins que dans data/
  scripts/*.rhai       greffons
```

Les noms de fichiers et de dossiers n'ont que des lettres sans accent, des chiffres, `-` et `_`. Les textes sont en UTF-8. Un
fichier `.toml`, `.csv` ou `.rhai` inconnu est une erreur ; les autres (une image, un `LISEZMOI.md`) sont ignorés.
256 Mio au plus en tout.

Un nom (club, joueur, division…) a 60 lettres au plus, sur une ligne.

### `pack.toml`

| Clé | Contenu |
|---|---|
| `format` | `1`. Un contenu d'un autre format est refusé, avec le format attendu |
| `id` | le sien parmi tous les contenus : minuscules sans accent, chiffres, tirets, 40 au plus. À ne plus changer ensuite |
| `name`, `version` | affichés à l'écran de départ |
| `authors`, `description`, `license` | facultatifs |
| `api` | `1`, obligatoire s'il y a des greffons |

### `nations/*.toml`

```toml
code = "ORV"                      # trois lettres majuscules, les siennes
name = "Orvanie"
profile = "compact"               # une règle de data/nations/ ou de rules/nations/
calendar = "autumn-spring-break"  # un calendrier de data/calendars/ ou de rules/calendars/
strength = 6                      # facultatif : 1 pour le pays le plus fort du monde
cup = "Coupe des Phares"          # facultatif
supercup = "Trophée de l'Estuaire"
stadium = { name = "Stade du Phare", city = "Port-Orvan", capacity = 21000 }  # facultatif : le stade national
supercup_stadium = { name = "Stade du Cap", city = "Cap-Gris", capacity = 20000 }  # facultatif : celui de la supercoupe
performance_place = true          # facultatif : une des meilleures saisons continentales l'an passé, donc une place de plus
first_names = ["Aldo", "Corin"]   # facultatifs : les noms des habitants
last_names = ["Kelm", "Orsk"]
transfers_from = "2027-01-01"     # facultatif : ses effectifs sont déjà ceux de ce jour

[[divisions]]                     # de 1 à 20, la plus haute d'abord
name = "Ligue des Îles"
clubs = 12                        # de 2 à 100
```

- Les pays des contenus prennent les premières places du monde ; le jeu invente les autres jusqu'à la taille choisie. Avec
  « Petit », le monde n'a que les pays des contenus.
- À partir de huit pays dans le monde, chacun a une sélection et joue les compétitions de `data/international/`.
- Avec `transfers_from`, ses clubs n'achètent, ne vendent ni ne prêtent personne avant cette date : sans quoi des effectifs relevés
  après un mercato d'été le vivraient deux fois. Un club qui ne peut plus remplir une feuille de match prend quand même un joueur libre.
- `league_cup = "Coupe des Ligues"` nomme sa seconde coupe. Il faut un profil qui en a une, à écrire soi-même (« Deux groupes de divisions, deux
  coupes », plus bas) : sinon, la clé est refusée.
- Le stade national accueille les finales et la sélection, et n'est celui d'aucun club. Sa ville peut être celle d'un club. `supercup_stadium`
  et `league_cup_stadium`, écrits comme lui, prennent sa place pour la supercoupe et pour les matchs neutres de la seconde coupe.
- Une division à groupes (`groups` du profil) se donne en une fois, tous groupes réunis : `clubs = 40` pour deux groupes de vingt, qui
  s'appelleront « …, groupe 1 » et « …, groupe 2 ».
- Le profil dit les règles : tours de championnat, départages, coupe, montées, barrages. Une division trop petite pour
  ses barrages, ou un calendrier trop court pour ses matchs, est refusé avant de créer la partie, avec la raison.

### `clubs.csv`

| Colonne | Contenu |
|---|---|
| `nation`, `division`, `name` | **obligatoires** : code du pays, rang de la division (1 pour la plus haute), nom |
| `city`, `population` | ville, et ses habitants (100 à 50 000 000). Deux clubs d'une même ville la partagent |
| `stadium`, `capacity` | stade, et ses places (100 à 250 000) |
| `reputation` | 1 à 10 000 |
| `color1`, `color2` | comme `#1a2b3c` |
| `coach_first`, `coach_last`, `coach_birth`, `coach_nationality` | son entraîneur : le nom suffit |
| `last_season` | sa place dans la première division la saison passée, même s'il est descendu depuis : elle ouvre les coupes continentales |
| `last_cup` | `1` s'il a gagné la dernière coupe du pays, `2` s'il a perdu la finale |
| `last_league_cup` | la même chose pour la seconde coupe |
| `last_continental` | la coupe continentale gagnée la saison passée : `1` pour la première, `2`, `3`. Un seul club par coupe, tous pays confondus |
| `points_deducted` | points retirés en championnat la première saison, de 1 à 99 |
| `group` | le groupe où il joue, ou jouerait s'il descendait, quand une division du pays en a plusieurs : `1` pour le premier |
| `reserve_of` | le club dont il est l'équipe réserve, du même pays et d'une division plus haute, ou de la dernière comme lui |
| `cup_rank` | son numéro dans la coupe du pays la première saison, quand son tableau est connu d'avance (`[cup.bracket]` du profil) ou qu'elle a deux chapeaux (`pots`) : `1` pour le premier. Avec un tableau, un numéro donné à un club de la division juste en dessous l'y invite. Quand la seconde coupe est réservée aux meilleurs (`best`), c'est son numéro dans celle-là |

Une division peut avoir moins de clubs donnés que de places : le jeu invente les autres.

### `players.csv`

| Colonne | Contenu |
|---|---|
| `nation`, `club` | **obligatoires** : code du pays du club, et nom du club tel que dans `clubs.csv` |
| `last_name`, `first_name` | nom, **obligatoire**, et prénom : un joueur connu sous un seul nom n'en a pas |
| `birth` | **obligatoire**, `AAAA-MM-JJ`. Il a de 15 à 45 ans au début de la partie, le 1er juillet 2026 |
| `position` | **obligatoire** : `goalkeeper`, `centre_back`, `full_back`, `defensive_mid`, `central_mid`, `wide_mid`, `attacking_mid`, `winger`, `striker` |
| `also` | autres postes et leur maîtrise sur 20 : `winger:15 striker:12` |
| `team` | `senior` (par défaut) ou `under19` |
| `nationality` | code d'un pays ; par défaut celui de son club. Un code sans pays dans le monde est accepté, sauf s'il y a un `countries.csv` : il doit alors y être |
| `level` | son niveau, de 1 à 20, avec une décimale au plus : `15.4` |
| `potential` | de 1 à 20 |
| `contract` | l'année où finit son contrat, avec une saison ; tirée au sort sans elle |
| `foot` | `right`, `left` ou `both` |
| `height`, `weight` | en cm (140 à 220) et en kg (40 à 130) |
| un attribut | de 1 à 20 |

Les attributs : `first_touch`, `passing`, `shooting`, `dribbling`, `heading`, `tackling`, `marking`, `set_pieces`, `aggression`,
`anticipation`, `composure`, `concentration`, `creativity`, `decisions`, `determination`, `leadership`, `positioning`, `teamwork`,
`acceleration`, `pace`, `stamina`, `strength`, `jumping`, `agility`, `balance`, `shot_stopping`, `handling`, `high_balls`, `sweeping`.

`level` règle les attributs qui comptent à son poste et que vous n'avez pas donnés ; un attribut donné n'est jamais changé. Le niveau
est la moyenne des attributs, pesés par ce que demande le poste (`[positions.needs]` de `match.toml`) : ce que vous ne donnez pas est inventé
pour ce poste, la taille aussi. Le jeu complète l'effectif avec des joueurs inventés aux postes qui manquent, et invente contrats et salaires d'après le budget du club.

À partir de **18 joueurs `senior`** donnés, l'effectif d'un club est complet : personne n'y est inventé, sauf un gardien s'il n'en a pas deux.

### `fixtures.csv`

Les matchs de championnat de la **première** saison d'une division, tous. Le jeu planifie lui-même les saisons suivantes et les coupes.

| Colonne | Contenu |
|---|---|
| `nation`, `division` | code du pays, rang de la division |
| `round` | la journée, à partir de 1 |
| `date` | `AAAA-MM-JJ`, entre le début de la saison et la fin du championnat que dit son calendrier |
| `home`, `away` | les deux clubs, tels que dans `clubs.csv` |

Tous les clubs de la division sont donnés, chaque affiche y est une fois (selon le nombre de tours du profil), et un club a trois jours au
moins entre deux matchs. La date donnée fait foi, même un jour que le calendrier du pays laisserait libre ; pendant la partie, un match
trop près d'un match de coupe se déplace comme les autres. Dans une division à groupes, tous ses clubs disent leur `group`, et le fichier
porte les matchs de tous les groupes. Dans une division en deux phases, il porte ceux de la première, qui finissent le jour `first_end`.

### `countries.csv`

Les pays du monde qui n'ont pas de fichier dans `nations/`, pour que chacun ait sa vraie nationalité.

| Colonne | Contenu |
|---|---|
| `code`, `name` | **obligatoires** : trois lettres majuscules, et le nom |
| `strength` | facultatif : 1 pour le pays le plus fort du monde. Les rangs vont de 1 au nombre de pays qui jouent : seul dans un petit monde, un pays a le rang 1, et l'argent d'un très grand championnat |
| `profile`, `calendar` | facultatifs : ses règles et son calendrier, parmi ceux de `data/nations/` et de `data/calendars/` ; tirés au sort sans eux |

Les pays inventés prennent ces noms, le plus fort d'abord. Ceux qui restent n'ont ni championnat ni sélection : ce sont les pays de leurs
joueurs, rien de plus.

### Les CSV et les tableurs

La première ligne porte les noms des colonnes, dans l'ordre qu'on veut ; une colonne facultative peut manquer, une case vide veut
dire « à inventer ». Le séparateur (`,`, `;` ou tabulation) se reconnaît à la première ligne. La virgule décimale est acceptée.
Depuis un tableur, enregistrer en « CSV UTF-8 », et mettre la colonne des dates au format `AAAA-MM-JJ`.

### `rules/`

Un fichier de `rules/` se pose sur celui de `data/` qui a le même chemin, **clé par clé** : n'écrivez que ce que vous changez.
Les tables se fondent, tout le reste (nombre, texte, liste) est remplacé. Un nom nouveau dans `nations/`, `calendars/` ou
`continental/` ajoute un profil, un calendrier ou une coupe, qu'un pays de contenu demande par son `name` ; les pays inventés
gardent ceux du jeu. Un nom nouveau dans `international/` ajoute une compétition entre sélections, avec son propre `order`.

```toml
# rules/defaults.toml : cinq changements deviennent sept, le reste ne bouge pas
squad = { substitutions = 7 }
```

Les clés sont décrites dans les fichiers de [`data/`](../data). Une formation sans `popularity` peut être choisie par un humain,
mais aucun entraîneur de l'ordinateur n'en fait la sienne. Les règles fondues passent les mêmes contrôles que celles du jeu.

### Deux groupes de divisions, deux coupes

Ces clés ne servent à aucun pays inventé : elles sont décrites ici. Un exemple complet, que les tests jouent sur trois saisons :
[`crates/ofm-sim/tests/two-speeds/`](../crates/ofm-sim/tests/two-speeds).

Dans un **calendrier** (`rules/calendars/`) :

| Clé | Contenu |
|---|---|
| `league_cup_dates` | les dates de la seconde coupe : le tour préliminaire d'abord, puis une par tour, deux pour des demi-finales en deux manches |
| `[[lower]]` | les dates des divisions à partir de `from` (`2` pour la deuxième), jusqu'au `[[lower]]` suivant : `league_start`, `league_end`, `decider_date`, `playoff_dates`, et facultatifs `playout_dates`, `weekend`, `midweek` et `during_internationals`. Leurs journées de semaine se jouent aussi les semaines continentales |
| `playout_dates` | les dates d'un barrage de maintien (plus bas), une par manche ; au premier niveau du fichier pour la première division |
| `during_internationals` | `true` : le championnat joue aussi pendant les pauses internationales, sans les joueurs appelés. Dans `[[lower]]`, pour ces divisions seulement |

Un tour d'une des deux coupes peut tomber dans une semaine continentale : les matchs d'un club engagé en Europe se déplacent alors.

Dans un **profil de nation** (`rules/nations/`), pour `cup` comme pour `league_cup` :

| Clé | Contenu |
|---|---|
| `divisions` | combien de divisions y jouent ; toutes sans elle |
| `entry_rounds` | le tour d'entrée de chaque division, la plus haute d'abord |
| `full = { round, clubs }` | la coupe est pleine à ce tour : avant, des clubs exemptés ou un tour préliminaire font le compte. `clubs` est une puissance de deux |
| `continental_round` | le tour d'entrée des clubs engagés en coupe continentale ; dans la seconde coupe, ils ne s'y rencontrent pas. Pas avec `supercup_round` |
| `neutral_semi_finals`, `two_legged_semi_finals` | `true` : demi-finales au stade national, ou en deux manches |
| `continental_place` | `true` (seconde coupe) : son vainqueur a la dernière place continentale du pays |
| `tie`, `late_tie` | ce qui départage : `extra_time_then_penalties` ou `penalties` ; `late_tie` vaut pour les demi-finales et la finale |
| `supercup_round` | le tour d'entrée des clubs de la supercoupe de la saison |
| `seeded_until` | jusqu'à ce tour compris, les plus gros clubs tirent les plus petits : ceux de la supercoupe d'abord, puis par division |

### Divisions à groupes, équipes réserves

Un exemple complet, que les tests jouent sur huit saisons : [`crates/ofm-sim/tests/grouped/`](../crates/ofm-sim/tests/grouped).

- `groups = [1, 1, 2]`, dans le profil : combien de groupes a chaque division, un seul au-delà de la liste. Chacun est un championnat, tous de la
  même taille. À chaque saison, un club va dans le groupe de sa colonne `group` ; quand il est plein, dans un autre.
- Dans `[[boundaries]]`, `down`, `up` et les places (`seats`) du barrage se comptent **par groupe**. Le barrage a autant de vainqueurs que ses tours en
  laissent, et il doit y avoir autant de descentes que de montées, sinon la règle est refusée. Un tour sans nouvelle place (`seats = []`) garde son
  tableau : le vainqueur d'un match rencontre celui du match opposé.
- `tie = "extra_time_then_better_ranked"`, pour un tour de barrage : prolongation, puis le mieux classé passe, sans tirs au but.
- Une **équipe réserve** (colonne `reserve_of`) est un club, avec son effectif, son budget et son entraîneur. Elle ne joue aucune coupe et n'est
  jamais dans la division de son club, sauf la dernière : si elle gagne sa montée, la place va au suivant ; si son club descend jusqu'à elle, elle
  descend à la place d'un autre. Un pays qui en a dit à quel tour sa coupe est pleine (`cup.full`), et n'a pas de seconde
  coupe, sauf réservée à une division (`division`) ou aux meilleurs (`best`).

### Matchs d'appui, barrages de maintien, coupe à tableau

Un exemple complet, que les tests jouent sur dix saisons : [`crates/ofm-sim/tests/four-doors/`](../crates/ofm-sim/tests/four-doors).

- `level_on_points = { title = 1, relegation = 2 }`, dans le profil : en première division, deux clubs à égalité de points pour le titre, ou pour la
  dernière place du maintien, rejouent avant tout autre critère, sur une manche (terrain du mieux classé) ou deux (retour chez lui). À plus de
  deux, les critères du championnat choisissent les deux qui rejouent ; un club encore engagé ailleurs ne rejoue pas.
- `playoff_settled_by = 15`, dans `[[boundaries]]` : à cet écart de points entre les deux premiers du barrage de montée, il n'a pas lieu et le premier monte.
- `playout` : un barrage de maintien entre clubs de la division du haut, en plus de `playoff`. `{ side = "upper", rank = -4 }` est la première place
  au-dessus de trois relégués directs. `playout_settled_by` : à cet écart, il n'a pas lieu et le dernier descend.
- `pairing`, pour un tour de barrage : `ranked` (sans elle : le mieux classé contre le moins bien), `bracket` (la même chose, et le vainqueur prend la place
  du mieux classé des deux), `groups` (chaque groupe de son côté), `seeded` (ceux qui entrent à ce tour, puis les mieux classés, sont têtes de série)
  ou `open` (tirage libre).
- `tie = "better_ranked"` ou `"better_ranked_unless_level"` : à égalité, le mieux classé passe ; avec le second, des tirs au but après prolongation
  quand les deux clubs ont fini à égalité de points.
- `league_cup_seat = 15`, pour un tour : une place de plus pour le vainqueur de la seconde coupe, s'il a fini entre les places déjà données aux tours
  suivants et la quinzième ; sinon pour l'autre finaliste, sinon pour le suivant du groupe du vainqueur.
- `[cup.bracket]` : une coupe dont le tableau est connu avant la saison. `entrants = [8, 28, 0, 8]` dit combien de clubs entrent à chaque tour, les
  derniers numéros d'abord ; `order`, les numéros de haut en bas du tableau. `divisions` dit quelles divisions y jouent en entier ; les places qui
  restent vont à la division d'en dessous : le vainqueur de sa coupe, puis les mieux classés. Les numéros suivent la saison passée, le tenant
  d'abord, et le mieux classé reçoit.
- `division = 3`, dans `[league_cup]` : une coupe réservée à cette division, équipes réserves comprises. `regional_until = 3` : jusqu'à ce tour
  compris, les clubs d'un même groupe se rencontrent. `two_legged_final` : finale en deux manches, sans stade neutre.
- `supercup = { …, cup_finalist = true }` : si un club a gagné le championnat et la coupe, son adversaire est l'autre finaliste.
- Deux clubs qui ont le même stade (même nom, même ville) ne reçoivent jamais à la même journée dans les calendriers que fait le jeu.

### Coupe à deux chapeaux, réserves de jeunes

Un exemple complet, que les tests jouent sur dix saisons : [`crates/ofm-sim/tests/two-pots/`](../crates/ofm-sim/tests/two-pots).

- `pots = { best = 32, divisions = 2 }`, dans `[cup]` : au premier tour, les 32 premiers numéros contre les autres, qui reçoivent ; au deuxième, les
  clubs des deux premières divisions contre ceux d'en dessous ; puis tirage libre. Un club d'en dessous reçoit toujours. Les numéros suivent la
  saison passée, division puis rang ; la première saison les prend dans `cup_rank`. Ne se combine ni avec `bracket` ni avec `seeded_until`.
- `reserves_from = 3`, dans le profil : aucune équipe réserve au-dessus de cette division, où que joue son club.
- `registration = { …, reserves = { free_age = 22, over = 3 } }` : une équipe réserve a trois joueurs de plus de 22 ans au premier jour de la saison, pas
  plus. `registration` s'écrit en entier.
- `supercup = { …, at_challenger = true }` : elle se joue chez l'adversaire du champion. Dans le calendrier, `supercup.late_cup` est la date où ses deux
  clubs jouent leur tour de coupe, quand elle tombe le même week-end.
- `better_ranked_opens = true`, pour un tour de barrage en deux manches : le mieux classé reçoit à l'aller.
- `head_to_head_away_goals`, dans `tie_breakers` : les buts marqués à l'extérieur dans les confrontations directes.

### Division en deux phases, coupe réservée aux meilleurs

Un exemple complet, que les tests jouent sur huit saisons : [`crates/ofm-sim/tests/two-stages/`](../crates/ofm-sim/tests/two-stages).

- `[second_stage]`, dans le profil : la dernière division du pays joue d'abord ses groupes, puis des poules. `division = 3` dit laquelle ;
  `pools = [{ name = "montée", seats = [[1, 1], [2, 1], …] }, …]` donne à chaque poule ses places, `[groupe, rang]`, chacune une fois et une
  seule. Les montées et le barrage se lisent dans la **première poule**, et `down` et `up` y comptent une seule fois. Une poule s'appelle « nom de la
  division, nom de la poule ».
- `points = [0, 0, 9, 8, …]`, dans `[second_stage]` : les points de départ, dans l'ordre de la division après la première phase (rang dans le
  groupe, puis points, différence de buts et buts marqués). Ce qui manque au bout de la liste vaut zéro.
- `stages = { first_end, second_start }`, dans le `[[lower]]` de cette division : le dernier jour des groupes et le premier des poules, avec le
  repos minimum entre les deux. `league_start` et `league_end` restent le début et la fin de l'ensemble.
- `best = [6, 2]`, dans `[league_cup]` : elle est réservée aux six premiers clubs de la première division de la saison passée et aux deux premiers de la
  deuxième, sans équipe réserve. Elle demande un `bracket`, dont les numéros suivent cet ordre, et `entry_rounds = []`. Ses tours peuvent se suivre
  de près : un tour de tableau commence dès que le précédent est joué et que le repos minimum est passé.
- `lower_tier_home_until = 1`, avec `lower_tier_home` : le club de la plus basse division reçoit jusqu'à ce tour compris, puis le tirage décide.
- `discipline = { first = 5, step = 4, shortest_step = 2, … }` : un match au 5e carton jaune, puis quatre, trois et deux cartons plus tard, et tous les
  deux ensuite.

## Plusieurs contenus

Ils s'ajoutent. Le même pays (code ou nom) deux fois est une erreur, comme un club deux fois dans un pays. Un contenu peut
ajouter des clubs ou des joueurs au pays d'un autre, s'ils sont choisis ensemble. Deux règles sur la même clé : la dernière
l'emporte, dans l'ordre des `--contenu` ; dans la fenêtre, l'ordre est celui de la liste. Un pays de `countries.csv` peut être dans
plusieurs contenus, sous le même code et le même nom.

## Greffons

Un greffon est un script [Rhai](https://rhai.rs/book/) dans `scripts/`. Il montre des écrans et commente les actualités. Il lit ce
que les écrans du jeu montrent déjà, et **ne change jamais rien** : la partie ne dépend que de sa graine, de ses règles et de vos
décisions. Pour changer le jeu, il y a les règles.

```rust
fn screens() {                       // les entrées du menu
    [#{ id: "cadors", title: "Les gros stades" }]
}

fn screen(id, arg) {                 // une liste de blocs ; arg est ce qu'un lien a donné, "" depuis le menu
    let all = clubs().map(|c| club(c.id));
    all.sort(|a, b| b.capacity - a.capacity);
    let rows = [];
    for c in all {
        if rows.len() == 10 { break; }
        rows.push([#{ text: c.name, club: c.id }, c.city, c.capacity]);
    }
    [
        #{ heading: "Les plus grands" },
        #{ table: #{ columns: ["Club", "Ville", #{ title: "Places", number: true }], rows: rows } },
    ]
}

fn on_event(event) {                 // facultative : appelée pour chaque actualité du club
    if event.kind == "trophy" {
        #{ text: "La ville ne dort pas.", tone: "good", stop: true }
    }
}
```

### Fonctions

Un identifiant (`id`, `club`, `player`…) est un nombre ; ce qui manque vaut `()`. Les dates sont des textes `AAAA-MM-JJ`.

| Fonction | Rend |
|---|---|
| `today()` | la date du monde |
| `my_club()` | le club dirigé, ou `()` |
| `nations()` | `id`, `name`, `code`, `strength` |
| `clubs()`, `clubs(pays)` | `id`, `name` |
| `club(id)` | `id`, `name`, `city`, `nation`, `nation_id`, `stadium`, `capacity`, `reputation`, `coach`, `competition` (son championnat), `division` (1 pour la plus haute) |
| `squad(club)`, `squad(club, "under19")` | les joueurs de l'équipe, comme `player` |
| `player(id)` | voir plus bas |
| `attribute(joueur, "passing")` | 1 à 20 ; pour un joueur d'un autre club, le milieu de la fourchette que ses recruteurs en donnent |
| `competitions()`, `competition(id)` | `id`, `name`, `kind` (`league`, `cup`, `supercup`, `playoff`, `playout`, `decider`, `second_stage`, `continental`, `continental_supercup`, `international`, `friendly`), `tier`, `nation`, `nation_id` ; seulement celles de la saison en cours pour la première |
| `table(compétition)` | le classement : `rank`, `club`, `name`, `played`, `won`, `drawn`, `lost`, `goals_for`, `goals_against`, `points` ; vide pour une coupe et entre sélections |
| `stats(compétition)` | un joueur par ligne : `player`, `name`, `club` (`()` pour une sélection), `club_name` (le nom de l'équipe), et ses chiffres |
| `matches(compétition)`, `fixtures(club)` | `id`, `date`, `competition`, `competition_name`, `round`, `home`, `away`, `home_name`, `away_name`, `played`, `home_goals`, `away_goals`, `home_penalties`, `away_penalties` ; `home` et `away` valent `()` pour une sélection |
| `news()` | les actualités du club dirigé, comme `on_event` les reçoit |
| `money(euros)` | « 1,2 M » |
| `decimal(1234, 2)` | « 12,34 » : il n'y a pas de nombres à virgule |
| `date_text(date)`, `days_between(date, date)` | la date écrite comme dans le jeu ; un nombre de jours |

`player(id)` : `id`, `name`, `birth`, `age`, `nation`, `nation_id`, `position`, `position_text`, `level` et `potential` (en dixièmes : 154 pour
15,4), `known` (de 0 à 100 : ce que le club en sait), `value`, `height`, `weight`, `club`, `club_name`, `on_loan_at`, `wage` (par semaine),
`contract_end`, `absence` (texte, vide s'il est là), `caps` et `caps_goals` (matchs et buts en sélection), et ses chiffres de la saison en club. Un greffon n'en sait pas plus que le manager : `level`,
`potential`, `value` et `wage` d'un joueur d'un autre club sont ceux que ses recruteurs **estiment**, et le potentiel n'est jamais que l'avis du staff.

Les chiffres : `matches`, `starts`, `minutes`, `goals`, `assists`, `yellows`, `reds`, `rating` (note moyenne en centièmes, `()` sans match).

`on_event(event)` reçoit `date`, `kind`, `text`, `club`, `other` (l'autre club), `player`, `competition`, `game`, `number`. `kind` est l'un de :
`big_win`, `win`, `draw`, `defeat`, `heavy_defeat`, `round`, `trophy`, `promoted`, `relegated`, `signing`, `sale`, `transfer`, `offer`, `answered`, `injury`,
`suspension`, `unhappy`, `promise_kept`, `promise_broken`, `youth`, `expiry`, `press`, `ultimatum`, `sanction`, `coach_out`, `coach_in`, `report`, `scout_back`,
`called_up`, `nation_trophy`.
Il rend rien, un texte, ou `#{ text, tone, stop, … }` avec un lien ; `stop: true` arrête les jours comme une grande nouvelle.
Rien n'est gardé d'un appel à l'autre.

### Blocs

Chaque bloc a une seule clé.

| Bloc | Contenu |
|---|---|
| `heading` | un titre |
| `lines` | une liste de cases, une par ligne |
| `table` | `columns` : des titres, ou `#{ title, number, hint }` ; `rows` : des listes de cases ; `marked` : numéros des lignes à surligner, à partir de 0 |
| `bars` | `#{ label, value, max, text, tone, hint }` |
| `columns` | jusqu'à quatre listes de blocs, côte à côte |

Une **case** est un texte, un nombre, ou `#{ text, key, tone, hint }` avec au plus un lien : `player`, `club`, `game`, `competition` (un
identifiant), ou `screen` (un écran du même contenu, avec `arg`). `key` est le nombre qui sert à trier la colonne. `tone` est l'un de
`plain`, `good`, `fair`, `bad`, `muted`, `accent`.

### Limites

Un script n'a ni fichier, ni réseau, ni hasard, ni `eval`. Un écran a droit à 2 millions d'opérations, un commentaire à 20 000, et
jamais plus d'une seconde ; 500 000 valeurs lues ; 100 blocs de 2 000 lignes. Un script fait 256 Kio au plus.
Un script fautif montre son erreur (fichier et ligne) à la place de son écran et le jeu continue. Un commentaire fautif est
signalé une fois dans le fil, puis le script n'est plus appelé jusqu'à la prochaine ouverture de la partie.

## Importer une base

```sh
ofm contenu importer adaptateur.toml --source <dossier de la base> --vers mon-contenu
```

Un **adaptateur** est un TOML qui dit d'où vient chaque colonne. Il lit des fichiers CSV et écrit un contenu ordinaire, à relire et à
corriger. Les lignes qui ne passent pas sont écartées et affichées, avec leur place dans la base d'origine. Avant de partager une base
importée, assurez-vous d'en avoir le droit.

| Table | Contenu |
|---|---|
| `format` | `1` |
| `[pack]` | `id`, `name`, `version`, et ce qu'on veut de `authors`, `description`, `license` |
| `[[nations]]` | les pays, comme dans `nations/*.toml` |
| `[clubs]`, `[players]` | `file` ; facultatifs : `separator`, `encoding` (`utf8` ou `latin1`), `only = { column, values }` pour ne prendre que certaines lignes |
| `[clubs.columns]`, `[players.columns]` | pour chaque colonne du contenu, une source |

Une source est une constante, `{ value = "TAV" }`, ou une colonne, `{ column = "ville" }`, suivie de ce qu'on en fait, dans cet ordre :

| Clé | Effet |
|---|---|
| `lookup = { file, column, give }` | cherche la valeur dans la colonne `column` d'un autre fichier et prend `give` sur la même ligne |
| `part = "first"` ou `"rest"` | le premier mot, ou tout ce qui le suit |
| `values = { "G" = "goalkeeper" }` | table de correspondance ; `other` pour tout le reste, sinon la ligne est écartée |
| `date = "DD/MM/YYYY"` | une date écrite autrement |
| `from = [0, 100]`, `to = [1, 20]` | change d'échelle, sans sortir des bornes |

## Relever une saison réelle

```sh
ofm contenu relever sources/releve.toml --vers mon-contenu [--donnees data]
```

L'outil fait les joueurs et les matchs d'un contenu à partir de sources libres : un wiki (MediaWiki) en anglais, le même en français ou en espagnol, et des
calendriers au format openfootball. Il n'écrit que `players.csv` et `fixtures.csv` : clubs, nations et règles restent faits à la main, et
`clubs.csv` doit porter les mêmes noms de clubs que le relevé. Le jeu ne livre ni relevé ni donnée réelle : à chacun de vérifier la licence de
ses sources et de les citer dans son contenu.

| Clé de `releve.toml` | Sens |
|---|---|
| `wiki`, `french_wiki` | adresses `https://…/w/api.php`. Le second, facultatif, donne les dates de naissance qui manquent, la fin des contrats et le pied fort |
| `spanish_wiki` | la même chose en espagnol, facultative : naissances et fins de contrat des effectifs, à la place du français pour les clubs qui y ont le leur |
| `german_wiki` | la même chose en allemand, avant les deux autres ; et la fiche des joueurs qui n'ont pas de page en anglais : naissance, taille, postes, clubs et matchs |
| `season`, `start`, `end`, `today` | première année de la saison, premier et dernier jours, jour où les pages sont lues |
| `national_teams` | codes des sélections, la plus forte d'abord |
| `codes` | `{ DRC = "COD" }` : un code écrit autrement dans les pages |
| `homes` | championnat d'un club dont la page n'en nomme pas, par le titre de cette page |
| `results` | pages de saison `{ page, league, season }` dont la grille des scores dit la force de chaque club |
| `leagues` | `{ names, level, matches }` : titres de ses pages, niveau du meilleur onze moyen en dixièmes, matchs d'une saison |
| `[[divisions]]` | `nation`, `division`, `league`, `fixtures` (adresse du calendrier, ou nom d'un fichier voisin du relevé ; facultative) et `clubs = [{ name, page, calls, french_squad }]` : nom dans `clubs.csv`, titre de sa page, ses noms dans le calendrier, page de son effectif en français quand elle est à part |
| `[[corrections]]` | `player` (titre de sa page, ou son nom) et `why`, `club` si un homonyme joue ailleurs (le nom du club, comme dans `clubs.csv`), puis ce qu'on corrige : `leave_out`, `first_name`, `last_name`, `birth`, `nationality`, `position`, `foot`, `level` (en dixièmes), `potential` |

Les pages lues restent dans le dossier `cache` voisin du relevé : relancer l'outil ne redemande rien. Supprimer ce dossier pour relire les sources.

**Un joueur, un club.** Celui que sa page de club dit prêté ailleurs n'y est pas. Celui que deux effectifs citent va au club qui l'a reçu en
prêt, sinon à celui que nomme sa fiche, sinon au premier du relevé ; l'outil le signale. Il ne compare pas deux relevés entre eux : une
correction `leave_out` retire le joueur de l'un des deux.

**D'où viennent les postes.** La fiche d'un joueur, sinon le texte de sa page, sinon sa page en français. Quand aucune ne dit mieux que
« défenseur », la défense d'un effectif se partage entre les côtés et le centre, les plus petits sur les côtés : une estimation, que
`position` corrige joueur par joueur.

**D'où viennent les qualités.** Aucune source libre ne note les joueurs : l'outil estime le niveau à partir de faits, avec les valeurs de
`crates/ofm-gather/src/estimate.toml`. La grille des scores donne la force de chaque club ; chaque saison d'un joueur dit à quel niveau et à
quelle fréquence il a joué ; ses sélections, son âge et ses buts complètent. Les niveaux d'un effectif sont ensuite calés pour que son meilleur
onze ait la force du club. La taille déplace la tête et la détente, les buts le tir, le brassard le leadership ; le jeu tire les autres
qualités autour du niveau et du poste.

## Le fichier `.ofmpack`

Entiers en little-endian.

| Position | Taille | Contenu |
|---|---|---|
| 0 | 8 | `OFMPACK\0` |
| 8 | 4 | version du conteneur : 1 |
| 12 | 4 | CRC-32 (IEEE) de tout ce qui suit |
| 16 | 4 | taille décompressée, 256 Mio au plus |
| 20 | … | une trame zstd : pour chaque fichier, dans l'ordre des chemins, longueur et chemin, longueur et texte |

Les mêmes textes donnent les mêmes octets. Un fichier abîmé, tronqué, d'une autre version ou dont un chemin sort du contenu est refusé
avant d'écrire quoi que ce soit.

## Versions

Tout ajout qui ne casse pas un contenu existant garde le même numéro. Une clé, une colonne ou une fonction retirée ou changée fait
monter `format` ou `api` : le jeu refuse alors le contenu en disant quelle version il lit, sans rien deviner.

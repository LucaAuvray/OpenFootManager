# Jalon 17 : un deuxième championnat réel

Date : 2027-01-01. Demandé par l'utilisateur : simuler une saison réelle avec les vraies équipes et les vrais joueurs. Accord donné pour un deuxième
pays, cinq divisions et 116 clubs, dans un contenu séparé, hors du dépôt, qui s'ajoute au premier. Règle de conduite inchangée : reproduire le football réel,
décider soi-même, dire ce qui a été décidé.

## 1. Ce qui manque au moteur

Le jalon 16 sait dire comment une saison commence. Ce deuxième pays a une organisation que les règles ne savent pas décrire :

| Dans la réalité | Aujourd'hui dans le jeu |
|---|---|
| les divisions inférieures, à 24 clubs et 46 journées, finissent un mois avant l'élite | une seule période pour toutes les divisions |
| elles jouent en semaine même les semaines de coupe d'Europe | ces semaines sont fermées à tout le pays |
| leurs barrages se jouent pendant que l'élite finit | les barrages attendent la fin de tous les championnats |
| une **seconde coupe**, réservée aux quatre premières divisions | une seule coupe nationale |
| les clubs engagés en Europe y entrent un tour plus tard, et un tour préliminaire ou des exemptions font le compte | l'entrée ne dépend que de la division ; un seul exempté, quand le nombre est impair |
| ses demi-finales sont aller-retour, son vainqueur a une place européenne | un match par tour ; la place va au championnat |
| la coupe nationale est pleine (64 clubs) au troisième tour, ses demi-finales sont sur terrain neutre | les clubs amateurs manquent, il reste 62 clubs, donc des exemptés à tous les tours suivants |
| un stade national, qui n'est celui d'aucun club | la finale se joue dans le plus grand stade de club |
| les tenants des titres européens sont connus | ils sont tirés au sort |

## 2. Choix

Tout est facultatif : sans ces clés, le monde d'une graine reste identique au bit près. Rien ne nomme un pays.

### Calendrier : `lower`

Un calendrier peut porter une section `lower = { from = 2, league_start, league_end, weekend, midweek, decider_date, playoff_dates }`. À partir de la division `from`, ces
dates remplacent celles du calendrier. Ces divisions ne tiennent pas compte des semaines continentales : leurs journées de semaine s'y jouent ; la règle
de repos, qui existe déjà, déplace le match d'un club engagé en Europe. Un barrage s'ouvre quand les championnats qui partagent ses dates sont clos.
Un barrage entre les deux groupes, avec un siège de la division du dessus, est refusé : ses dates n'auraient pas de sens.

Écarté : des dates par division, une section chacune. Aucun des grands pays n'en demande plus de deux groupes.

### Coupes : mêmes règles pour les deux

`CupRules` décrit toutes les coupes d'un pays. Le profil a `cup`, comme avant, et `league_cup`, facultative. Nouvelles clés, utiles aux deux :

- `divisions` : combien de divisions y prennent part (toutes par défaut) ;
- `full = { round = 3, clubs = 64 }` : la coupe est pleine à ce tour. Les tours d'avant laissent juste le bon nombre de clubs : s'il en manque, des exemptés ;
  s'il y en a trop, un tour préliminaire ;
- `continental_round` : tour d'entrée des clubs engagés en coupe d'Europe. À ce tour ils ne se rencontrent pas entre eux ;
- `neutral_semi_finals` : les demi-finales aussi se jouent au stade national ;
- `two_legged_semi_finals` : elles ont deux manches ;
- `late_tie` : ce qui départage les demi-finales et la finale, quand ce n'est pas la règle des autres tours ;
- `continental_place` : son vainqueur a la dernière place européenne du pays, rendue au championnat s'il est déjà qualifié.

Une coupe sait donc calculer ses exemptés. En coupe nationale, le tirage les désigne. En coupe de la ligue, les engagés changent chaque année avec les
résultats européens : ils sont connus au premier tirage, pas à l'ouverture de la saison ; les mieux classés de la saison passée sont exemptés, les
moins bien classés passent par le tour préliminaire (c'est la règle réelle).

Dans le monde, la coupe de la ligue est une `Cup` de rang 1, la nationale est de rang 0 : tout ce qui vaut pour une coupe (repos, résultats, feuilles, primes,
palmarès) vaut pour elle. Les cartons se comptent à part. Sa prime est une part à elle de `finance.toml`.

Ses dates (`league_cup_dates`) peuvent tomber une semaine continentale. Un match y est décalé d'une semaine quand l'un des clubs joue en Europe ces
jours-là : c'est ce qui se fait.

Un club de division inférieure en demi-finale européenne peut n'avoir plus aucun jour libre à trois jours de repos : en dernier recours, il joue après deux
jours. Avant, la partie s'arrêtait.

Écarté : une nature de compétition à part, qui dupliquerait chaque règle de coupe.

### Ce qu'un contenu donne de plus

- `nations/*.toml` : `league_cup`, son nom, et `stadium = { name, city, capacity }`, le stade national, qui accueille aussi la sélection ;
- `performance_place` : le pays a eu l'une des meilleures saisons européennes l'an passé, donc une place de plus. Cette saison inventée est tirée au sort : sans
  cette clé, une partie sur cinq donnait au pays une place européenne de moins qu'en réalité ;
- `clubs.csv` : `last_league_cup` (1 vainqueur, 2 finaliste), `last_continental` (1, 2 ou 3 : la coupe d'Europe gagnée la saison passée) et
  `points_deducted` (points retirés en championnat la première saison).

Ces colonnes sont facultatives : les contenus d'avant restent lisibles, et le format reste 1.

### Le relevé lit mieux les postes

Une fiche qui ne dit que « défenseur » faisait un central. Un club pouvait ainsi n'avoir aucun latéral, et tout son effectif était relevé pour que son meilleur
onze garde la force du club : il jouait ensuite un niveau au-dessus. Le poste vient maintenant aussi du texte de la page et de la page en français ; quand rien
ne le dit, la défense se partage entre les côtés et le centre.

### Sauvegarde

Les règles et le pays changent de forme : `FORMAT_VERSION` passe à 21, sans migration, comme toujours avant la première version publique.

## 3. Hors périmètre

Équipes amateurs de la coupe nationale ; sections géographiques des tirages ; finales de barrage de toutes les divisions le même week-end ; joueurs formés au
club ; contrats et salaires réels (aucune source libre).

## 4. Critère de sortie

- **Dans le dépôt, sur un contenu inventé** de cinq divisions : chaque division joue toutes ses journées entre ses dates ; les barrages des divisions
  inférieures finissent avant l'élite ; la coupe de la ligue a 32 clubs au tour où entrent les européens, quel que soit leur nombre ; ses demi-finales ont
  deux manches ; son vainqueur a sa place ou la rend ; la coupe nationale est pleine au troisième tour ; finales et demi-finales au stade national ;
  trois saisons s'enchaînent ; même graine, même monde. Sans les nouvelles clés, les empreintes existantes ne bougent pas.
- **Sur le championnat réel, hors du dépôt** : sur vingt graines, la corrélation de rang entre le classement moyen simulé et la force réelle des clubs dépasse 0,9
  dans chaque division ; le meilleur club est champion plus souvent que tout autre ; aucun joueur donné ne manque ; les deux pays se jouent ensemble.

## 5. Résultat

Dans le dépôt, le critère tient : `crates/ofm-sim/tests/milestone17.rs` joue les trois saisons, `crates/ofm-content/tests/milestone17.rs` vérifie les fichiers,
les places européennes et ce qu'en disent les écrans. Deux saisons du monde inventé sont identiques avant et après ce jalon (palmarès, transferts, joueurs,
classements) ; seules les empreintes qui portent sur les octets de la sauvegarde ont changé, avec son format.

Sur les championnats réels, vingt graines, les deux pays ensemble :

- corrélation de rang par division : 0,96, **0,84**, 0,94, 0,92 et 0,94 pour le nouveau pays ; 0,93, **0,87** et 0,93 pour le premier. Le seuil de 0,9 est manqué dans les deux
  deuxièmes divisions. Dans celle du nouveau pays, les 24 clubs tiennent en un seul niveau : l'âge de l'effectif et sa profondeur y pèsent autant que l'écart
  de départ ;
- le meilleur club est champion 7 fois sur 20, plus souvent que tout autre ;
- les 4 201 joueurs donnés sont tous dans leur club ; les seuls inventés d'un effectif complet sont 17 gardiens remplaçants ;
- les neuf places européennes de la première saison sont les vraies, dans un monde complet. Un monde « standard » est trop petit pour la troisième coupe
  continentale : le huitième du championnat n'y joue pas l'Europe.

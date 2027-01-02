# Spécification — jeu de gestion de football libre

Version 0.1 — document de conception, à implémenter à partir de zéro.

---

## 1. Intention

Créer un jeu de gestion de football **original**, libre, performant et moddable, destiné à une
communauté qui veut jouer, mais aussi corriger, étendre et héberger ses propres championnats.

Trois convictions guident la conception :

1. **La simulation ne doit pas dépendre de l'affichage.** Le moteur tourne sans interface, se
   teste en ligne de commande, et produit des résultats reproductibles à partir d'une graine.
2. **Le joueur doit pouvoir comprendre ce qui se passe.** Chaque événement de match, chaque
   transfert, chaque note est explicable par une décision identifiable du moteur.
3. **Le contenu appartient à la communauté.** Formats ouverts, données fictives au départ,
   outils d'import et éditeur intégré.

Ce qui suit décrit les règles. L'implémentation est libre, tant que le comportement observable
correspond.

---

## 2. Vocabulaire

- **Monde** : l'ensemble des entités simulées (nations, compétitions, clubs, personnes).
- **Partie** : un monde sauvegardé, avec sa graine aléatoire et son calendrier.
- **Journée de simulation** : l'unité de temps. Un jour simulé déclenche les événements datés.
- **Tick de match** : l'unité de temps interne d'un match, plus fine que la seconde.
- **Entité** : un objet persistant identifié par un numéro stable (personne, club, contrat…).
- **Règle** : contrainte paramétrée par une compétition ou une nation.

---

## 3. Échelle et volumétrie

Le jeu doit tenir trois échelles sans changer de code :

| Niveau | Nations | Clubs | Personnes | Cible mémoire |
|---|---|---|---|---|
| Démo | 1 | 24 | 5 000 | < 100 Mo |
| Standard | 8 | 500 | 120 000 | < 800 Mo |
| Complet | 40 | 6 000 | 900 000 | < 3 Go |

Une partie « complète » doit charger en moins de dix secondes et sauvegarder en moins de deux.
Ces contraintes imposent la conception dès le premier jour : identifiants numériques, tableaux
compactés, index par identifiant, aucune structure arborescente profonde.

---

## 4. Modèle de données

### 4.1 Entités principales

- **Nation** : drapeau, confédération, langue, règles d'éligibilité, niveau de développement.
- **Région** et **ville** : rattachement géographique, population, climat, coordonnées.
- **Compétition** : nation, niveau hiérarchique, format, règles, calendrier, primes.
- **Club** : ville, stade, réputation, finances, infrastructures, affiliations, couleurs.
- **Équipe** : un club aligne plusieurs équipes (sénior, réserve, jeunes par tranche d'âge).
- **Personne** : joueur, membre du staff, arbitre, dirigeant, journaliste, agent.
- **Contrat** : lien entre une personne et une équipe, avec ses termes financiers et sa durée.
- **Stade** : capacité, affluence, état, propriétaire, loyer.
- **Rencontre** : deux équipes, une date, une compétition, un enjeu.
- **Événement** : fait daté et typé (blessure, transfert, titre, promotion, réponse de presse).
- **Actualité** : message destiné au joueur, avec un type, une priorité et un lien vers l'entité.

### 4.2 Relations

Une personne peut être liée à plusieurs équipes (prêt, équipe nationale, réserve). Un club peut
posséder plusieurs stades. Une compétition peut être organisée par une autre compétition. Un
contrat peut contenir des clauses indépendantes (option d'achat, pourcentage de revente, bonus).

Toute relation est **datée** : on doit pouvoir répondre à la question « où jouait-il le 12 mars
de la saison 3 ? » sans reconstruire l'historique.

### 4.3 Identifiants et nommage

Chaque entité possède un identifiant entier stable, unique dans la partie, jamais réutilisé.
Les noms affichés sont des chaînes modifiables, jamais des clés. Le tri, la recherche et le
regroupement se font sur les identifiants et les index, jamais sur les chaînes.

---

## 5. Temps et calendrier

- Le temps avance par **jours**. Un jour sans rencontre se simule en quelques millisecondes.
- Chaque entité peut porter une échéance (fin de contrat, retour de blessure, fin de suspension,
  date d'ouverture du marché). Les échéances sont stockées dans un agenda trié, pas parcourues
  par balayage complet.
- Chaque nation a **ses propres saisons**, sur le rythme de son modèle de calendrier (août-mai
  avec trêve d'hiver, août-mai avec des journées pendant les fêtes, année civile) : des
  intervalles nommés (« 2026-27 », « 2027 »), avec une date de début, une date de fin et des
  phases (préparation, marché, compétition, intersaison). Au 1er juillet de la première saison,
  une nation sur l'année civile est déjà en pleine saison.
- Les **pauses internationales** sont communes au monde, sur le modèle du calendrier
  international réel : quatre fenêtres par an (mars, juin, fin septembre-début octobre,
  novembre). Aucune rencontre de club ne s'y joue, sauf dans un championnat dont les règles le disent ; les sélections nationales y jouent (§10.5).
- Le calendrier d'une saison est **généré** à partir de son modèle, décrit en données (dates de
  la saison et du championnat, trêve, jours du week-end sur lesquels se répartit une journée,
  soir de semaine, journées de fête, dates de coupe, de supercoupe, de match d'appui et de
  barrages), sous contraintes (repos minimum de 3 jours entre deux matchs d'une équipe, périodes
  bloquées), jamais écrit à la main. Quand plus aucun jour ne convient (un club de deuxième division en
  demi-finale européenne, à la dernière semaine de son championnat), un match se joue après deux jours de repos :
  c'est le dernier recours, et jamais moins.
- Les **divisions inférieures** peuvent avoir leurs propres dates (jalon 17) : elles commencent et finissent plus tôt que
  l'élite, jouent en semaine même les semaines de coupe d'Europe, et leurs barrages se jouent pendant que l'élite finit. Un
  championnat peut aussi jouer pendant les pauses internationales, sans les joueurs appelés (jalon 18). Chaque division peut avoir ses
  dates, et deux clubs d'un même stade ne reçoivent pas à la même journée (jalon 19). Un barrage peut opposer deux divisions qui n'ont pas les mêmes
  dates, si le championnat de celle du haut finit avant lui (jalon 20).
- Une saison commence le lendemain de la précédente. Un modèle impossible à tenir est refusé à la création de la
  partie, pas en cours de saison.

---

## 6. Personnes

### 6.1 Attributs

Un joueur possède quatre familles d'attributs, chacune sur une échelle de 1 à 20 :

- **Technique** : contrôle, passe, tir, dribble, tête, tacles, marquage, coups de pied arrêtés.
- **Mental** : agressivité, anticipation, sang-froid, concentration, créativité, décisions,
  détermination, leadership, positionnement, travail d'équipe.
- **Physique** : accélération, vitesse, endurance, force, détente, agilité, équilibre.
- **Gardien** : arrêts réflexes, prise de balle, jeu aérien, sorties.

À cela s'ajoutent des qualités transverses : pied fort, taille, poids, polyvalence par poste,
aptitudes particulières (gestes techniques signature), réputation, potentiel, âge.

Le potentiel n'est **pas** un chiffre affiché : c'est une borne interne, connue approximativement
par le club formateur, révélée progressivement par les performances et le temps de jeu.

**Dans le jeu (jalon 15) : des qualités selon le poste.** Une seule table, `[positions.needs]` (`data/match.toml`), dit ce que chaque
poste demande de chaque qualité, de 0 à 9. Tout en découle :

- le niveau d'un joueur est la moyenne de ses qualités, pesées par ce que demande son meilleur poste. À un autre poste, on pèse avec les besoins de
  cet autre poste, puis on retire ce qu'il perd à ne pas le connaître ; un club qui recrute en tient compte ;
- un joueur est fait pour son poste : à niveau égal, un défenseur central a 5 points de tacle et 6 de marquage de plus qu'un attaquant, qui a 5 points
  de tir de plus que lui. Un point vaut autant à tous les postes : un attaquant et un défenseur de niveau 12 se valent ;
- la taille suit le poste (189 cm pour un gardien, 187 pour un central, 177 pour un ailier, à 12 cm près).

Mesures, sources et choix : `docs/superpowers/specs/2026-12-31-jalon-15-qualites-par-poste-design.md`.

### 6.2 État

Chaque personne porte un état courant : condition physique, forme, moral, fatigue accumulée,
blessures, suspensions, bonheur au club, relations (entraîneur, coéquipiers, supporters, presse).

L'état évolue par petites touches chaque jour et brutalement lors d'événements (match, réunion,
transfert). Il influence les performances, la probabilité de blessure et les décisions de carrière.

**Dans le jeu (jalon 5).** Deux nombres de 0 à 100 par joueur, le moral et la confiance dans son entraîneur, avancent
vers une cible après chaque match de son équipe (et au bilan des quatre semaines quand elle ne joue pas). La cible est
la somme de raisons recalculées à la demande : rien à sauvegarder pour l'expliquer (§12).

### 6.3 Progression et déclin

La progression dépend de l'âge, du temps de jeu, de la qualité de l'entraînement, du niveau de
l'adversité, de la personnalité et du potentiel restant. Elle est plus rapide entre 16 et 23 ans,
plate autour de 27-29, puis déclinante, avec des profils atypiques (gardiens tardifs, joueurs
physiques précoces).

Aucune progression n'est garantie : un joueur mal encadré peut plafonner sous son potentiel.

**Dans le jeu (jalon 4).** Un bilan toutes les quatre semaines, un lundi (`Due::Review`). Le joueur comble une
part de sa marge (potentiel moins capacité), selon son âge en mois, décalé par son poste et par son propre rythme,
puis selon son temps de jeu, le niveau de son effectif, son encadrement, sa fatigue et son sérieux. Le physique
vient d'abord et part le premier, à partir de 29 ans ; le mental gagne encore après 26 ans. Les points sont
entiers, arrondis au sort : aucun état fractionnaire à sauvegarder. Mesuré sur dix saisons (`milestone4`) : pic à
27 ans pour l'attaque, 28 pour la défense, 31 pour les gardiens ; à marge égale, un jeune qui joue progresse une
fois et demie plus vite que sur le banc. `ofm joueur` montre chaque raison. Les clubs ne lisent pas le potentiel
mais une estimation (`outlook`), fausse de 3,5 niveaux au plus à 16 ans, exacte à 24. L'entraînement renforce d'abord la qualité la plus en
retard sur ce que demande le poste (jalon 15) : après cinq saisons, les écarts entre les postes sont les mêmes qu'à la création.

### 6.4 Blessures

Trois familles : traumatisme (contact), surcharge (répétition), chronique (terrain, hygiène de
vie). La probabilité dépend de la condition, de l'intensité de l'entraînement, de l'âge, du style
de jeu, de la qualité du staff médical et du terrain.

Une blessure a une gravité, une durée estimée (avec incertitude), un risque de rechute et un
effet sur les attributs physiques à court terme.

**Dans le jeu (jalon 4).** Vingt-cinq blessures nommées (`data/match.toml`) en trois familles : choc et entorse,
muscle, usure (à l'entraînement seulement). Le risque d'un joueur est le produit de sa fragilité, de son âge, des
matchs enchaînés, d'une rechute possible pendant 60 jours et de son staff. Au-delà de quatre semaines d'absence,
le physique baisse et la reprise est progressive. Mesuré sur dix saisons, et en face l'étude UEFA : 27,9 blessures
pour 1 000 h de match (27,5), 17 % de plus de quatre semaines (16), 10 % de rechutes (12). L'état du terrain n'est
pas encore pris en compte.

### 6.5 Staff

Les membres du staff couvrent : entraîneur principal, adjoints, préparateurs physiques,
entraîneurs des jeunes, recruteurs, médecin, kinés, analyste de données, directeur sportif.
Chacun a des attributs (compétence, détermination, relationnel, spécialité) et une zone
d'influence sur la simulation.

**Dans le jeu (jalon 4).** Quatre métiers par club, avec une compétence de 1 à 20 : entraîneur principal
(technique, mental), préparateur physique (physique, blessures), entraîneur des jeunes (centre de formation),
médecin (blessures).

**Dans le jeu (jalon 5).** Les entraîneurs principaux changent de club : renvoi, contrat non prolongé, départ vers
un club plus grand, retraite, démissions des humains (§16, §18). Les autres métiers restent en place et sont remplacés à 65 ans.

**Dans le jeu (jalon 9).** Cinquième métier : le responsable du recrutement, qui fait la qualité des rapports (§14). Ses recruteurs sont un
nombre, de 1 à 12 selon la réputation du club, pas des personnes.

---

## 7. Clubs et équipes

Un club est une structure administrative (finances, réputation, infrastructures, vision) qui
aligne une ou plusieurs équipes. Chaque équipe a un effectif, un encadrement, une tactique par
défaut et un niveau de compétition.

Sous-structures à prévoir : équipe réserve, équipes de jeunes par tranche d'âge, équipes
affiliées (prêt de joueurs, partage de formation), équipe féminine, section amateur.

Un club possède des **infrastructures** notées : centre de formation, centre médical,
recrutement, stade, boutique. Elles influencent des probabilités, jamais directement un résultat.

---

## 8. Contrats, marché et mobilité

### 8.1 Contrat

Un contrat lie une personne à une équipe pour une durée, une rémunération hebdomadaire ou
mensuelle, des primes (apparition, but, titre), des clauses (libération, option, pourcentage à
la revente), et éventuellement un rôle promis (titulaire, rotation, doublure).

Le contrat a un **coût réel** pour le club (salaire + charges + amortissement du transfert) qui
doit être distinct du salaire affiché.

**Dans le jeu (jalon 3).** Durée d'un contrat : de la fin de la saison à cinq ans, trois pour un mineur ; un
joueur est engagé par trois clubs au plus dans une saison. Un transfert finit l'ancien contrat la veille et
en ouvre un autre ; un prêt est un second contrat, qui court pendant celui du club propriétaire et dont le
salaire est la part payée par l'emprunteur. À la fin de son contrat, un joueur est libre ; le staff est
prolongé d'office. Clauses : libération, pourcentage à la revente, option et obligation d'achat. L'argent d'une
obligation, agents compris, est mis de côté à la signature du prêt, au prix convenu ; pour un jeune qui peut
encore mûrir, dont personne ne connaît la valeur à venir, le prêt n'a qu'une option. Un club ne propose jamais à
un joueur plus d'un cinquième de sa masse salariale (`top_wage`) : le reste de l'effectif partirait. *Reporté :*
primes individuelles, rôle promis, marché du staff, numéros de maillot.

### 8.2 Négociation

La négociation est un échange borné en tours, avec une mémoire : un club se souvient d'une
offre refusée, un agent se souvient d'une promesse non tenue. Trois variables pilotent l'issue :
l'écart financier, la valeur sportive du projet, et la relation entre les parties.

Un refus doit toujours avoir une raison identifiable par le joueur (salaire, temps de jeu,
réputation, rôle, délai).

**Dans le jeu (jalon 3).** Le club relève son offre en trois tours au plus. Le joueur donne quatre notes
bornées (salaire, temps de jeu, niveau du club, attaches) et accepte si leur somme est positive ; sinon les
quatre notes sont gardées comme raison. Le vendeur part de la valeur du joueur, de son importance, de la
rivalité entre les clubs et de son besoin d'argent. Chaque issue reste visible un mois (`ofm transferts
--club`), et le club n'insiste pas pendant ce temps. Depuis le jalon 5, une cinquième note compte le moral d'un
joueur malheureux ; celui qui a demandé à partir ne prolonge pas, et son club le cède au prix d'un joueur en trop.
Depuis le jalon 6, un manager humain peut recruter lui-même : le vendeur donne son prix, le joueur ses raisons, et après trois
échecs plus personne n'écoute pendant un mois. *Reporté :* agents en tant que personnes, promesses faites à la signature.

### 8.3 Transferts

Deux fenêtres par saison, paramétrables par nation. Un transfert peut être : définitif,
avec paiement échelonné, avec bonus conditionnels, avec pourcentage de revente, ou prêt
(sec, avec option d'achat, avec obligation d'achat, avec participation au salaire).

Le club vendeur évalue selon : besoin au poste, valeur sportive, âge, potentiel, profondeur
d'effectif, situation financière, calendrier. Un club en difficulté financière vend plus vite.

**Dans le jeu (jalon 3).** Fenêtres datées par calendrier de nation, 12 et 8 semaines au plus, 16 en tout. Hors
fenêtre, seul un joueur sans contrat s'engage tout de suite ; un joueur à moins de six mois de la fin de son
contrat peut signer pour la saison suivante. Un club qui n'a pas de quoi remplir une feuille de match (18 joueurs,
dont un gardien) engage aussitôt des joueurs sans contrat, sauf pendant le premier mois de la saison, où il
recompose son effectif. Prêts d'un an au plus, de plus de 21 ans : six donnés, six reçus,
trois entre deux clubs. 5 % d'une indemnité vont aux clubs qui ont formé le joueur entre 12 et 23 ans.
Les offres pour les joueurs d'un manager qui recrute attendent sa réponse quelques jours, puis expirent ; une clause
libératoire se paie sans son avis (jalon 6). Celle d'un autre humain aussi, qui apprend sa réponse le lendemain (jalon 8).
*Reporté :* bonus conditionnels, échange de joueurs, indemnité de formation.

### 8.4 Éligibilité et permis

Chaque nation définit ses règles d'éligibilité : quotas d'étrangers, permis de travail avec
critères (sélections, niveau du championnat d'origine, salaire), exceptions, exemptions.
Les règles sont **des données**, pas du code : une nation doit pouvoir changer de régime sans
recompiler.

**Dans le jeu (jalon 3).** Liste de 25 joueurs de plus de 21 ans, dont 17, 12 ou 9 étrangers au plus selon la
nation (`registration`, par profil) ; pas de transfert international avant 18 ans. *Reporté :* permis de travail à points,
joueurs formés sur place.

---

## 9. Finances

### 9.1 Revenus

Billetterie (affluence × prix × catégories), droits télévisions (par compétition et classement),
sponsoring (principal, équipementier, secondaires), merchandising (réputation et taille de la
base de supporters), primes de compétition, ventes de joueurs, subventions.

### 9.2 Dépenses

Salaires et charges, amortissement des transferts, fonctionnement du stade, infrastructures,
académie, déplacements, indemnités de licenciement, intérêts d'emprunt.

### 9.3 Contrôles

Trois mécanismes, tous paramétrables par compétition : plafond de masse salariale, équilibre
financier sur plusieurs saisons, plafond d'investissement. Les sanctions sont graduées :
avertissement, amende, restriction de recrutement, retrait de points, exclusion.

**Dans le jeu (jalon 3).** Deux contrôles à la clôture de la saison (`control`) : pertes cumulées sur trois
saisons pour toute nation, coût de l'effectif sur les revenus pour les clubs engagés en coupe continentale.
Une récidive dans les quatre saisons passe au degré suivant ; l'interdiction de recruter dure jusqu'à la fin de
la première fenêtre, et n'empêche pas d'engager des joueurs sans contrat jusqu'à 18. *Reporté :* plafond d'investissement, exclusion.

### 9.4 Lisibilité

Le joueur doit pouvoir répondre en un écran à : combien je gagne, combien je dépense, combien il
me reste, et quelles sont les échéances des douze prochains mois. Toute ligne doit être
cliquable jusqu'à son détail.

**Dans le jeu (jalon 3).** Un compte par club et par saison, en 18 postes ; la trésorerie n'est pas stockée : c'est
l'ouverture plus la somme des postes. Une indemnité compte quand elle est versée : l'amortissement (§9.2) n'est
pas suivi. Versements et paies le dernier jour du mois. *Reporté :* travaux du stade, emprunts négociés.

---

## 10. Compétitions

### 10.1 Formats

Le moteur doit gérer, par paramétrage : championnat aller-retour, format à plusieurs phases,
poules, élimination directe avec ou sans match retour, barrages, phases finales, tournois courts.

Formats de base en place depuis le jalon 1a, assemblés par les profils de nation en données
(une nouvelle ligue qui les réutilise ne demande pas de recompiler) :

- **championnat** à N rencontres contre chaque adversaire (2 par défaut) ;
- **élimination directe** : tirage au sort ou appariement par le classement, match unique ou
  aller-retour, égalité réglée au choix par compétition, et par tour de barrage (prolongation
  puis tirs au but, tirs au but directs, ou qualification du mieux classé) ; la coupe nationale
  fait entrer chaque division à son tour ;
- **barrage** en **duel** entre deux divisions ou en **échelle** sur plusieurs tours, chaque tour
  déclarant les places du classement qui y entrent ;
- **supercoupe** à deux clubs (champion, vainqueur de la coupe) ou à quatre (avec le dauphin et
  le finaliste de la coupe), en ouverture ou en cours de saison ;
- **coupe de la ligue** (jalon 17), une seconde coupe facultative aux mêmes règles que la première. Une coupe peut n'ouvrir qu'aux
  premières divisions, être **pleine à un tour donné** (des clubs exemptés ou un tour préliminaire font le compte), faire entrer plus
  tard les clubs engagés en Europe, qui ne se rencontrent alors pas entre eux, jouer ses demi-finales en deux manches ou sur
  terrain neutre, et donner une place européenne, rendue au championnat si son vainqueur est déjà qualifié ;
- **division à groupes** (jalon 18) : plusieurs championnats de même rang et de même taille. Un club va dans le groupe de sa région, tant qu'il y a
  de la place. Montées, descentes et places de barrage se comptent par groupe ; un barrage croise les groupes et peut avoir plusieurs vainqueurs ;
- **équipe réserve** (jalon 18) : un club qui a un club parent. Elle ne joue pas les coupes du pays et n'est jamais dans la division de son parent, sauf
  la dernière : sa montée passe au suivant du classement, et elle est reléguée quand son parent arrive, à la place d'un autre ;
- **coupe à gros contre petits** (jalon 18) : jusqu'à un tour donné, les clubs de la supercoupe et des plus hautes divisions tirent ceux d'en bas ; les
  clubs de la supercoupe peuvent entrer plus tard que leur division ;
- **barrages à deux sens** (jalon 19) : une frontière peut avoir, en plus de son barrage de montée, un **barrage de maintien** entre clubs de la division
  du haut. L'un comme l'autre peut être **réglé d'avance** par un écart de points. Chaque tour dit comment ses clubs se rencontrent : par rang, à
  tableau fixe, groupe par groupe, à têtes de série ou au tirage ; et la coupe de la division du bas peut y donner une place ;
- **coupe à tableau** (jalon 19) : ses numéros suivent la saison passée, le tenant d'abord, et toutes ses affiches possibles sont connues avant la
  saison ; les derniers numéros sont pour des clubs invités de la division d'en dessous. Une seconde coupe peut être **réservée à une
  division**, entre voisins aux premiers tours ;
- **coupe à deux chapeaux** (jalon 20) : au premier tour, les mieux classés de la saison passée tirent les autres, qui reçoivent ; au deuxième, les
  clubs des premières divisions tirent ceux d'en dessous, qui reçoivent ensuite toujours. Ce qui reste d'un chapeau plus grand se tire entre soi ;
- **réserve de jeunes** (jalon 20) : un profil peut fermer ses premières divisions à toutes les équipes réserves, et dire l'âge de leurs joueurs, avec
  quelques places pour de plus âgés. L'âge se compte au premier jour de la saison ; une réserve ne signe ni ne prolonge au-delà de ses places ;
- **supercoupe chez l'adversaire du champion** (jalon 20), et le même week-end que la coupe si ses deux clubs y ont une autre date ;
- **division en deux phases** (jalon 21) : la dernière division joue d'abord ses groupes, puis des poules qui mêlent les groupes, chacune avec les places
  qu'un profil lui donne et, au besoin, des points de départ. La première poule décide des montées et du barrage ; la place d'un club dans la saison
  reste celle de son groupe, et c'est elle que sa direction juge ;
- **coupe réservée aux meilleurs** (jalon 21) : les premiers de chaque division de la saison passée, dans un tableau fixe dont les tours peuvent se suivre
  en quelques jours ;
- **stade de la supercoupe et de la seconde coupe** (jalon 21), quand ce n'est pas le stade national ;
- **stade national** : il accueille les finales et la sélection ; sans lui, le plus grand stade de club le fait.

Formats continentaux du jalon 1b, sur le modèle du système européen réel actuel (conception
`docs/superpowers/specs/2026-12-14-jalon-1b-coupes-continentales-design.md`) :

- **tours préliminaires** aller-retour par **voies** (champions, ligue), têtes de série au
  coefficient, repêchage des perdants vers la compétition inférieure, rééquilibrage quand une
  place se libère ;
- **phase de ligue** (format suisse) : un classement unique, adversaires tirés par chapeaux sous
  contraintes de nation ;
- **phase finale** à tableau fixe : barrages des places intermédiaires, puis élimination directe
  jusqu'à une finale sur terrain neutre fixé d'avance.

### 10.2 Règles

Une compétition porte un ensemble de règles : nombre de remplaçants, critères de départage,
quotas de joueurs formés localement, restrictions d'âge, primes, sanctions disciplinaires.
Les règles composent entre elles (une coupe hérite des règles de base de sa nation).

**Départage expliqué** : après les points, chaque profil ordonne ses critères (différence de
buts, buts marqués, confrontations directes, victoires, victoires et buts à l'extérieur). Pour
deux équipes consécutives à égalité de points, le classement dit quel critère les a séparées et
les valeurs comparées. **Dernier recours**, au choix du profil : le tirage au sort, ou un match
d'appui sur terrain neutre quand la place est décisive (titre, montée, descente, barrage) et le
tirage au sort sinon. Le match d'appui oppose deux équipes : une égalité parfaite entre trois
équipes ou plus se règle par tirage au sort, même sur une ligne décisive. Un profil peut aussi vouloir, en première division, le match
d'appui **avant** tout critère, dès l'égalité de points, en une manche ou en deux (jalon 19) ; à trois équipes ou plus, ce sont alors les
critères qui choisissent les deux qui rejouent. Il n'a pas lieu si l'une des deux a encore un match ailleurs.

### 10.3 Montées, descentes et qualifications

Chaque compétition définit ses places qualificatives vers d'autres compétitions, avec des
critères (classement, vainqueur de coupe, fair-play, coefficient). Un club doit pouvoir savoir
« pourquoi je suis qualifié » et « pourquoi je ne le suis pas ».

Les places continentales suivent une **liste d'accès par rang de nation** au coefficient (5
saisons ; le classement de la saison n fixe la saison n+2) ; une place inutilisée passe au suivant
du championnat ou se rééquilibre dans la compétition.

### 10.4 Calendrier et enjeux

Une rencontre porte un enjeu calculé ( titre, maintien, qualification, derby, revanche). Cet
enjeu alimente la motivation des joueurs, la couverture médiatique et la confiance du board.

### 10.5 Sélections nationales

À partir de huit nations dans le monde, chacune a une équipe : des joueurs prêtés par leurs clubs quelques jours, jamais sous
contrat. Leurs compétitions sont des données (`data/international/`), comme les autres.

**Dans le jeu (jalon 12).** Un cycle de quatre ans, sur le modèle réel :

- **Série des Nations**, les années paires : divisions de 16 (de 8 dans un petit monde), groupes de 4 en aller-retour à l'automne. Les
  deux premiers de chaque groupe de la première division jouent les quarts en mars ; le dernier carré a lieu en juin chez l'un des
  quatre. Le premier d'un groupe monte, le dernier descend.
- **Championnat des Nations** (2028, 2032…) et **Mondial des Nations** (2030, 2034…) : éliminatoires en groupes de 4 l'automne d'avant,
  vainqueurs qualifiés, meilleurs suivants en barrages en mars, phase finale en juin et juillet dans un pays tiré au sort, qualifié
  d'office et toujours à domicile. Elle a 4, 8 ou 16 places à partir de 8, 16 ou 32 nations.
- **Amicaux** pour qui n'a pas de match officiel dans une fenêtre, fixés trente jours avant.

**Le classement des nations** se recalcule depuis les matchs joués : chaque match fait passer des points d'un camp à l'autre selon
le résultat attendu et l'importance de la compétition. Il fait les chapeaux des tirages.

**La liste** : au premier jour d'une fenêtre ou deux jours avant un tournoi, 26 joueurs dont 3 gardiens, choisis poste par poste sur le
niveau, le temps de jeu récent et l'expérience en sélection. Un blessé ou un suspendu n'est pas appelé. À partir de 31 ans, un joueur peut
mettre fin à sa carrière internationale après un tournoi.

**Pour un club** : un joueur appelé ne joue ni ne s'entraîne chez lui jusqu'au dernier match de sa sélection, revient fatigué, parfois
blessé. Ses cartons en sélection ne le suspendent qu'en sélection. Ces matchs ne rapportent rien aux clubs et ne changent ni le vestiaire,
ni la direction. Un championnat sur l'année civile continue pendant un tournoi, sans ses internationaux.
*Reporté :* sélectionneurs (humains ou nommés), sélections de jeunes, indemnités aux clubs, doubles nationalités, match pour la troisième place.

---

## 11. Le match

### 11.1 Entrées

Deux équipes, leur tactique, leurs instructions, l'état des joueurs, le terrain, la météo,
l'arbitre, l'enjeu. Aucune autre entrée : le match ne lit pas l'interface.

**Dans le jeu (jalon 6).** Les décisions prises pendant le match (consignes, changements) sont des entrées datées à la
demi-seconde. Le match du manager est joué une première fois, montré, puis rejoué à chaque décision : ce qui précède ne bouge
pas. La journée joue ensuite le match avec les mêmes entrées, donc exactement celui qui a été vu. Un changement se
fait au prochain arrêt de jeu ; un blessé est remplacé d'office si le manager n'a rien demandé.

### 11.2 Simulation

Le match avance par ticks courts. À chaque tick, chaque joueur prend une décision (se déplacer,
presser, passer, tirer, tacler) selon ses attributs, son rôle, ses consignes, sa condition et le
contexte spatial. Les duels se résolvent par comparaison probabiliste, jamais par script.

Le moteur produit une **trace d'événements** : passes, tirs, arrêts, fautes, cartons, buts,
changements de possession, avec position, minute et acteur. La trace est la source unique de
vérité pour les statistiques, le rendu et le replay.

### 11.3 Sortie

Statistiques d'équipe et de joueur, notes individuelles justifiées, événements, fatigue, blessures,
cartons, et un résumé lisible. La note d'un joueur doit être décomposable (contribution offensive,
défensive, discipline, efficacité). L'écart de buts aussi : niveau des onze, terrain, joueurs en moins,
occasions créées, réussite.

### 11.4 Déterminisme

Une même graine, mêmes effectifs, mêmes consignes ⇒ même match, au tick près. Le moteur utilise
un générateur pseudo-aléatoire par sous-système (duels, blessures, arbitrage) pour qu'un
changement local n'altère pas tout le reste.

### 11.5 Rendu

Le rendu est un **consommateur** de la trace. Trois niveaux : résumé textuel, vue 2D, vue 3D
optionnelle. Le jeu doit être entièrement jouable sans 3D.

### 11.6 Tactique

Une tactique combine : une formation (positions de base), des rôles par poste, des consignes
collectives (hauteur, pressing, largeur, rythme, construction) et des consignes individuelles
(marquage, liberté, tirs de loin). Les consignes doivent produire des effets mesurables et
explicables, pas des placebo. Aucune ne doit gagner un match à elle seule : chacune a son prix.

**Dans le jeu (jalon 10) : le système d'un club.** Chaque entraîneur a une formation à lui, tirée une fois pour toutes selon la
fréquence des formations (`popularity` dans `tactics.toml`). Le système d'un club est celle qu'un humain a choisie, sinon celle de son dernier
entraîneur géré par l'ordinateur : un humain qui n'a rien choisi garde celui pour lequel son effectif a été bâti. L'entraîneur joue
son système quatre fois sur cinq, et en change quand les joueurs du jour rendent une autre formation nettement meilleure (`coach.faith`).
Mesures, sources et choix : `docs/superpowers/specs/2026-12-30-jalon-10-systeme-de-jeu-design.md`.

**Dans le jeu (jalon 15) : les défenseurs comptent.** Un bon marqueur lâche moins son adversaire et le gêne quand il tire ; un bon passeur trouve des
intervalles que l'adversaire ne coupe pas, selon la lecture du jeu de celui-ci. Un point de plus partout chez un défenseur vaut maintenant un tiers de ce
qu'il vaut chez un ailier, contre un sixième avant. Des attaquants alignés en défense, à niveau égal, donnent 7 % de buts attendus de plus
à l'adversaire.

**Dans le jeu (jalon 16) : aucune formation ne gagne à elle seule.** À joueurs égaux, le 4-3-3 valait 0,6 but de plus par match que la moyenne et le
5-3-2 autant de moins : trop d'attaquants hauts d'un côté, des latéraux trop bas de l'autre. Les places de quatre formations ont été réglées par
simulation, et chacune reste à moins de 0,25 but par match de la moyenne.

Conception, cibles de calibrage et choix du jalon 2 :
`docs/superpowers/specs/2026-12-28-jalon-2-moteur-de-match-design.md`.

---

## 12. Vestiaire, morale et relations

Le groupe est un réseau de relations : affinités entre joueurs, respect envers l'entraîneur,
hiérarchie informelle (leaders, influenceurs, marges). La cohésion influence la performance
collective, la probabilité de conflit et la réaction aux décisions.

Outils du joueur : réunion d'équipe, entretien individuel, promesses (temps de jeu, rôle,
transfert), sanctions, mise à l'écart. Chaque promesse est un engagement daté, suivi et évalué.

Un joueur mécontent doit exprimer une **raison** (temps de jeu, salaire, ambitions, conflit,
résultats) et une **attente** chiffrée, sinon le système est incompréhensible.

**Dans le jeu (jalon 5).** Règles dans `data/dressing_room.toml`, code dans `ofm-sim/src/life/`.

- **Moral** : temps de jeu (part des minutes attendue selon sa place et son âge, contre la part jouée), résultats,
  salaire, niveau du club, entraîneur, événements récents. **Confiance** : compétence de l'entraîneur, résultats, temps
  de jeu, avis des cadres, événements.
- **Influence** : autorité, âge, ancienneté, place dans l'effectif. Les quatre premiers sont les cadres. Le **soutien** est la
  moyenne des confiances pondérée par l'influence. Au-dessous de 28, **le vestiaire est perdu**.
- **Sur le terrain** : le soutien et les années passées ensemble valent quelques centièmes de point d'aptitude par
  équipe, le moral jusqu'à 3 % par joueur. Un vestiaire perdu coûte environ 0,3 point par match. Les deux sont
  écrits dans la feuille de match, pour le rejeu.
- **Paroles** : féliciter, critiquer, rassurer, promettre du temps de jeu ou un départ (une fois par quinzaine et par joueur) ;
  réunion pour calmer, encourager ou exiger. Les chances dépendent de la confiance, de la compétence de
  l'entraîneur, de la fierté du joueur et de ce qui est mérité.
- **Promesse** : soixante-quinze jours, jugée sur les minutes que le joueur pouvait jouer ; blessé tout du long, elle s'éteint.
  Rompue, elle coûte plus du double de ce qu'elle rapporte tenue.
- **Mise à l'écart** : il ne joue plus ; ses compatriotes le prennent mal, et tout le groupe s'il est cadre.

Aucune étude ne chiffre les joueurs mécontents ni les vestiaires perdus : la fréquence visée (environ 4 % de
mécontents, environ un club sur cent dont le vestiaire est perdu à un moment donné) est une estimation ; on en mesure 2,6 % au jalon 15. *Reporté :* liens stockés
entre joueurs, conflits entre deux joueurs, mises à l'écart décidées par l'ordinateur.

---

## 13. Entraînement et développement

Trois programmes par semaine, par équipe ou par joueur : physique, technique, tactique, repos,
récupération, cohésion. Chaque programme a un coût de fatigue et un gain attendu par attribut.

L'intensité globale règle le curseur performance/blessure. Le staff module l'efficacité.
Un joueur surutilisé progresse moins et se blesse plus : c'est le cœur du dilemme de gestion.

**Dans le jeu (jalon 4).** Six semaines types (`data/development.toml`) : vacances, préparation, sans match, un
match, deux, trois ou plus. L'ordinateur choisit d'après le calendrier de l'équipe ; rien à sauvegarder. Deux
matchs par semaine pendant un mois empêchent l'énergie de revenir tout à fait : l'entraîneur fait tourner. Un
manager humain change ces semaines à partir du lundi suivant et peut donner à un joueur un travail individuel, qui
avance une famille d'attributs et freine un peu les autres (jalon 6). La cohésion vient des
mois passés ensemble (§12), pas d'un programme.

---

## 14. Formation, jeunes et recrutement

Chaque club a une académie notée, un budget et un réseau de recrutement. Les jeunes générés
chaque saison (« nouvelles générations ») ont un profil déterminé par la nation, la réputation du
club, la qualité de l'académie et une part d'aléatoire.

Les recruteurs produisent des **rapports** avec une incertitude : un joueur inconnu a une
fourchette d'attributs large, un joueur suivi longtemps a une fourchette étroite. L'incertitude
est une mécanique, pas un décor.

**Dans le jeu (jalon 4).** À 19 ans, un jeune quitte le centre. Son club le garde s'il le croit capable de
dépasser son niveau d'un point pour une place à pourvoir, de deux pour une place de plus ; les autres partent
libres. Un club qui ne peut pas remplir une feuille de match garde tout le monde.

**Dans le jeu (jalon 9) : les recruteurs.** Un club ne connaît exactement que ses joueurs. Des autres, il a une estimation et sa marge :

- **Sans envoyer personne**, il connaît mieux ceux de sa division que ceux de son pays, et ceux de son pays que les étrangers. Les vedettes sont
  connues partout, les jeunes des centres de formation presque pas, ses anciens joueurs de moins en moins.
- **Un match vu** apprend une part de ce qui reste à savoir, selon la compétence du responsable, le temps de jeu et le nombre de joueurs regardés à la
  fois. Un joueur qui ne joue pas n'apprend rien. Un rapport vieillit. Mesuré (`milestone9`) : ±2 niveaux pour un étranger jamais vu, ±0,4 au plus
  après six matchs.
- **Suivre un joueur** : un recruteur en voit quatre par semaine. **Prospecter** : un recruteur regarde quatre matchs par semaine d'une compétition,
  pour un poste et un âge au choix, et revient avec des noms.
- **L'erreur** est propre à chaque club et ne change pas quand on revient sur la fiche ; la vérité est toujours dans la fourchette. Niveau, potentiel,
  attributs, valeur, salaire et place promise en dépendent, ainsi que le tri et les filtres de la recherche. Forme, fatigue, moral et progression ne se voient que chez soi ;
  blessures, statistiques et contrats sont publics.
- **Les clubs de l'ordinateur se trompent aussi** : avant une offre, leurs recruteurs voient le joueur cinq fois, puis le club choisit, paie et promet
  d'après ce qu'il croit. Le vendeur connaît son joueur. La part des minutes jouées par les recrues n'en est pas changée.

La CLI (`joueur`, `effectif`) montre la vérité : c'est l'outil de l'observateur. *Reporté :* embauche de recruteurs, frais de voyage, rapport sur le
prochain adversaire.

---

## 15. Médias et pression

Conférences de presse, interviews, réactions aux rumeurs, déclarations. Les médias posent des
questions contextuelles (forme, transfert, rivalité, crise) et les réponses modifient : moral des
joueurs, relation avec le board, réputation du manager, réaction des supporters.

Le système doit rester **non répétitif** : banque de questions par contexte, avec variantes et
mémoire des réponses récentes.

**Dans le jeu (jalon 5).** Après chaque match d'un entraîneur humain, une à trois questions parmi treize situations
(`data/press.toml`) : arrivée, ultimatum, vestiaire perdu, joueur malheureux ou sur le départ, série, blessés, score du match. Les
seize dernières questions ne sont pas reposées. Chaque réponse a un ton, et chaque ton ses effets sur l'effectif, le
joueur cité, la direction et les supporters. Sans réponse, la conférence expire au match suivant. *Reporté :*
conférences des entraîneurs de l'ordinateur, interviews, déclarations spontanées.

---

## 16. Conseil d'administration et vision

Le board fixe des objectifs (classement, finances, jeu, formation), une enveloppe de transfert,
un budget salarial, et une vision à moyen terme (identité de jeu, développement des jeunes).
Il évalue le manager par la confiance, mise à jour après chaque événement significatif.

Toute demande du manager (budget, infrastructures, recrutement) a un coût politique et une
probabilité de refus motivée.

**Dans le jeu (jalon 5).** L'objectif est la place que paie la masse salariale du club dans son championnat. La
confiance part de 50 et ajoute six parts, toutes visibles (`ofm direction`) : résultats récents comparés à ce que
valaient les deux onze, classement, vestiaire, supporters, finances, crédit. Sous un seuil propre à chaque club,
l'entraîneur reçoit un **ultimatum** : tant de points en quatre matchs. Raté, il part. Un nouveau venu a quinze matchs de
répit. Au dernier match national de la saison, la direction décide aussi de prolonger ou non, et peut se séparer d'un
entraîneur qui n'a plus sa confiance. Demandes possibles : transferts, salaires, temps ; chacune coûte du crédit.
Sur trois saisons, 62 % des clubs changent d'entraîneur en un an (65 % en réalité). *Reporté :* vision, infrastructures,
objectifs autres que le classement, changement de propriétaire.

---

## 17. Interface

Écrans indispensables :

1. Effectif (liste, tri, comparaison, notes de rol)
2. Fiche joueur (attributs, contrat, historique, rapports)
3. Tactique (terrain, rôles, consignes, répétition)
4. Match (résumé, stats, notes, replay)
5. Calendrier et résultats
6. Transferts (recherche, filtres, négociations en cours)
7. Finances (mensuel, annuel, projections)
8. Compétitions (classements, calendrier, règles)
9. Actualités (filtrées, priorisées, cliquables)
10. Entraînement (programmes, charge, blessures)
11. Staff et académie
12. Réunions et conversations

Principe : **aucun écran ne bloque la simulation**, et tout chiffre affiché est cliquable
jusqu'à son calcul.

**Dans le jeu (jalon 6).** Les douze écrans existent, plus la presse, la direction et la recherche d'un club. Un écran est
une fonction pure du monde qui rend des blocs (tables, faits, boutons, terrain, film) ; la fenêtre (egui) sait dessiner chaque
bloc une fois pour toutes. La simulation tourne dans son propre fil : elle reçoit des demandes et rend des vues datées.
« Continuer » laisse passer les jours jusqu'à ce que quelque chose attende le manager : match, offre, conférence, ultimatum,
blessure longue ; sans club, un club de son pays qui cherche un entraîneur. *Reporté :* comparaison de joueurs, projections
financières, répétition de combinaisons, changement de formation en cours de match, sons, langues autres que le français.

---

## 18. Intelligence artificielle des clubs

Un club non joueur doit : choisir un onze, adapter sa tactique à l'adversaire, recruter selon
ses besoins, gérer les contrats, réagir aux blessures, et changer d'entraîneur en cas d'échec.

Ces décisions sont **prioritisées par un budget de calcul** : chaque club a un quota de réflexion
par jour, ce qui garantit que la simulation d'une journée reste bornée en temps.

**Dans le jeu (jalon 3).** Pendant une fenêtre, un club réfléchit un jour sur cinq, regarde un nombre borné de
candidats et conclut au plus une affaire ; les réflexions se font en parallèle sur le monde du matin, puis les
affaires s'appliquent une par une dans un ordre fixe. Le choix porte son score en quatre parts : besoin,
valeur, finances, calendrier. Depuis le jalon 4, un club ne revend pas avant six mois un joueur venu d'ailleurs,
renonce à celui qui sera absent plus d'un mois et cherche un remplaçant à celui qui l'est pour plus de deux.

**Dans le jeu (jalon 10).** Un club veut 25 joueurs, dont 3 gardiens, répartis selon les places de son système (§11.6). Chaque joueur y compte au poste
qu'il connaît le mieux parmi ceux de la formation, avec son niveau à ce poste ; celui qui n'en connaît aucun est en trop : il coûte moins cher et
n'est pas prolongé. Changer d'entraîneur change donc les besoins, les statuts et les ventes. *Reporté :* choisir un entraîneur selon l'effectif.

**Dans le jeu (jalon 11) : l'effectif tourne.** Un club fait venir une dizaine de joueurs par an : un peu plus de la moitié sont libres, un quart
achetés, un cinquième prêtés. Un club laisse des places aux recrues quand il prolonge (`newcomers`, voir le jalon 13). Un contrat dure en
moyenne un peu plus de deux ans en première division et un peu plus d'un an ailleurs, dès le monde de départ. Un joueur libre est
jugé sur ce qu'il donne aujourd'hui (le mieux noté a de 22 à 29 ans), un joueur acheté aussi sur ce qu'il deviendra. Un club ne cède pas un joueur
dont il a besoin pour remplir une feuille de match, sauf clause libératoire. **Un joueur que personne n'appelle finit par arrêter** : deux ans après son dernier contrat, six mois
dans ses quatre dernières années de carrière (jalon 15) ; s'il n'a jamais signé, un sur quatre renonce chaque semestre. *Reporté :* un joueur qui va au bout de son contrat pour choisir son club.

**Dans le jeu (jalon 13) : un bon joueur a un club.** Au 5 septembre, une dizaine au plus des 1 000 meilleurs joueurs n'ont pas de club (13 au pire,
mesuré sur dix saisons).

- **Prolonger au mérite.** Un club examine ses fins de contrat du meilleur au moins bon. Il garde toujours ses cinq meilleurs et un onze complet, un
  titulaire s'il vaut le meilleur tiers d'un effectif de son niveau (`spread`), un espoir de 22 ans au plus. Le reste du banc s'arrête à 13 joueurs
  engagés : les douze autres places sont pour les recrues. Tant qu'un joueur n'a pas répondu, sa place et son salaire sont mis de côté.
- **Des durées selon le statut.** Un contrat proche du plus long possible pour un titulaire ou un espoir, la moitié pour les autres.
- **Savoir ce qu'on peut payer.** Le niveau visé tient compte de ce que les cadres coûtent bien plus que les autres. Un club à qui il manque
  plusieurs joueurs garde de quoi payer les suivants ; un club qui a de la place salariale cherche mieux que son niveau habituel.
- **Voir les joueurs libres.** Un club regarde ceux de son pays et d'ailleurs même s'ils sont meilleurs que ce qu'il cherchait : ils ne coûtent
  qu'un salaire. Le niveau d'un joueur compte deux fois plus qu'avant dans la note de besoin.
- **Vendre quand on paie trop.** Dès que ses salaires dépassent son budget, un club propose ses joueurs trop bons ou trop chers pour lui, même avec un
  effectif court : c'est le cas de beaucoup de relégués.

*Reporté :* résiliation négociée, exigences salariales qui suivent le marché année après année.

**Dans le jeu (jalon 14) : un club paie ce que son budget permet.** Au 5 septembre, 2 à 4 % des clubs paient plus de 5 % au-dessus de leur budget de
salaires (6 % au pire, mesuré sur dix ans), et environ un relégué de l'année sur vingt.

- **Prêter en payant une partie du salaire.** Un club qui dépasse son budget prête ses joueurs trop bons ou trop chers pour lui, même ses cadres. Les
  autres clubs les étudient sans compter leur prix ni leur salaire : l'emprunteur paie ce qu'il paierait pour ce niveau, le prêteur le reste.
- **Une augmentation attend.** À plus de six mois de la fin d'un contrat, un club ne prolonge que s'il a de quoi payer le nouveau salaire tout de suite.
- **Vendre avant d'acheter.** Un club qui dépasse peut descendre à 15 joueurs, puis se complète en quelques jours.
- **Des sponsors qui restent un peu.** Un relégué garde au moins 65 % de ses revenus commerciaux la première année (`loyalty_down`).

**Dans le jeu (jalon 5).** Un club sans entraîneur est confié à un adjoint pendant trois à vingt et un jours, puis
choisit parmi une quarantaine de candidats selon cinq notes gardées comme raison : compétence, réputation, pays,
disponibilité, entretien. Un entraîneur renvoyé ne reprend pas de club avant quatre mois, et jamais dans l'année celui
qui l'a renvoyé. L'entraîneur de l'ordinateur reçoit le plus influent des mécontents, réunit l'équipe
quand elle se divise et tient compte de ses promesses en composant son onze.

---

## 19. Performance

Objectifs mesurables, testés en intégration continue :

- une journée de championnat complet (toutes les rencontres, tous les clubs) en moins d'une seconde ;
- un match simulé en moins de 15 ms sans rendu ;
- une saison complète en moins de deux minutes ;
- aucune allocation dans la boucle de match ;
- sauvegarde incrémentale et chargement paresseux des historiques.

Le moteur doit être utilisable **headless**, en ligne de commande, pour les tests et l'équilibrage.

---

## 20. Modding et données

Format, colonnes, fonctions des greffons et adaptateur : `docs/CONTENT-FORMAT.md`.

- Format de données ouvert et documenté : un dossier de textes (TOML et CSV), et le même en un seul fichier compact pour le partager.
- Un contenu est partiel : le générateur invente tout ce qu'il ne dit pas (clubs manquants, villes, stades, joueurs, attributs, contrats).
- Éditeur intégré (l'atelier) pour pays, compétitions, clubs, joueurs, règles et greffons. Il n'ouvre pas ce qu'il ne saurait pas
  réécrire, et n'écrase jamais un fichier changé entre-temps par un autre programme.
- Règles surchargeables clé par clé : une mise à jour du jeu ne casse pas une règle maison.
- API de greffons, versionnée : événements de simulation exposés, écrans additionnels, commentaires dans le fil d'actualités. Un greffon
  lit ce que le manager voit déjà (un joueur d'un autre club n'y est qu'estimé) et ne change jamais le monde ; il est borné en calcul, en données et en temps, et sa faute ne
  coûte que son écran. Ce qui change le jeu passe par les règles.
- Un contenu peut donner une saison entière : effectifs complets, entraîneurs, calendrier, pays d'origine, date avant laquelle personne n'est transféré.
  Un outil de la ligne de commande relève les joueurs et les matchs d'une saison réelle dans des sources libres, et estime les qualités à partir de faits
  (résultats, carrière, sélections, buts). Le jeu ne livre aucune donnée réelle.
- Import de bases externes via un adaptateur documenté : un texte qui dit d'où vient chaque colonne. Les lignes écartées sont dites.
- Tout contenu communautaire est versionné et vérifié avant chargement : toutes les erreurs d'un coup, avec fichier et ligne.
- Une partie n'a pas besoin des contenus de pays et de règles qui l'ont créée ; les greffons viennent des contenus installés.

---

## 21. Multijoueur

Deux modes : asynchrone (plusieurs managers sur une même partie, chacun joue son tour) et
temps réel (marché commun, rencontres simultanées). Le serveur est **autoritaire** : il exécute
le moteur, les clients n'envoient que des intentions.

**Dans le jeu (jalon 8) : l'asynchrone.** L'hôte ouvre sa partie et donne une invitation (`adresse:port/clé`) ; `ofm heberger` fait
de même sans fenêtre, sur une machine allumée en permanence. Chacun donne son nom et prend un club libre.

- **Le tour.** « Continuer » veut dire « j'ai fini, réveillez-moi s'il m'arrive quelque chose ». Les jours passent quand tous l'ont dit et
  s'arrêtent pour celui que quelque chose attend. Une partie solo est la même chose à une seule place. Quand plus personne n'a de club,
  ils s'arrêtent chaque semaine.
- **Les absents.** Quand les autres attendent quelqu'un depuis 24 h (`--delai`), son adjoint dirige et les jours passent sans lui. Il revient dès
  qu'il demande quelque chose. L'hôte peut aussi ne plus l'attendre, ou libérer la place de qui a perdu sa clé.
- **Le marché commun.** L'offre pour le joueur d'un autre humain lui est transmise ; sa réponse arrête les jours de l'acheteur. Un club dirigé
  par un humain n'est pas à prendre.
- **Les matchs.** Un match commencé garde ses deux équipes, quoi que fassent les autres pendant ce temps. Deux humains face à face ne sont
  pas là au même moment : le match se joue sur leurs consignes, les adjoints font les changements, et chacun regarde le film ensuite.
- **Ce qui circule.** L'hôte simule et envoie des écrans ; l'invité envoie des demandes, toutes vérifiées. Il n'a donc jamais le monde :
  rien ne peut diverger, et les tactiques des autres restent chez l'hôte. Pendant son match, le film s'arrête à la prochaine pause : la suite n'est pas envoyée.
- **La sécurité.** TCP, messages chiffrés et authentifiés par la clé de l'invitation (`Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s`) ; sans elle,
  on n'obtient pas un octet. Une clé personnelle rend sa place à chacun. Demandes de 64 Kio et réponses de 16 Mio au plus, 64 connexions,
  32 managers. Qui a l'invitation peut entrer : elle se donne à ceux qui jouent, et « Ne plus partager » l'annule.

L'adresse doit être joignable : réseau local, VPN ou port ouvert, en IPv4. Hôte et invités jouent avec la même version du jeu.
*Reporté :* temps réel et banc à deux, discussion, annuaire de parties, relais par Internet, avertissement quand c'est son tour.

---

## 22. Feuille de route

| Jalon | Contenu | Critère de sortie |
|---|---|---|
| 0 | Modèle de données + générateur de monde fictif | un monde de 500 clubs se charge et se sauvegarde |
| 1a | Saison nationale réaliste : calendrier par nation, championnats, coupe, supercoupe, barrages, résultats simulés grossièrement | une saison se déroule sans intervention |
| 1b | Coupes continentales | sur un monde de 40 nations, trois saisons continentales se déroulent sans intervention : phases de ligue de 36 clubs, chaque engagé a sa raison de qualification, jamais deux matchs d'un club à moins de 3 jours, reproductible |
| 2 | Moteur de match complet + statistiques | un match est reproductible et expliqué |
| 3 | Transferts, contrats, finances | un marché complet se déroule sans incohérence |
| 4 | Entraînement, blessures, progression | un joueur évolue de façon crédible sur 10 saisons |
| 5 | Morale, réunions, médias, board | le joueur peut « perdre le vestiaire » |
| 6 | Interface jouable | une saison complète en interface, sans blocage |
| 7 | Éditeur, modding, import | un contenu communautaire se charge |
| 8 | Multijoueur asynchrone | deux managers terminent une saison |
| 9 | Recruteurs et rapports | un étranger jamais vu est connu à deux niveaux près ; suivi une demi-saison, à un demi-niveau près |
| 10 | Système de jeu et recrutement pour lui | sur deux saisons, une recrue d'été a sa place dans la formation du jour neuf fois sur dix ; une équipe joue sa formation principale dans 60 à 85 % de ses matchs |
| 11 | Arrivées et sauvegarde | sur deux graines, un club fait venir 8 à 12 joueurs par an et ses recrues d'été jouent 16 à 30 % des minutes en première division ; moins de joueurs sans club que sous contrat |
| 12 | Sélections nationales | sur deux graines et quatre ans, chaque compétition a son vainqueur ; tout match tombe dans une fenêtre ou un tournoi ; 8 à 17 matchs par nation et par an (17 pour un finaliste) ; personne ne joue pour son club et sa sélection à la fois |
| 13 | Les bons joueurs ont un club | sur deux graines, chaque 5 septembre de 2027 à 2031, au plus 1 % des 320 et des 1 000 meilleurs joueurs sont sans club, 3 % des 3 000 meilleurs |
| 14 | Des salaires à la mesure du budget | sur deux graines, chaque 5 septembre de 2027 à 2031, au plus 6 % des clubs paient plus de 5 % au-dessus de leur budget de salaires et 1,5 % plus de 25 % ; parmi les relégués de l'année, 12 % et 3 % |
| 15 | Des qualités selon le poste | sur deux graines, à la création et après cinq saisons, à niveau égal, un central a au moins 4 points de tacle et de marquage de plus qu'un attaquant, et un attaquant 4 points de tir de plus qu'un central ; le niveau moyen ne dépend pas du poste ; en match, marquage, passe et bon poste comptent |
| 16 | Une saison réelle | sur un contenu qui donne effectifs, entraîneur, calendrier et pays : chaque match donné se joue à sa date ou est déplacé pour une raison connue, aucun inconnu dans un effectif complet, aucun transfert avant la date dite, chacun a sa nationalité ; à joueurs égaux, aucune formation ne vaut plus de 0,25 but par match |
| 17 | Un pays à deux coupes | sur un pays inventé de cinq divisions (116 clubs) et trois saisons : chaque division joue toutes ses journées entre ses dates, les barrages du bas finissent avant l'élite ; la coupe de la ligue a 32 clubs au tour où entrent les européens, quel que soit leur nombre, et son vainqueur a sa place ou la rend ; la coupe nationale est pleine au troisième tour ; finales au stade national ; les places européennes de la première saison sont celles que disent les faits donnés |
| 18 | Des groupes et des équipes réserves | sur un pays inventé de trois divisions (20, 22 et deux groupes de 20) et huit saisons : tailles constantes, le premier de chaque groupe monte avec les deux vainqueurs d'un barrage croisé ; aucune réserve en coupe ni dans la division de son club ; la coupe a 32 clubs au tour où entrent ceux de la supercoupe, et les plus gros y tirent les plus petits ; même graine, même monde |
| 19 | Des barrages dans les deux sens et une coupe à tableau | sur un pays inventé de trois divisions (20, 20 et trois groupes de 20) et dix saisons : tailles constantes ; le barrage de montée suit son tableau ou n'a pas lieu à quinze points d'écart, celui de maintien à cinq ; vingt-huit clubs jouent la dernière montée de la troisième division, le vainqueur de leur coupe avec eux ; la coupe suit les numéros de la saison passée ; un match d'appui à égalité de points avant tout critère ; clubs d'un même stade jamais ensemble chez eux ; même graine, même monde, reprise comprise |
| 20 | Une coupe à deux chapeaux et des réserves de jeunes | sur un pays inventé de trois divisions (18, 18 et 20) et dix saisons : tailles constantes ; aucune réserve au-dessus de la troisième division, ni plus de trois joueurs trop âgés marché fermé ; chaque tour de coupe suit ses chapeaux et ses terrains ; la supercoupe chez l'adversaire du champion, le week-end du premier tour ; le barrage commence chez le club désigné ; même graine, même monde, reprise comprise |
| 21 | Une division en deux phases et une coupe réservée | sur un pays inventé de trois divisions (18, 18 et 20) et huit saisons : tailles constantes ; chaque poule a ses clubs et ses points de départ ; la première phase finit avant la seconde, la seconde avant le barrage ; montées et barrage viennent de la première poule ; la coupe de la ligue a ses huit clubs et son tableau, les clubs européens entrent au tour des 32, chaque finale a son stade ; même graine, même monde, reprise comprise |

---

## 23. Non-objectifs (pour la v1)

- 3D photoréaliste et animations faciales.
- Licences officielles et données réelles sous contrat.
- Match joué à la manette.
- Une profondeur identique à un jeu commercial sur *tous* les sous-systèmes : mieux vaut cinq
  systèmes excellents que cinquante approximatifs.

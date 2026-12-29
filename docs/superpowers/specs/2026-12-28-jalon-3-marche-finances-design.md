# Jalon 3 : transferts, contrats, finances

Référence : SPEC §8, §9, §18 ; KNOWN-ISSUES #17. Critère de sortie (§22) : « un marché complet se déroule
sans incohérence ». Consigne de l'utilisateur : reproduire le football réel, sans questions de règles ; les
choix faits ici sont donc les miens et sont signalés.

## 1. But et limites

Les clubs gagnent et dépensent de l'argent, engagent, prolongent, prêtent et vendent des joueurs tout seuls,
selon les règles réelles, et chaque décision porte sa raison.

**Dans le jalon** : fenêtres de transfert, joueurs libres, accords à six mois de la fin de contrat, prêts
(sec, option, obligation, salaire partagé), paiement échelonné, pourcentage à la revente, clause de
libération, solidarité, prolongations, promotion des jeunes, arrivée de nouveaux jeunes, retraites, comptes
des clubs par saison, budgets fixés par la direction, primes des compétitions, contrôle financier et
sanctions.

**Reporté** (à noter dans SPEC §8-9) : permis de travail à points, indemnité de formation, bonus
conditionnels et primes individuelles, échange de joueurs, marché du staff (contrats prolongés d'office),
investissements dans le stade et les infrastructures, numéros de maillot. La progression reste au jalon 4 :
jusque-là un jeune garde son niveau, donc le niveau général baisse un peu chaque année.

## 2. Repères réels

| Repère | Valeur | Source |
|---|---|---|
| Fenêtres | deux par saison, 12 et 8 semaines au plus, 16 en tout ; été 2026 : jusqu'au 1er septembre ; hiver : 1er janvier-1er février | RSTP art. 6 |
| Joueur libre | s'engage hors fenêtre si son contrat est déjà fini | RSTP art. 6 |
| Durée d'un contrat | de la fin de la saison à 5 ans, 3 ans pour un mineur | RSTP art. 18 |
| Accord avec un autre club | dans les six derniers mois du contrat | RSTP art. 18 |
| Clubs par saison | 3 au plus, matchs pour 2 | RSTP art. 5 |
| Prêts | un an au plus, 6 donnés et 6 reçus, 3 entre deux clubs ; 21 ans et moins exemptés des 6 | RSTP art. 10 |
| Solidarité | 5 % de l'indemnité aux clubs formateurs, de 12 à 23 ans | RSTP annexe 5 |
| Effectif | 25 joueurs de plus de 21 ans, dont 17 non formés sur place | championnat anglais |
| Transferts payants | 14 % des transferts internationaux (2 843 sur 20 209 en 2022) | FIFA |
| Revenu moyen d'un club | D1 des cinq grands : 120 à 405 M€ ; D2 anglaise 39 M£, D3 11,7, D4 6,6 | Deloitte 2026 |
| Revenu du plus riche | par rapport à la moyenne de sa division : environ 2 fois en Angleterre, 4 en Allemagne, 6 en Espagne, 7 en France (2024/25) ; en Angleterre, au moins 5 fois le plus pauvre (715 M£ contre 138 en 2023/24) | Deloitte (Money League et Annual Review 2026), The Esk |
| Salaires / revenus | 54 à 80 % en D1, 96 % en D2, 94 % en D3, 74 % en D4 | Deloitte 2026 |
| Coût de l'effectif | 70 % des revenus au plus en coupe continentale ; amende selon l'excès | UEFA |

Ces chiffres servent de cibles ; les valeurs de `data/` sont les nôtres.

## 3. Approches

1. **Marché au jour le jour (retenue)** : pendant une fenêtre, chaque club réfléchit tous les quelques jours,
   regarde un nombre borné de candidats, négocie, conclut au plus une affaire. Coût borné, décisions
   explicables, même évaluation pour un futur manager humain.
2. Appariement global en fin de fenêtre : rapide et stable, mais aucune histoire à raconter.
3. Enchères par joueur : fidèle au haut du marché, trop cher pour 6 000 clubs, et 86 % des mouvements réels se
   font sans indemnité.

La réflexion lit le monde du matin et se fait en parallèle ; les affaires s'appliquent ensuite une par une
dans un ordre fixe, en revérifiant tout. Le nombre de fils ne change rien (comme les matchs).

## 4. Modèle de données (format de sauvegarde 7)

- `Contract` gagne `kind` (`Permanent`, `Loan`) et `fee` (indemnité payée). Un transfert **finit** l'ancien
  contrat la veille et en ouvre un autre : l'historique des clubs d'un joueur est la suite de ses contrats.
  Un prêt est un second contrat, qui court en même temps que celui du club propriétaire ; son salaire est la
  part payée par l'emprunteur. `World::squad_at` rend l'effectif présent : prêtés sortis exclus.
- `Clause { contract, kind }` : table creuse. `Release(montant)`, `SellOn { percent, to }`, `Option(montant)`,
  `Obligation(montant)`.
- `Payment { payer, payee, due, amount }` : échéances à venir, effacées une fois payées.
- `Account` : une ligne par club et par saison, avec les budgets fixés par la direction et les montants par
  poste ; la trésorerie n'est stockée nulle part. **Trésorerie = trésorerie d'ouverture + somme des postes**, à l'unité près.
- `Sanction { club, season, on, kind, cause }`.
- `Talk { on, club, person, end }` : refus et accords des 30 derniers jours, avec les raisons
  chiffrées ; mémoire du club, qui n'insiste pas.
- `Role::Retired` : ancien joueur ; ses attributs sont effacés (gain de place).

Index : les contrats croissent en cours de partie, leurs deux index deviennent extensibles.

**Place** : les attributs sont écrits en écart au niveau du joueur, et les lignes de `PSEA` en écart à la
précédente. La marge ainsi gagnée paie les nouvelles tables : le budget reste 50 Mo après dix saisons.

## 5. Économie d'un club

Tout part du **niveau de la division** (formule du générateur : rang de la nation, rang de la division) et de
tables à une valeur par niveau, dans `data/finance.toml`, interpolées en entiers :

- revenu de référence, part des droits de diffusion, de la billetterie, le reste en commercial ;
- affluence, prix moyen du billet, part des salaires, part du fonctionnement.

**Recettes** : droits (50 % égaux, 25 % au classement, 25 % à l'audience) ; commercial selon le rang de
réputation dans la division ; billetterie à chaque match à domicile (affluence bornée par le stade, selon
l'adversaire et l'enjeu) ; primes de coupe et de coupe continentale (entrée, victoire, nul, classement, tour,
part au coefficient) ; ventes ; aide de relégation deux saisons ; apport du propriétaire, plafonné, si la
trésorerie est négative à la clôture.

L'écart entre clubs dépend du niveau de la division (`place_gap`) : dans une grande élite, le premier gagne
environ trois fois la moyenne et cinq à six fois le dernier ; en bas, moins de deux fois le dernier, parce que
deux divisions voisines ont des revenus proches. Les sponsors suivent un club : sauf descente, il garde au moins
90 % de ses revenus commerciaux d'une saison à l'autre (`loyalty`). Sans ces deux règles, le club le plus connu
d'une division perdait jusqu'à neuf dixièmes de ses revenus en montant.

**Dépenses** : salaires au jour près, charges, stade, centre de formation, fonctionnement, achats, agents,
indemnités de rupture, solidarité, intérêts du découvert, amendes.

Versements et paies le dernier jour du mois ; classement, titres et bilan à la clôture de la saison. À
l'ouverture, la direction fixe le budget salarial (revenu prévu × part) et le budget de transferts
(excédent prévu et trésorerie au-delà d'une réserve). Ce qu'un club doit encore sur ses achats, moins ce qu'on
lui doit, est retiré de sa trésorerie : sans rien à lui, pas de budget de transferts. 80 % d'une vente s'ajoute
au budget.

Le propriétaire reprend la moitié de la trésorerie au-delà de 50 % des revenus : sans cette sortie, les clubs
moyens accumulent plus d'un an de revenus en huit saisons.

**Contrôle** (`control` par profil et pour la confédération) : pertes cumulées sur trois saisons (chacune en
permet une part de ses propres revenus, si bien qu'un club relégué garde la marge de sa saison plus haute), et coût de
l'effectif pour les clubs engagés en coupe continentale. Sanctions graduées selon les récidives sur quatre
saisons : avertissement, amende, interdiction de recruter, retrait de points. Exclusion : reportée. Un club
interdit peut encore engager des joueurs sans contrat tant qu'il en a moins de 18 ou n'a pas de gardien.

## 6. Valeur, salaire et accord du joueur

- **Capacité** : moyenne des attributs en dixièmes de niveau. **Valeur** = table par niveau × âge × durée de
  contrat restante, le potentiel comptant pour les jeunes.
- **Salaire proposé** = table par niveau × échelle du club, où l'échelle est le budget salarial divisé par la
  somme de la table sur l'effectif. Un club riche paie donc plus à niveau égal. Au plus un cinquième du budget
  pour un seul joueur : sans cette borne, un jeune devenu très fort prenait 82 % des salaires d'un petit club, et
  dix-sept coéquipiers ne prolongeaient pas.
- **Réponse du joueur** : somme de quatre notes, chacune bornée : salaire, temps de jeu, niveau sportif,
  attaches. Accord si la somme est positive ; sinon la raison du refus est la note la plus basse. Le club
  relève son offre jusqu'à son maximum, en trois tours au plus.
- **Réponse du vendeur** : prix plancher = valeur × importance dans l'effectif × rivalité × besoin d'argent.
  Refus : pas de remplaçant, offre trop basse. Une clause de libération payée ne se refuse pas.

## 7. Les clubs sans manager

Situation : effectif par poste contre la profondeur voulue (25 joueurs), niveau visé d'après le salaire moyen
que le budget permet. Le besoin le plus fort donne le poste et la fourchette de capacité ; un échantillon
borné de candidats (moitié du pays, moitié d'ailleurs) sort d'un index trié par nation, poste et capacité.
Score d'utilité en quatre parts, conservées : **besoin, valeur, finances, calendrier**.

Hors fenêtre, une fois par mois : joueurs libres pour un poste vide, accords pour la saison suivante avec des
joueurs à moins de six mois de la fin de leur contrat. Un club sous 18 joueurs ou sans gardien n'attend pas : tous
les cinq jours et en fin de mois, il cherche parmi les seuls joueurs sans contrat, jusqu'à en avoir assez ; le
premier mois de la saison, il prend son temps. Prolongations étudiées chaque mois dans la dernière
année. Au dernier jour d'une fenêtre, un club au-dessus de la limite rompt le contrat de ses joueurs de trop.

Fin de saison : les jeunes de 19 ans passent professionnels ou partent ; chaque centre de formation se
remplit de joueurs de 15 et 16 ans ; les joueurs âgés sans contrat arrêtent. Un changement de division
applique les clauses usuelles de baisse ou de hausse de salaire.

## 8. Vérifications

- Unitaires : interpolation, valeur, réponses, solidarité, partage des droits, échelle des sanctions.
- Propriétés, sur trois graines du monde standard, trois saisons pour deux d'entre elles et six pour la
  troisième, où des clubs finissent interdits de recruter : un seul contrat définitif à la fois ;
  prêt inclus dans le contrat du propriétaire ; aucune arrivée hors fenêtre sauf joueur libre ; limites
  d'effectif, de prêts et de clubs par saison ; durées légales ; trésorerie égale à la somme des postes ;
  argent des transferts conservé entre les clubs ; budgets respectés ; 18 joueurs et un gardien partout.
- Réalisme : arrivées par club, part des transferts payants, salaires sur revenus, trésorerie médiane.
- Reproductibilité : nombre de fils, rechargement en pleine fenêtre. Budgets : journée, sauvegarde.

## 9. Réglages retenus après mesure

Monde standard, graine 42, dix saisons :

- Un club réfléchit un jour sur cinq ; un sur cinq cherche chaque mois pour la saison suivante.
- Un joueur sans club demande 115 % du salaire habituel, puis dix points de moins par mois, jusqu'à 70 % ;
  la recherche ne le préfère pas d'office, sinon les transferts payants disparaissent.
- Un club garde trois places et 8 % de ses salaires pour ses recrues quand il prolonge ; il ne promeut un jeune
  que jusqu'à 25 joueurs.
- Un club dont les salaires dépassent son budget de 10 % propose ses joueurs les mieux payés.
- Un jeune mûrit en une fois en juin de l'année de ses 19 ans ; sa clause de libération et l'option d'un prêt
  suivent sa valeur. Une obligation d'achat garde son prix, et ne se signe pas avant ses 20 ans. À remplacer par la
  progression du jalon 4, avec un nouveau réglage du volume du marché.

Résultat : 4,1 à 6,9 arrivées par club et par an, dont un sixième payantes ; salaires de 0,66 à 0,90 des
revenus ; trésorerie médiane de 34 à 68 % des revenus ; la dixième saison, 15 sanctions pour pertes sur 500 clubs, dont
deux interdictions de recruter, et 7 pour coût d'effectif.

Sur quatre graines, le champion figure parmi les quatre effectifs les plus forts dans 76 % des cas (à 4 points
près ; 78 % au jalon 2), pour une cible de 70 % au moins. Avant que les entraîneurs cessent de changer leur
défense, c'était 67 %. Deux réglages de la réponse des joueurs n'ont rien changé de mesurable.
La force d'une équipe se mesure le jour où la saison commence : plus tard, les retraités manquent.

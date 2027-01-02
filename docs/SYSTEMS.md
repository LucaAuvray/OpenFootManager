# Inventaire fonctionnel — ce qu'un jeu de gestion de football doit simuler

Ce document répond à une seule question : **de quoi est fait un jeu de ce genre ?**
C'est la carte du territoire, rédigée en intentions de conception, sans code.

> **Note de lecture.** Les volumes sont des ordres de grandeur pour un jeu mûr du genre, pas des
> cibles.

---

## 1. Chiffres qui cadrent l'effort

| Mesure | Ordre de grandeur |
|---|---|
| Composants du moteur de simulation | ~6 200 |
| Entités de données distinctes | ~290 |
| Types d'actualités différentes | ~1 300 |
| Actions déclenchables par le joueur | ~680 |
| Écrans et panneaux d'interface | ~640 |
| Règles métier paramétrées | ~380 |
| Formatages de texte spécialisés | ~316 |
| Filtres de recherche | ~256 |
| Types d'interface côté présentation | ~3 200 |

Conclusion immédiate : un jeu de ce genre n'est pas « un moteur de match + un classement ».
C'est une **pyramide de systèmes administratifs** autour d'un moteur de match. La majorité du
travail est du logiciel de gestion, pas du jeu vidéo.

---

## 2. Découpage par module

| Domaine | Volume | Rôle |
|---|---|---|
| Base de données et entités | ~540 | records, tables, index, historique |
| Compétitions et règlements sportifs | ~295 | formats, classements, qualifications, règles |
| Noyau technique | ~180 | événements, journaux, tâches, sérialisation, mémoire |
| Match et présentation du match | ~140 | simulation, caméra, replay, statistiques |
| Traduction et formatage | ~125 | 19 langues, formatage contextuel |
| Distribution et plateformes | ~118 | boutique, succès, atelier, sauvegarde cloud |
| Application et cycle de vie | ~64 | démarrage, ressources, réglages, correctifs |
| Conseils du staff | ~160 | analyse tactique, recrutement, développement, contrats |
| Chimie de groupe et relations | ~42 | affinités, cohésion, conflits |
| Dates et calendrier | ~50 | calcul de dates, saisons, formats de date |
| Multijoueur | ~24 | salons, réseau, synchronisation |
| Migration et compression | ~23 | compatibilité des sauvegardes, archives |
| Services et télémétrie | ~11 | audit, géolocalisation, statistiques d'usage |

---

## 3. Domaines fonctionnels

Chaque domaine indique : le rôle, les sous-systèmes attendus, et la liste de contrôle minimale.

### 3.1 Personnes et attributs

**Rôle** : représenter joueurs, staff, arbitres, dirigeants, journalistes, agents.

Sous-systèmes : attributs techniques / mentaux / physiques, postes et polyvalence, pied fort,
taille et poids, personnalité, réputation locale et mondiale, potentiel masqué, état de forme,
condition, blessures, suspensions, aptitudes particulières, historique de carrière.

Contrôles : création, duplication, retraite, conversion joueur → staff, changement de nation
sportive, double nationalité, historique par saison et par club.

### 3.2 Clubs et équipes

Sous-systèmes : réputation, finances, infrastructures, couleurs et identité, stade et
propriété, équipes multiples (sénior, réserve, U21, U19, U18), affiliations et clubs parents,
équipes nationales et sélections de jeunes, sections féminines, statut amateur/semi-pro/pro.

Contrôles : création, changement de division, faillite, rachat, déménagement de stade,
changement de nom, fusion, disparition.

### 3.3 Contrats et rémunération

Sous-systèmes : salaire, primes (apparition, but, titre, signature), clauses (libération,
option, obligation), pourcentage à la revente, participation au salaire en prêt, rôle promis,
durée, renouvellement automatique, indemnités de rupture, litiges.

Contrôles : signature, renouvellement, rupture à l'amiable, expiration, clause activée par un
tiers, joueur sans contrat, contrat de courte durée, contrat de trial.

### 3.4 Transferts et prêts

Sous-systèmes : fenêtres de transfert par nation, offres et contre-offres, paiement échelonné,
bonus conditionnels, échange, prêt sec / avec option / avec obligation / avec salaire partagé,
rappels de prêt, joueurs libres, joueurs formés localement, quotas d'étrangers.

Contrôles : ouverture et fermeture des marchés, transferts internationaux, transferts de jeunes,
interdiction de recrutement (sanction), enregistrement des effectifs, numéros de maillot.

### 3.5 Éligibilité, permis et nationalité

Sous-systèmes : permis de travail avec points (sélections, niveau du championnat, salaire),
quotas de joueurs étrangers, exemptions, résidence, naturalisation, joueurs formés au club et
dans la nation, restrictions par âge, restrictions spécifiques à une ligue.

Contrôles : refus de permis, appel, prêt pour contourner un quota, joueur non enregistrable.

> C'est le domaine le plus **paramétrable** : chaque pays peut avoir son régime. Prévoyez un
> moteur de règles déclaratif, pas des conditions codées en dur.

### 3.6 Finances

Sous-systèmes : billetterie, abonnements, droits TV, sponsoring principal et secondaire,
équipementier, merchandising, primes de compétition, ventes de joueurs, subventions, prêts
bancaires, salaires et charges, amortissements, fonctionnement, dette, trésorerie, projections
pluriannuelles, contrôle de gestion (plafond salarial, équilibre, investissement), sanctions.

Contrôles : budget de transfert, budget salarial, masse salariale par joueur, coût réel d'un
transfert, impacts d'une relégation, d'une promotion, d'une qualification européenne.

### 3.7 Compétitions

Sous-systèmes : championnats à plusieurs niveaux, coupes nationales, compétitions continentales,
phases de groupes, barrages, format suisse ou à poules, règles de départage, qualification par
le classement ou par une coupe, coefficients de nation et de club, primes par tour.

Contrôles : génération de calendrier, tirages au sort, têtes de série, reports, terrain neutre,
match unique ou aller-retour, prolongation et tirs au but, forfaits.

### 3.8 Calendrier et rencontres

Sous-systèmes : dates de saison, journées types, coupures internationales, trêves, reprise,
enchaînement des matchs (repos minimal), concurrence entre compétitions, météo saisonnière,
affluence, enjeu du match.

Contrôles : report pour météo ou sécurité, match à rejouer, programmation TV, décalage d'horaire.

### 3.9 Moteur de match

Sous-systèmes : décisions individuelles par tick, duels, passes, tirs, arrêts, fautes, cartons,
hors-jeu, corners, coups francs, penalties, blessures en match, fatigue, changements, consignes,
adaptation tactique de l'IA adverse, arrêt de jeu, temps additionnel.

Contrôles : reproductibilité par graine, statistiques cohérentes avec la trace, notes justifiées,
matchs à 11 contre 10, joueur hors poste, gardien blessé sans remplaçant.

### 3.10 Tactique

Sous-systèmes : formations, rôles par poste, consignes collectives (hauteur, pressing, largeur,
rythme, construction, transitions), consignes individuelles, marquage, coups de pied arrêtés,
consignes par phase (possession, perte de balle), familiarité tactique.

Contrôles : sauvegarde de schémas, comparaison avant match, effet mesurable de chaque consigne.

### 3.11 Entraînement et progression

Sous-systèmes : programmes hebdomadaires, intensité, charge par joueur, charge collective,
récupération, préparation physique, apprentissage de geste technique, changement de poste,
cours de langue, cohésion, risque de blessure lié à la charge, plafond de potentiel.

Contrôles : joueur surutilisé, jeune lancé trop tôt, vétéran préservé, retour de blessure progressif.

### 3.12 Blessures et médical

Sous-systèmes : familles de blessures, gravité, durée estimée et incertitude, rechute, terrain,
hygiène de vie, staff médical, protocole de retour, disponibilité partielle, joueur « fragile ».

### 3.13 Formation, jeunes et générations

Sous-systèmes : académie, recrutement local, réseau international, génération annuelle de jeunes,
profil par nation, âge d'apparition, clubs formateurs, prêt formateur, joueurs formés au club
(quota), évolution des jeunes hors club joueur.

### 3.14 Recrutement et observation

Sous-systèmes : recruteurs et zones, rapports avec fourchette d'incertitude, connaissance d'un
joueur (inconnu → suivi → connu), voyage d'observation, rapports de match, shortlist, comparaison,
filtres multicritères, valeur estimée et marge d'erreur.

### 3.15 Vestiaire, morale et relations

Sous-systèmes : affinités entre joueurs, respect envers l'entraîneur, leaders et influenceurs,
groupes sociaux, cohésion, bonheur par motif (temps de jeu, salaire, ambitions, résultats,
conflit, promesse), demandes de départ, conflits ouverts, soutien public.

Contrôles : réunion d'équipe, entretien individuel, promesse, sanction, mise à l'écart, réintégration.

### 3.16 Médias et supporters

Sous-systèmes : conférences de presse, interviews, rumeurs, déclarations, réactions des
supporters, affluence et ambiance, groupes de supporters, polémiques, boycott.

### 3.17 Conseil d'administration et vision

Sous-systèmes : objectifs sportifs et financiers, enveloppes, vision de jeu, confiance, demandes
du manager (budget, infrastructures, recrutement), ultimatum, changement de propriétaire.

### 3.18 Staff et encadrement

Sous-systèmes : recrutement du staff, attributs et spécialités, organigramme, délégation de
responsabilités, formation et diplômes, licenciement, influence sur les joueurs.

### 3.19 Discipline et arbitrage

Sous-systèmes : fautes, cartons, suspensions, commissions de discipline, appels, amendes,
arbitres avec personnalité et tolérance, erreurs d'arbitrage, VAR selon compétition.

### 3.20 Compétitions internationales et sélections

Sous-systèmes : convocations, fenêtres internationales, sélections de jeunes, tournois
continentaux et mondiaux, capes et buts, fatigue de voyage, blessures en sélection, retraite
internationale.

**Dans le jeu depuis le jalon 12** (SPEC §10.5), sauf les sélections de jeunes, les sélectionneurs et la fatigue de voyage.

### 3.21 Récompenses et records

Sous-systèmes : trophées individuels (meilleur joueur, buteur, gardien), équipes types de la
saison, records (plus jeune, plus âgé, plus de buts), panthéon du club, hall of fame.

### 3.22 Actualités et boîte de réception

**Volume estimé : ~1 300 types distincts.** C'est le plus gros poste du jeu, et le plus
sous-estimé.

Sous-systèmes : chaque événement du monde produit un message typé, priorisé, filtrable et
cliquable. Catégories : transferts, blessures, résultats, compétitions, board, presse, jeunes,
finances, discipline, records, rivalités, rumeurs.

Contrôles : ne jamais noyer le joueur (priorité, regroupement, résumé quotidien), permettre de
retrouver n'importe quel événement passé, éviter la répétition.

### 3.23 Interface et présentation

Sous-systèmes : écrans de liste, fiches détaillées, comparaisons, tableaux triables, graphiques,
tableau tactique, vue de match, notifications, recherche globale, raccourcis clavier.

**Volume estimé : ~640 écrans/panneaux, ~3 200 types de présentation.** Prévoyez une
architecture de **liaison de données** unique : un écran déclare les champs qu'il affiche, le
système fournit les valeurs. Sinon, vous écrirez 640 fois la même glue.

### 3.24 Données, sauvegarde et compatibilité

Sous-systèmes : format de sauvegarde, versionnement, migration entre versions, compression,
sauvegarde cloud, intégrité, export.

### 3.25 Distribution et plateformes

Sous-systèmes : boutique, succès, atelier de contenus, statistiques, sauvegarde distante,
authentification, présence. En open source : à traiter comme des greffons optionnels, jamais
comme des dépendances du moteur.

### 3.26 Multijoueur

Sous-systèmes : salons, création de partie partagée, tours asynchrones, marché commun, chat,
autorité serveur, reconnexion, gestion des absents.

---

## 4. Familles transverses (le vrai coût)

| Famille | Volume | Nature |
|---|---|---|
| Actualités | ~1 300 | un type par événement notable |
| Actions | ~680 | chaque bouton d'interface est une action datée |
| Écrans / panneaux | ~640 | chacun avec ses champs et ses filtres |
| Règles métier | ~380 | paramétrées par compétition ou nation |
| Formats de texte | ~316 | noms, scores, montants, positions, dates |
| Filtres | ~256 | recherche multicritère, sauvegardables |

**Conséquence de conception** : ces quatre familles doivent reposer sur des **mécanismes
génériques** (un registre d'actualités, un registre d'actions, un moteur de filtres, un moteur de
formatage). Si vous les codez une par une, le projet meurt avant la moitié.

---

## 5. Priorisation suggérée

**Indispensable (v1)** : personnes, clubs, contrats, transferts, finances, compétitions,
calendrier, match, tactique, actualités, interface de base, sauvegarde.

**Important (v2)** : entraînement, blessures, progression, morale, board, médias, recrutement.

**Confort (v3)** : récompenses, records, sélections nationales (faites, jalon 12), coupe de la ligue (faite, jalon 17), divisions à groupes et équipes réserves (faites, jalon 18), barrages de maintien et coupes à tableau (faits, jalon 19), coupes à deux chapeaux et réserves de jeunes (faites, jalon 20), divisions en deux phases et coupes réservées (faites, jalon 21), multijoueur (fait, jalon 8), atelier (fait, jalon 7).

**Optionnel (v4)** : vue 3D, commentaires audio, réseaux sociaux fictifs, mode défi.

---

## 6. Le piège à éviter

Un clone échoue presque toujours de la même façon : le moteur de match est correct, mais
l'univers autour est vide. Le joueur s'ennuie à la deuxième saison parce qu'il n'y a ni presse,
ni promesses, ni board, ni rivalités, ni actualités.

Inversement, un jeu dont le match est médiocre mais l'univers est vivant se joue pendant des
centaines d'heures.

**Ordre de priorité réel : univers > interface > match.**

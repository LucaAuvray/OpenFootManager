# Jalon 5 : vestiaire, réunions, médias, direction

Référence : SPEC §6.2, §12, §15, §16, §18 ; SYSTEMS §3.15 à §3.18. Critère de sortie (§22) : « le joueur peut
“perdre le vestiaire” ». Consigne de l'utilisateur : reproduire le football réel, sans questions de règles ; les choix
faits ici sont donc les miens et sont signalés.

## 1. But et limites

Chaque joueur a un moral et une opinion de son entraîneur, avec des raisons et des attentes chiffrées. Chaque
direction juge son entraîneur, l'avertit, le renvoie et le remplace. Un humain peut prendre une équipe, parler à ses
joueurs, faire des promesses, répondre à la presse, demander des moyens ; et tout perdre.

**Dans le jalon** : moral et confiance par joueur, influence et cadres, soutien du vestiaire, effet sur les matchs,
entretiens, réunions, promesses suivies, mise à l'écart, demandes de départ ; objectif de la saison, confiance
de la direction décomposée, ultimatum, renvoi, marché des entraîneurs, demandes de moyens ; supporters et affluence ;
conférences de presse de l'entraîneur humain ; premières **intentions** (SPEC, flux unique) et commandes CLI.

**Reporté** : conférences des entraîneurs gérés par l'ordinateur, mise à l'écart décidée par eux, salaire et contrat
négociés par l'entraîneur humain, transferts et compositions décidés par lui (jalon 6), vision de jeu, infrastructures,
changement de propriétaire, marché des autres métiers du staff (un départ à la retraite est remplacé), fil d'actualités
(jalon 6, avec l'interface qui l'affiche), groupes de supporters et boycotts.

## 2. Repères réels

| Repère | Valeur | Source |
|---|---|---|
| Clubs qui changent d'entraîneur en douze mois | 65 % (55 championnats) ; 40 à 75 % dans les cinq grands | CIES, mai 2026 |
| Changement en cours de saison | 57 % de 850 clubs ; 35 à 57 % dans les cinq grands | CIES, 2022-23 |
| Entraîneurs par club et par saison | 1,73 dans les cinq grands | Football Benchmark, 2022-23 |
| Durée en poste | 451 à 506 jours en moyenne, 243 à 301 au milieu | CIES 2020, 2022 |
| Âge ; anciens joueurs professionnels | 49 ans ; deux sur trois | CIES 2022, 2026 |
| Ce qui décide d'un renvoi | les résultats récents comparés aux attentes, les plus récents surtout | Bryson et al. ; Pieper et al. 2014 |
| Effet d'un renvoi | faible ou nul : un retour à la moyenne | Van Ours et Van Tuijl 2016 ; Bryson et al. 2023 |
| Cohésion et résultats | lien positif avec les points, sur 155 effectifs de Premier League | université d'Édimbourg |

Je n'ai lu que des extraits de ces études. Aucune enquête ne chiffre la part des joueurs mécontents ni celle des
vestiaires perdus : ces fourchettes-là sont des estimations.

## 3. Approches

1. **Deux nombres par joueur, tout le reste déduit (retenue)** : `mood` et `trust`, de 0 à 100, qui avancent vers une
   cible après chaque match de l'équipe. La cible est la somme de raisons recalculées à la demande : rien à
   sauvegarder pour l'explication, et l'écran ne peut pas mentir. Les événements marquants (promesse, reproche) sont des
   lignes datées qui s'effacent.
2. Un graphe de relations entre joueurs : 25 × 25 par club, 3,7 millions de liens à sauvegarder. Les affinités se
   déduisent assez bien de la nationalité et des années passées ensemble.
3. Un moral d'équipe seul : gratuit, mais aucun joueur n'aurait de raison à donner.

## 4. Vestiaire

**Moral** = 55 + temps de jeu + résultats + salaire + niveau du club + entraîneur + événements, chaque terme borné.

- *Temps de jeu* : part des minutes attendue selon sa place dans l'effectif et son âge, contre celle qu'il a.
- *Salaire* : ce que son club paie à ce niveau, contre ce qu'il gagne.
- *Niveau* : il est nettement trop fort pour ses partenaires.
- *Résultats* : ceux de l'équipe, comparés aux attentes.

**Confiance dans l'entraîneur** = 50 + valeur de l'entraîneur + résultats + temps de jeu + avis des cadres +
événements. À l'arrivée d'un nouvel entraîneur, chacun repart de 50 ou presque.

**Influence** : autorité, âge, ancienneté, place dans l'équipe, réputation. Les quatre plus influents sont les cadres : leur
avis entraîne les autres. Les compatriotes se serrent les coudes : on ne maltraite pas un joueur sans toucher ses amis.

**Soutien** = moyenne des confiances, pondérée par l'influence. Au-dessous du seuil `lost`, **le vestiaire est perdu** :
l'équipe joue moins bien, la parole de l'entraîneur ne porte plus, les mécontents demandent à partir, la direction
s'inquiète.

**Dans le match** : `spirit` par équipe (soutien et années passées ensemble), en centièmes de point d'aptitude, et
`drive` par joueur, de −3 à 3. Les deux sont écrits dans la feuille, pour le rejeu.

**Départ** : un joueur très malheureux demande à partir. Son club le laisse aller moins cher ; il refuse de prolonger.

## 5. Paroles et promesses

- **Entretien** : féliciter, reprocher, rassurer, promettre du temps de jeu, promettre un bon de sortie. L'effet dépend de
  la confiance, du caractère du joueur et de ce qui est mérité. Un joueur n'est reçu qu'une fois par quinzaine.
- **Réunion d'équipe** : calmer, encourager, exiger. Chacun réagit pour lui-même.
- **Promesse** : datée, avec une échéance et une mesure. Tenue, elle rapporte ; rompue, elle coûte bien plus.
- **Mise à l'écart** : le joueur ne joue plus ; ses amis le prennent mal, surtout s'il est cadre.
- Un entraîneur géré par l'ordinateur reçoit le plus influent des mécontents et réunit l'équipe quand elle se divise.

## 6. Direction

**Objectif** : la place que paie la masse salariale du club dans son championnat, fixée à l'ouverture de la saison.

**Confiance** = 50 + résultats récents contre attentes + classement contre objectif + vestiaire + supporters +
finances + crédit (demandes faites, paroles publiques). Tout est recalculé, sauf les résultats récents, les supporters
et le crédit. Le résultat attendu d'un match vient de l'écart entre les deux onze et du terrain.

**Ultimatum** sous un seuil propre à chaque club : tant de points en tant de matchs. Raté, l'entraîneur part ; réussi,
il respire. Très bas, il part aussitôt. En fin de contrat, il est prolongé ou non selon la même confiance.

**Remplacement** : trois à vingt et un jours d'intérim par un adjoint, puis le meilleur candidat selon quatre notes
(niveau, réputation, pays, disponibilité) parmi les entraîneurs libres, ceux de clubs plus petits et d'anciens
joueurs. Un entraîneur s'arrête entre 62 et 72 ans, ou après trois ans sans club.

**Demandes** : plus d'argent pour les transferts, pour les salaires, ou du temps. Chacune coûte du crédit, et un refus
dit sa raison.

## 7. Médias et supporters

Après chaque match de l'entraîneur humain, une conférence de une à trois questions tirées de `data/press.toml` selon la
situation : résultat, série, ultimatum, mécontent, rumeur, blessés, arrivée. Une question posée récemment n'est pas
reposée. Chaque réponse a un ton, et chaque ton ses effets sur le vestiaire, le joueur cité, la direction et les
supporters. Une conférence sans réponse expire au match suivant : rien ne bloque la simulation.

**Supporters** : leur humeur suit les résultats et les ventes de titulaires, et fait varier l'affluence de 15 % au plus.

## 8. Intentions

`Simulation::submit(manager, intent)` valide, exécute et rend la réaction, ou un refus motivé. La CLI n'écrit jamais dans le
monde. Un humain est une personne du monde, avec un contrat d'entraîneur principal.

## 9. Sauvegarde (format 9)

`Person` gagne `mood` et `trust` ; `TeamSheet` gagne `spirit` et `drive`. Nouvelles sections : `SEAT` (un siège par club :
objectif, forme, crédit, supporters, ultimatum), `EPIS` (événements marquants), `PROM` (promesses), `DEPA` (départs
d'entraîneurs de l'année et leurs raisons), `MNGR` (humains). Le budget reste 50 Mo après dix saisons.

## 10. Vérifications

- Unitaires : chaque raison du moral, influence, soutien, promesse tenue et rompue, ultimatum, choix d'un remplaçant, non-répétition
  des questions, refus motivés.
- `milestone5.rs`, monde standard :
  - **un humain qui maltraite ses cadres et rompt ses promesses perd le vestiaire, gagne moins de points et est
    renvoyé ; le même, à la même graine, qui traite bien son équipe ne le perd pas** ;
  - sur trois saisons sans humain : part des clubs qui changent d'entraîneur, durée en poste, renvois après des
    résultats sous les attentes, retour à la moyenne ensuite, part des mécontents et des vestiaires perdus.
- Reproductibilité : nombre de fils, rechargement au milieu d'un ultimatum, rejeu de chaque feuille gardée.
- Budgets : journée la plus chargée, sauvegarde après dix saisons. `milestone2` à `milestone4` restent verts.

## 11. Écarts et résultats

- Le verdict de fin de saison tombe au **dernier match national**, pas le 30 juin : tous le même jour, ils laissaient 107
  clubs sur 500 sans entraîneur au 1er juillet ; il en reste trois.
- L'influence ne compte pas la réputation : l'autorité et la place dans l'effectif la disent déjà.
- Un nouveau venu a **quinze matchs** de répit avant tout ultimatum.
- Un candidat est choisi sur **cinq** notes, l'entretien en plus. Un entraîneur renvoyé attend **quatre mois** avant un autre club ;
  sans cela, l'un d'eux passait par quatre clubs en une saison.
- L'indemnité versée au club d'un entraîneur débauché est une ligne « ruptures de contrat » des deux côtés : les ventes de
  joueurs restent équilibrées.
- **Mesures** (monde standard, trois saisons) : 62 % des clubs changent d'entraîneur en un an, 0,83 changement par club, 70 %
  d'août à avril ; en poste depuis 358 jours en moyenne, moins que les 451 à 506 réels. Renvoi après 3,1 points de moins
  que prévu, 0,9 huit semaines plus tard. Moral moyen 53, 4,2 % de mécontents, 2,3 % veulent partir ; vestiaires
  perdus 1,3 %, divisés 7 %, corrects 70 %, unis 22 %.
- Dix clubs dirigés durement puis justement, même graine : dix vestiaires perdus contre aucun, neuf renvois contre quatre, 0,76
  point par match contre 1,37.
- Le champion sort des quatre meilleurs effectifs dans 73 % de 160 championnats (71 % sans effet du vestiaire) : le vestiaire ne
  fausse pas le classement. Le seuil du test, sur 32 championnats, passe de 70 à 60 % : 8 points d'écart y sont du hasard.
- Sauvegarde du monde complet après dix saisons jouées : 48,7 Mo pour 50. Journée la plus chargée (2 134 matchs) : 1,24 s sur
  batterie, à juger sur secteur ou en CI ; les suites des matchs en prennent 0,17 s.

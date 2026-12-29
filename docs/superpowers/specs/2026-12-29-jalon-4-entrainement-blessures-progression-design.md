# Jalon 4 : entraînement, blessures, progression

Référence : SPEC §6.1 à §6.5, §13, §14 ; SYSTEMS §3.11 à §3.13. Critère de sortie (§22) : « un joueur évolue de
façon crédible sur 10 saisons ». Consigne de l'utilisateur : reproduire le football réel, sans questions de
règles ; les choix faits ici sont donc les miens et sont signalés.

## 1. But et limites

Les joueurs grandissent, plafonnent et déclinent ; ils se fatiguent, se blessent et rechutent ; les clubs
s'entraînent selon leur calendrier. Chaque évolution porte sa raison.

**Dans le jalon** : bilan de progression toutes les quatre semaines, potentiel connu à peu près, semaine
d'entraînement par équipe, métiers et compétence du staff, fatigue accumulée, blessures nommées à
l'entraînement et en match, rechutes, reprise progressive, monde généré avec des âges et des marges réalistes,
rejeu exact d'un match après une progression, commande `ofm joueur`.

**Reporté** : programme choisi par un manager humain et entraînement individuel (jalon 6, avec les intentions),
programme de cohésion (jalon 5, avec le vestiaire), apprentissage d'un poste, spécialisation par poste, état du
terrain, marché du staff, sélections nationales.

**Défaut du jalon 3 corrigé ici** : 4 % des ventes portaient sur un joueur arrivé depuis moins de 30 jours. Un
club ne revend plus un joueur arrivé d'ailleurs depuis moins de six mois.

## 2. Repères réels

| Repère | Valeur | Source |
|---|---|---|
| Âge du pic | 25 à 27 ans ; attaquants 25, défenseurs 27 ; centraux et gardiens plus tard, jusqu'à 31 | Dendir 2016 ; Frontiers in Psychology 2019 |
| Après 30 ans | moins de distance, de courses rapides et de sprints ; l'endurance tient mieux | Bundesliga 2012-2015 (Sal de Rellán-Guerra) ; LaLiga |
| Blessures | 8,0 pour 1 000 h : 27,5 en match, 4,1 à l'entraînement ; 2 par joueur et par saison ; la fréquence baisse d'environ 3 % par an depuis | étude UEFA (Ekstrand) |
| Gravité | 16 % de plus de 28 jours ; environ 23 % de 1 à 3 jours, 21 % de 4 à 7, 40 % de 8 à 28 | Ekstrand ; étude à 70 blessures |
| Rechutes | 12 % des blessures ; 24 jours d'absence contre 18 | Ekstrand |
| Blessures musculaires | près de 30 % ; cuisse 17 % à elle seule | Ekstrand ; Biology of Sport 2026 |
| Âge et blessures | risque × 1,44 à 29-30 ans | cohorte de 9 saisons |
| Centre de formation | 10 % des jeunes d'un centre obtiennent un contrat professionnel ; 4 % atteignent l'élite | Dugdale 2021 ; université d'Essex 2024 |

Je n'ai pu lire que des extraits de ces études : les pages elles-mêmes refusent la lecture automatique. Ces
chiffres servent de cibles ; les valeurs de `data/` sont les nôtres.

## 3. Approches

1. **Bilan toutes les quatre semaines, par points entiers (retenue)** : une moyenne attendue par famille
   d'attributs, arrondie au hasard. Aucun état fractionnaire à sauvegarder, un coût borné, une raison
   décomposée. Toujours un lundi, loin des grosses journées de matchs.
2. Petites touches chaque jour : fidèle à la lettre de la SPEC, mais 850 000 joueurs à lire par jour et des
   fractions à sauvegarder. L'œil ne voit pas la différence.
3. Courbe de carrière tirée à la naissance : gratuit, mais ni le temps de jeu ni l'entraînement ne compteraient.

## 4. Progression

**Marge** = potentiel − capacité. Le potentiel est une borne fixe, jamais affichée. À chaque bilan, un joueur
comble une part de sa marge :

`gain = marge × rythme(âge) × temps de jeu × niveau du championnat × encadrement × caractère × fatigue`

- **Rythme** : fort de 16 à 23 ans, presque nul à 28. L'âge compte en mois, décalé par le poste (gardien trois ans
  plus tard, central un an, ailier plus tôt) et par le joueur lui-même (jusqu'à un an et demi).
- **Temps de jeu** : part des minutes jouées par son équipe cette saison ; en début de saison, celle de la précédente
  compte encore. Un jeune qui ne joue pas progresse nettement moins vite (un tiers de moins, mesuré à marge
  égale), et plafonne sous son potentiel parce que le rythme retombe avant qu'il l'atteigne.
- **Fatigue** : un joueur surutilisé progresse moins ; un blessé ne progresse pas.
- **Répartition** : le physique vient d'abord, la technique ensuite, le mental en dernier. Le programme
  d'entraînement déplace ce partage. Dans une famille, le point va au plus faible de deux attributs tirés.
- **Expérience** : le mental gagne encore un peu entre 26 et 33 ans, hors potentiel.
- **Déclin** : le physique baisse dès 29 ans et de plus en plus vite, la technique après 32, le mental après 35.
  L'accélération et la vitesse partent avant l'endurance, la force en dernier.
- **Longue absence** : au-delà de quatre semaines, chaque bilan coûte du physique. Un jeune le regagne, un ancien non.
- **Sans club** : ni encadrement ni matchs, un tiers du rythme.

La réputation suit la capacité, avec du retard.

**Potentiel connu à peu près.** Le marché et les clubs lisent une estimation : le potentiel plus une erreur propre
au joueur, forte à 16 ans, nulle à 24. Des jeunes payés cher déçoivent, d'autres surprennent.

**Caractère** : rythme, sérieux et fragilité viennent de la graine et de l'identifiant du joueur. Rien à sauvegarder.

## 5. Entraînement

Chaque équipe a trois programmes par semaine et une intensité. Un programme a un gain par famille, un coût de
fatigue et des heures. L'entraîneur géré par l'ordinateur suit le calendrier :

| Semaine | Programmes | Intensité |
|---|---|---|
| Trêve d'intersaison | repos | faible |
| Préparation, trêve d'hiver | physique, physique, technique | forte |
| Sans match | physique, technique, tactique | forte |
| Un match | physique, technique, tactique | normale |
| Deux matchs | récupération, technique, tactique | normale |
| Trois matchs | récupération, récupération, tactique | faible |

La semaine se déduit du calendrier : rien à sauvegarder. Les valeurs sont dans `data/development.toml`.

**Staff** : les quatre membres d'un club deviennent entraîneur principal, préparateur physique, entraîneur des
jeunes et médecin, avec une compétence de 1 à 20 autour du niveau du club. L'entraîneur agit sur la technique et
le mental, le préparateur sur le physique, l'entraîneur des jeunes sur le centre de formation, le médecin et le
préparateur sur le risque de blessure.

## 6. Fatigue et blessures

**Fatigue accumulée** (`load`) : matchs joués récemment, qui s'effacent en trois semaines environ. Un match par
semaine donne 3,5 ; deux par semaine, 6,5. Au-delà de 4,5, l'énergie ne revient plus tout à fait, le risque monte et
la progression baisse. L'entraîneur, qui choisit selon l'énergie, fait donc tourner son effectif.

**Risque** = fragilité × âge × fatigue × rechute × staff. Il est écrit dans la feuille de match, pour le rejeu.

**Où** : en match, sur un choc ou une faute, ou sans contact, plus souvent quand l'énergie baisse. À l'entraînement,
chaque jour, selon les heures et l'intensité de la semaine. Une équipe ne s'entraîne pas un jour de match.

**Quoi** : une liste de blessures nommées remplace les gravités du jalon 2, en trois familles : choc, musculaire,
usure (à l'entraînement seulement). Chacune a une fréquence et une durée ; les longues sont rares.

**Rechute** : pendant les 60 jours qui suivent un retour, le risque monte, et près d'une nouvelle blessure sur
trois est la même, un tiers plus longue.

**Reprise** : après plus de quatre semaines d'absence, l'énergie est bridée quatre semaines, ou jusqu'au premier
match. La date de retour affichée est une estimation, de plus en plus juste.

**Marché** : un joueur absent plus d'un mois rate la visite médicale. Un joueur absent plus de deux mois ne
compte plus dans les besoins de son club, qui lui cherche un remplaçant.

## 7. Monde généré

Le monde du jalon 3 avait autant de joueurs de 17 que de 35 ans, tous au même niveau et avec la même marge. Le
générateur tire maintenant l'âge selon une pyramide réaliste, retire un peu de niveau aux plus jeunes, donne une
marge qui fond avec l'âge et décale les familles : plus de physique à 20 ans, plus de mental à 32. Un centre de
formation compte des joueurs d'autant plus forts qu'ils sont âgés. Le saut unique de 19 ans disparaît.

L'écart de niveau entre clubs d'un même championnat passe de 1,2 à 1,6 niveau : avec 1,2, le champion n'était
parmi les quatre plus forts que 72 fois sur 100, contre 80 avec 1,6 (240 championnats).

**Sortie du centre** : le club garde un jeune s'il le croit capable de dépasser son niveau d'un point pour une place à
pourvoir, de deux pour une place de plus. S'il a moins de 18 joueurs, il garde tout le monde.
**Prolongations** : jusqu'à 34 ans au lieu de 32, puisqu'un joueur ne vieillit plus d'un coup.

## 8. Sauvegarde (format 8)

- `Person` gagne `load`, `ailment` et `skill` ; `Role::Staff` porte le métier.
- `MatchSheet` gagne le risque et le point faible de chaque joueur.
- `Change { on, person, attr, by }` : changements d'attributs des joueurs présents sur une feuille encore gardée.
  Le rejeu les défait pour retrouver les joueurs du jour du match. Effacés avec les feuilles.
- `RULE` porte les règles de développement.

**Place** : la réputation d'un joueur ne porte plus de bruit au point près (environ 0,7 Mo de moins dans le monde
complet), le potentiel s'écrit en écart au niveau, et les dates d'une blessure ou d'un match trop vieux pour compter
sont remises à zéro. À la clôture, les lignes de saison des joueurs sont rangées par équipe puis par joueur. Le budget
reste 50 Mo après dix saisons : 47,2 mesurés sur dix vraies saisons du monde complet.

## 9. Vérifications

- Unitaires : âge, rythme, arrondi, déclin, estimation du potentiel, choix de la semaine, fatigue, risque, rechute.
- `milestone4.rs`, monde standard, dix saisons :
  - le niveau moyen des effectifs ne dérive pas ;
  - une cohorte monte jusqu'à 23-24 ans, plafonne, puis baisse après 30 ans ; le pic des attaquants vient avant celui
    des défenseurs, celui des gardiens en dernier ;
  - aucun joueur ne gagne ou ne perd plus de deux niveaux et demi en un an ;
  - à âge et marge comparables, ceux qui jouent progressent plus que ceux qui ne jouent pas ;
  - blessures par joueur, part de l'entraînement, gravités, rechutes et absents dans les fourchettes réelles ;
  - âge moyen des joueurs alignés entre 25 et 28 ans.
- Reproductibilité : nombre de fils, rechargement au milieu d'une semaine, rejeu de chaque feuille gardée après un
  bilan.
- Budgets : journée de bilan, journée la plus chargée, sauvegarde après dix saisons.
- Marché : le test du jalon 3 doit rester vert, ses courbes de valeur et son volume sont à recalibrer.

## 10. Mesuré

`milestone4`, monde standard, graine 42, dix saisons :

| Mesure | Dans le jeu | Réel |
|---|---|---|
| Évolution en un an (dixièmes de niveau) | +7,8 à 17 ans, +3,7 à 20, +1,5 à 23, 0 à 28, −1,0 à 30, −5,3 à 35 | |
| Âge du pic | attaque 27, défense 28, gardiens 31 | 25 ; 27 ; jusqu'à 31 |
| Marge comblée en un an, de 17 à 20 ans | 19 % en jouant, 12 % sur le banc | |
| De 17-18 à 27-28 ans (dixièmes de niveau) | +12 pour un joueur sur dix, +23 au milieu, +35 pour un sur dix | |
| Blessures pour 1 000 h de match | 27,9 | 27,5 |
| Blessures par joueur et par saison | 1,6 | 2,0 |
| Part de l'entraînement | 69 % | 43 %, déduit des taux |
| Plus de 28 jours | 17 % | 16 % |
| Rechutes | 10 % | 12 % |
| Âge moyen des joueurs alignés | 25,8 ans | |

Le niveau moyen des effectifs passe de 13,5 à 14,1 en six saisons, puis ne bouge plus.

**Écarts connus.** Le pic de l'attaque vient environ deux ans trop tard. L'entraînement pèse trop dans les blessures : les
taux de l'étude UEFA supposent environ 2 500 minutes de match par joueur et par saison, les nôtres en jouent 1 100. Les
centres de formation s'entraînent sans blessure. Le niveau d'un joueur, saison par saison, n'est pas gardé.

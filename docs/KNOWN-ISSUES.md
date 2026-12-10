# Défauts connus du genre, et choix de conception qui les corrigent

Ce document liste les problèmes structurels observés chez un jeu de gestion de football mûr,
et la décision de conception à prendre **dès le premier jour** pour ne pas les hériter.

> Deux natures d'information sont distinguées :
> **[OBS]** fait constaté sur un jeu mûr du genre ;
> **[INF]** déduction ou retour de communauté, à vérifier par mesure.

---

## 0. Le problème racine

**[OBS]** Un jeu mûr du genre empile trois générations techniques : un moteur de simulation en
C++ ancien, une couche de présentation en C# contemporaine, et un moteur graphique tiers. Les
trois communiquent par une frontière de marshalling très large.

**[INF]** Cette frontière est la cause de la majorité des lenteurs d'interface, des données
affichées périmées, et de la difficulté à corriger un bug qui traverse trois langages.

**Décision** : un seul langage pour la simulation et la logique, une seule représentation des
données, et une frontière explicite mais **étroite** entre moteur et interface.

---

## 1. Tableau des défauts et correctifs

| # | Défaut | Cause | Correctif de conception | Gain attendu |
|---|---|---|---|---|
| 1 | Lenteur de navigation entre écrans | chaque écran reconstruit ses données depuis le moteur | instantanés immuables + liaison incrémentale + listes virtualisées | navigation < 16 ms |
| 2 | Données affichées périmées | le moteur et l'interface ont chacun une copie | une seule source de vérité, l'interface lit un instantané horodaté | zéro incohérence |
| 3 | Chargement long au démarrage | des centaines de Mo de données chargées d'un bloc | chargement paresseux par nation / compétition, mémoire mappée | démarrage < 5 s |
| 4 | Sauvegardes énormes et cassantes | format monolithique, migration par version | sauvegarde sectionnée, versionnée, compressée, à somme de contrôle | < 50 Mo, migration testée |
| 5 | Simulation d'une journée trop lente | parcours complet des entités chaque jour | agenda d'échéances (file de priorité) au lieu du balayage | journée < 1 s |
| 6 | Match non reproductible | aléatoire global partagé | générateur par sous-système, graine stockée, replay depuis les entrées | bug reproductible en 1 commande |
| 7 | Match limité à un cœur | moteur couplé à l'affichage | moteur headless, lots de rencontres en parallèle | ×8 sur une journée |
| 8 | Hiérarchie de règles rigide | une règle = une classe, par compétition | moteur de règles déclaratif (données + surcharges) | nouvelle ligue sans recompiler |
| 9 | Foisonnement d'objets d'actualité | un type d'objet par événement | gabarits de données + instance compacte | mémoire ÷5, sauvegarde ÷3 |
| 10 | Interface couplée aux actions | une action = un gestionnaire d'écran | registre de commandes, action = données + exécuteur | ajout d'action sans toucher l'UI |
| 11 | Formatage de texte éparpillé | des centaines de formateurs spécialisés | un service de formatage localisé unique | cohérence, moins de code |
| 12 | Filtres réimplémentés partout | chaque écran a son filtre | moteur de filtres commun, sérialisable | filtres partageables |
| 13 | Recherche lente sur grosse base | parcours linéaire des joueurs | index par attribut et par poste, recherche paginée | < 100 ms sur 500k |
| 14 | Mondes non déterministes entre machines | dépendances à l'ordre d'itération | ordre stable partout (identifiants triés) | multijoueur et tests fiables |
| 15 | Dépendance à une plateforme | boutique et succès dans le cœur | greffons optionnels (boutique, succès, atelier) | portage libre |
| 16 | Rendu 3D obligatoire | présentation couplée au moteur | rendu = consommateur de la trace, 2D suffisant | jouable sur portable |
| 17 | IA de recrutement opaque | score unique non expliqué | score d'utilité décomposé (besoin, valeur, finances, timing) | décisions lisibles |
| 18 | Messages noyés | tout a la même priorité | priorité, regroupement, résumé quotidien | joueur non submergé |
| 19 | Cout de migration technique | refonte de moteur après 30 ans (un opus annulé) | modules indépendants + tests dès le jour 1 | refonte locale, jamais globale |
| 20 | Modding impossible | pas d'API stable | API de greffons versionnée + format ouvert | communauté |

---

## 2. Les cinq décisions qui comptent le plus

### 2.1 Une seule représentation des données

**[OBS]** Une architecture classique du genre possède, pour une même entité, une version « interne » et une version
« externe » (proxy) destinée à la présentation. C'est un double modèle, donc deux sources de bugs.

**À faire** : une structure canonique par entité, et des **vues** en lecture seule (slices,
filtres, projections). Jamais de duplication de structures.

### 2.2 L'interface lit un instantané, elle ne possède rien

L'interface ne doit jamais modifier directement le monde. Elle envoie des **intentions**
(« propose ce contrat »), le moteur valide, exécute et publie un nouvel instantané. C'est le seul
moyen d'avoir du multijoueur et du replay gratuitement.

### 2.3 Le temps est une file d'échéances

**[OBS]** Un monde mature contient des dizaines de milliers d'entités ayant chacune une échéance
(fin de contrat, retour de blessure, fin de suspension, ouverture du marché).

**À faire** : une file de priorité unique par jour, alimentée à chaque changement d'état. Le coût
d'un jour devient proportionnel au nombre d'événements, pas au nombre d'entités.

### 2.4 Les règles sont des données

**[OBS]** Dans une architecture classique, des centaines de règles sont matérialisées en classes, avec des variantes par
compétition. Ajouter un championnat exotique demande de toucher au code.

**À faire** : un format de règles déclaratif (conditions, effets, priorités) chargé au démarrage,
avec héritage nation → compétition → phase. Toute règle doit être lisible dans un fichier.

### 2.5 La simulation est un service sans interface

Le moteur doit tourner en ligne de commande : `simuler --graine 42 --jours 365`. C'est ce qui
permet l'équilibrage automatique (10 000 saisons la nuit), les tests de régression et le
multijoueur. Si le moteur a besoin de l'interface pour tourner, le projet est déjà mort.

---

## 3. Objectifs mesurables (à mettre en intégration continue)

| Métrique | Cible |
|---|---|
| Démarrage à froid (monde standard) | < 5 s |
| Chargement d'une sauvegarde | < 2 s |
| Journée complète (toutes rencontres) | < 1 s |
| Match headless | < 15 ms |
| Saison complète (1 nation, 3 divisions) | < 2 min |
| Sauvegarde | < 50 Mo, < 2 s |
| Recherche joueur sur 500 000 | < 100 ms |
| Changement d'écran | < 16 ms |
| Mémoire, monde complet | < 3 Go |
| Allocations dans la boucle de match | 0 |

Un test de performance qui échoue doit **casser la compilation**, pas produire un avertissement.

---

## 4. Pièges de conception à éviter

1. **Modéliser le match en premier.** C'est le plus amusant et le moins rentable. L'univers
   (actualités, contrats, presse, board) fait 80 % du plaisir ressenti.
2. **Multiplier les types d'objets.** Un type par événement = 1 300 types. Utilisez des gabarits.
3. **Copier les valeurs d'un jeu existant.** Les tables de constantes sont la partie la plus
   facile à accuser de copie, et la moins utile : vos valeurs doivent être les vôtres, calibrées
   par simulation de masse.
4. **Tout vouloir en v1.** Cinq systèmes excellents battent cinquante approximatifs.
5. **Négliger la sauvegarde.** Un jeu de gestion, c'est 200 heures sur une partie : la moindre
   corruption détruit la confiance pour toujours.
6. **Oublier le modding jusqu'à la fin.** Rétrofiter une API de greffons dans un moteur fermé
   coûte plus cher que de la prévoir dès le premier module.

---

## 5. Ce que la communauté attend (et qui manque ailleurs)

- Vitesse : une saison ne doit pas prendre une soirée.
- Transparence : « pourquoi ce joueur refuse mon offre ? » avec une réponse chiffrée.
- Stabilité : pas de sauvegarde cassée après une mise à jour.
- Moddable : ajouter une ligue fictive, un pays, une règle maison.
- Multijoueur asynchrone : la killer feature des jeux de gestion modernes.
- Pas de DRM, pas de connexion obligatoire.

---

## 6. Risques du projet

| Risque | Parade |
|---|---|
| Ampleur (des centaines de systèmes) | jalons stricts, non-objectifs explicites |
| Équilibrage | simulation de masse automatisée dès le jalon 2 |
| Données sous licence | données fictives par défaut, import communautaire |
| Dérive « copie » | charte clean-room, revue de code, aucun identifiant repris |
| Essoufflement de l'équipe | modules indépendants, contributions atomiques, doc d'architecture |

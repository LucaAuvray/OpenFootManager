# Jalon 6 : interface jouable — conception

Critère de sortie (SPEC §22) : **une saison complète en interface, sans blocage**.

## 1. Ce que le joueur doit pouvoir faire

Créer une partie, choisir un club, puis pendant toute une saison : composer son équipe, régler sa tactique et ses
entraînements, acheter, vendre, prêter, prolonger, parler à ses joueurs, répondre à la presse et à la direction, lire
les actualités, voir ses matchs. Ne rien faire doit aussi marcher : son staff s'occupe de ce qu'il ne décide pas.

Au jalon 5, un humain sait parler, réunir, écarter, répondre, demander et démissionner. Il ne sait ni composer, ni
entraîner, ni recruter : l'ordinateur le fait à sa place. Ce jalon ajoute donc des **intentions** au moteur en plus des écrans.

## 2. Approches pour l'outil d'interface

| Outil | Pour | Contre |
|---|---|---|
| **egui 0.38** (retenu) | MIT/Apache ; pur Rust ; `egui_kittest` clique dans l'interface sans fenêtre et vérifie que chaque bouton a un nom lisible par un lecteur d'écran ; tables virtualisées | l'aspect par défaut est austère : thème à écrire |
| iced 0.14 | MIT ; `iced_test` ; architecture à messages | chaque écran demande ses messages et ses types : 640 écrans, 640 fois la même colle (SYSTEMS §3.23) |
| Slint 1.19 | bel aspect, langage déclaratif | GPL-3.0 **seulement** (le projet est « ou ultérieure ») ; second langage |
| Tauri, Dioxus | le plus libre pour l'aspect | navigateur embarqué, JavaScript ou équivalent, tout passe par une sérialisation |

Le choix engage peu : les écrans ne dépendent pas d'egui (§3). Seul `ofm-app` serait à réécrire.

## 3. Architecture

```
ofm-sim    + intentions : composer, entraîner, recruter, vendre, prolonger, diriger en match ; actualités
ofm-view   nouveau, sans graphisme : textes (venus de la CLI) et écrans décrits en données
ofm-app    nouveau, egui : fenêtre, thème, dessin générique des écrans, fil de simulation
ofm-cli    garde ses commandes, prend ses textes dans ofm-view
```

- **Le fil de simulation possède seul le monde.** L'interface lui envoie des demandes (`Order` : avancer, intention, écran
  à voir, enregistrer) et reçoit des vues immuables datées. Elle ne touche jamais au monde. C'est ce que fera un client multijoueur.
- **Un écran est une donnée.** `ofm_view::view(world, manager, &Screen) -> View` ; une `View` est une liste de blocs :
  table, faits, barres, texte, boutons, formulaire, terrain, film du match. `ofm-app` sait dessiner chaque bloc une fois
  pour toutes. Ajouter un écran = écrire une fonction pure, testée sans fenêtre.
- **Une cellule porte tout** : texte, clé de tri, ton (bon, mauvais, neutre), lien vers un autre écran, explication au survol.
  C'est ce qui rend « tout chiffre cliquable jusqu'à son calcul ».
- **Une action est une donnée** : libellé + intention + raison si elle est impossible. Un seul exécuteur.
- Pendant qu'un jour se calcule, l'interface continue d'afficher la dernière vue ; les demandes d'écran passent entre deux jours.

## 4. Intentions nouvelles

**Équipe.** `Plan` : formation, consignes, onze joueurs placés ou laissés au choix de l'adjoint, remplaçants souhaités. Un joueur
absent, suspendu ou écarté est remplacé par l'adjoint, et l'écran le dit avant le match. Sans plan, l'adjoint fait tout.

**Entraînement.** Le manager change les trois programmes et l'intensité de chaque semaine type. Un changement vaut à partir
du lundi suivant ; les semaines passées gardent ce qui a été fait, sinon il suffirait de changer la veille du bilan.
Un travail individuel par joueur (une famille d'attributs) augmente un peu cette famille et réduit un peu les autres.

**Recrutement.** Le manager décide, ou laisse le directeur sportif s'en charger (réglage `recruteur`).
- *Acheter, emprunter, signer un joueur libre, signer pour la saison suivante* : une offre dit l'indemnité, le salaire et la durée.
  Le club vendeur répond d'abord (prix demandé, un peu au-dessus de ce qu'il acceptera), puis le joueur, avec ses raisons chiffrées
  (celles du jalon 3). Au troisième refus, la discussion est close pour un temps.
- *Vendre* : un club de l'ordinateur qui veut un joueur du manager dépose une offre valable quelques jours. Sans réponse, elle
  expire : rien ne bloque. Une clause libératoire se paie sans demander l'avis de personne, comme en réalité.
- *Mettre sur la liste* (vente à un prix, ou prêt), *prolonger*, *rompre un contrat*.
- Tout passe par les vérifications du jalon 3, qui disent maintenant **laquelle** échoue.
- Restent automatiques : compléter un effectif trop court pour une feuille de match, respecter les limites d'inscription le dernier jour.

**En match.** Un match est une fonction de ses entrées. On y ajoute les **décisions prises pendant le match** : à telle seconde, tel
changement ou telles consignes. Le match du manager est d'abord joué « à blanc » à partir du monde du matin et montré ; s'il
change quelque chose à la 60e, on rejoue avec cette décision : la première heure est identique, la suite non. Au coup de
sifflet final, la journée se joue avec les mêmes entrées, donc le même match.

## 5. Actualités

Dérivées des tables existantes (résultats, mercato, blessures, suspensions, départs d'entraîneurs, promesses, direction, conférences,
offres). Une seule chose s'ajoute à la sauvegarde : les blessures récentes de l'équipe, que rien d'autre ne garde. Une actualité = date, sujet, personnes et clubs concernés ; les gabarits de texte, la priorité
et la catégorie sont dans `data/news.toml`, avec variantes. Le fil regroupe ce qui se ressemble et met en tête ce qui concerne le club.
Les sujets marqués `stops` arrêtent « Continuer » : jour de match, offre reçue, conférence, ultimatum, blessure longue.

## 6. Écrans

Actualités · Effectif · Joueur · Tactique · Match (avant, direct, résumé, film 2D) · Calendrier · Transferts (recherche, offres, liste) ·
Finances · Compétitions · Club · Entraînement · Staff et académie · Vestiaire et réunions · Presse · Direction.
Les douze de SPEC §17 y sont. Barre du haut : date, club, prochain match, « Continuer » (touche Espace) ; retour et suivant ; recherche.

Aspect : le nôtre. Fond sombre neutre, une couleur d'accent, chiffres alignés à droite, terrain dessiné par traits. Aucune icône ni
disposition reprise d'un jeu. Textes en français.

## 7. Partie et sauvegarde

Écran d'accueil : reprendre, nouvelle partie (taille, graine, nom, club), charger. Dossier par défaut : données de l'utilisateur
(`%APPDATA%\OpenFootManager` ou `~/.local/share/openfootmanager`). Enregistrement automatique le premier du mois et en quittant, écrit à côté puis
renommé : une coupure ne casse jamais la partie. Format 10 : l'enregistrement du manager grossit, et une section garde
les décisions prises pendant ses matchs récents.

## 8. Mesures et tests

- `milestone6` (`ofm-app`) : l'interface réelle, sans fenêtre ; le test **clique** : nouvelle partie, club, puis « Continuer » jusqu'à la fin de la
  saison, en ouvrant chaque écran, en composant, en répondant à la presse et à une offre, en recrutant. Aucune attente sans réponse,
  aucun écran vide, monde valide, sauvegarde relue identique.
- Même partie, mêmes intentions ⇒ même monde ; un match montré en direct est celui qui compte.
- Budgets : chaque écran construit en moins de 16 ms, recherche de joueurs en moins de 100 ms, sur le monde complet.
- Sans humain, les empreintes du jalon 5 ne changent pas (au numéro de format près).

## 9. Hors du jalon

Sons, 3D, langues autres que le français, thèmes au choix, éditeur (jalon 7), plusieurs humains sur la même machine (jalon 8),
causerie d'avant-match, échanges de joueurs, vision de la direction.

## 10. Écarts et résultats

**Critère.** `ofm-app/tests/milestone6.rs` joue une saison dans la fenêtre, au clic : joueur libre recruté, équipe figée puis rendue à
l'adjoint, presse, offres reçues, matchs menés du banc, renvoi, nouveau club, démission. Monde valide, partie relue identique.

**Ce que les tests de fin de jalon ont trouvé** (corrigé) :
- l'écran des compétitions plantait entre le tirage de la phase de ligue et sa première journée ; depuis, `ofm-view/tests/season.rs`
  ouvre tous les écrans chaque jour d'une saison à 40 nations (14 000 écrans) ;
- cet écran prenait 45 ms sur le monde complet, il en prend 0,5 ;
- un manager sans club n'apprenait pas les postes vacants : les jours s'arrêtent quand un club de son pays en a un pour lui ;
- un acheteur sans argent au moment du « oui » donnait un refus incompréhensible : il retire son offre.

**Mesures** (monde complet) : écran le plus lent 7,3 ms (match en direct, joué deux fois), recherche la plus lente 27 ms.
Sans humain, une saison donne les mêmes résultats qu'au jalon 5, ligne à ligne ; la sauvegarde pèse autant. La journée la
plus chargée n'a pas pu être jugée en local (machine occupée) : 1,24 à 1,28 s, contre 1,20 à 1,25 s pour le jalon 5 dans les
mêmes conditions ; la CI tranche.

**Choix faits en route :**
- les attributs de tous les joueurs sont visibles : l'observation n'existe pas encore (SPEC §14) ;
- le premier club est au choix ; ensuite, un club sans entraîneur dont la réputation ne dépasse pas la sienne de plus d'un quart.
  Cette règle est dans l'écran, pas dans le moteur ;
- l'option d'achat d'un prêt n'est levée que si le manager le demande, et on ne lui impose jamais d'obligation d'achat ;
- le club renouvelle seul son staff et ses jeunes de moins de 19 ans ;
- le fil se limite au pays du club et aux coupes continentales, deux nouvelles d'un même sujet par jour au plus sur les autres clubs ;
- en match : consignes et changements seulement. Pas de changement de formation ni de poste, et un changement demandé ne s'annule pas ;
- du coup d'envoi au coup de sifflet, rien d'autre n'est possible : sinon le match montré ne serait plus celui qui compte.

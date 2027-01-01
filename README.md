# OpenFootManager

**Jeu de gestion de football libre, rapide et moddable, écrit en Rust.**
*Open-source football management game written in Rust. [English summary below](#english-summary).*

> 🚧 **Jouable, pas encore fini.** Une saison complète se joue dans une fenêtre (jalons 0 à 16) : composer, entraîner, envoyer ses recruteurs, recruter,
> mener ses matchs, parler à ses joueurs, à la presse et à la direction, ajouter ses propres pays, clubs, joueurs et règles, et
> partager une partie entre plusieurs managers. Aucune version publiée : il faut compiler, et une partie peut ne plus s'ouvrir après une mise à jour.

```sh
cargo run --release -p ofm-app
```

## Pourquoi

Les jeux de gestion de football ont une communauté fidèle et des défauts connus : une saison qui
prend une soirée, des écrans qui rament, des sauvegardes cassées après une mise à jour, des
décisions qu'on ne comprend pas.

OpenFootManager part de zéro, sans trente ans d'héritage technique, avec quatre promesses :

- **Rapide** : une journée de championnat complète simulée en moins d'une seconde, un match en
  moins de 15 ms.
- **Transparent** : chaque refus, chaque note, chaque qualification s'explique par une raison
  chiffrée. « Pourquoi ce joueur refuse mon offre ? » a toujours une réponse.
- **Moddable** : ligues, pays et règles décrits en données ouvertes, éditeur intégré, API de
  greffons. Ajouter une ligue ne demande pas de recompiler.
- **Libre** : code sous GPL, pas de DRM, pas de connexion obligatoire.

## Principes

1. **La simulation ne dépend pas de l'affichage.** Le moteur tourne sans interface, en ligne de
   commande, et donne le même résultat à partir de la même graine. Un bug se reproduit en une
   commande.
2. **Le joueur comprend ce qui se passe.** Tout chiffre affiché est cliquable jusqu'à son calcul.
3. **Le contenu appartient à la communauté.** Formats ouverts, monde fictif par défaut, outils
   d'import.

Un match est simulé une seule fois et produit une trace d'événements : la vue texte, la vue 2D et
la vue 3D (optionnelle) ne font que la rejouer. Le jeu est entièrement jouable sans 3D, y compris
sur un petit portable.

## Objectifs de performance

Mesurés en intégration continue : un objectif manqué fait échouer le build.

| Mesure | Cible |
|---|---|
| Match simulé (sans rendu) | < 15 ms |
| Journée complète, tous les clubs | < 1 s |
| Saison complète (1 nation, 3 divisions) | < 2 min |
| Chargement d'une sauvegarde | < 2 s |
| Recherche parmi 500 000 joueurs | < 100 ms |
| Changement d'écran | < 16 ms |

## Feuille de route

| Jalon | Contenu | Critère de sortie |
|---|---|---|
| 0 | Modèle de données + générateur de monde fictif | un monde de 500 clubs se charge et se sauvegarde |
| 1 | Calendrier, compétitions, résultats simulés grossièrement | une saison se déroule sans intervention |
| 2 | Moteur de match complet + statistiques | un match est reproductible et expliqué |
| 3 | Transferts, contrats, finances | un marché complet se déroule sans incohérence |
| 4 | Entraînement, blessures, progression | un joueur évolue de façon crédible sur 10 saisons |
| 5 | Morale, réunions, médias, board | on peut « perdre le vestiaire » |
| 6 | Interface jouable | une saison complète en interface, sans blocage |
| 7 | Éditeur, modding, import | un contenu communautaire se charge |
| 8 | Multijoueur asynchrone | deux managers terminent une saison |
| 9 | Recruteurs et rapports | un étranger jamais vu est connu à deux niveaux près, suivi une demi-saison à un demi-niveau près |
| 10 | Système de jeu et recrutement pour lui | une recrue d'été a sa place dans la formation du jour neuf fois sur dix |
| 11 | Arrivées et sauvegarde | un club fait venir 8 à 12 joueurs par an, et ils jouent |
| 12 | Sélections nationales | quatre ans de qualifications et de tournois se déroulent sans intervention |
| 13 | Les bons joueurs ont un club | après le marché d'été, 1 % au plus des 1 000 meilleurs joueurs sont sans club |
| 14 | Des salaires à la mesure du budget | après le marché d'été, 6 % au plus des clubs dépassent leur budget de salaires de plus de 5 % |
| 15 | Des qualités selon le poste | à niveau égal, un défenseur central tacle et marque bien mieux qu'un attaquant, qui tire bien mieux que lui |
| 16 | Une saison réelle | un contenu donne effectifs, calendrier et pays, et la saison se joue comme il le dit |
| 17 | Un pays à deux coupes | cinq divisions, une coupe de la ligue et des divisions inférieures à leurs propres dates, trois saisons de suite |

## Jouer à plusieurs

Plusieurs managers dirigent chacun un club dans le même monde, sans être devant l'écran en même temps. L'hôte clique « Inviter » et envoie
l'invitation ; les autres la collent dans « Rejoindre une partie ». Les jours passent quand tout le monde a fini son tour, et l'adjoint
remplace qui ne vient pas. Sur une machine allumée en permanence, sans fenêtre :

```sh
cargo run --release -p ofm-cli -- heberger partie.ofm
```

L'hôte doit être joignable : même réseau, VPN commun, ou port ouvert sur sa box. Tout ce qui circule est chiffré par la clé de l'invitation.

## Ajouter un pays, des clubs, des joueurs, une règle

L'atelier, sur l'écran de départ, fait tout sans toucher à un fichier. Un contenu est un dossier de textes (TOML et CSV) qui
tient en un seul fichier pour le partager ; ce qu'il ne dit pas, le jeu l'invente. Un petit script peut ajouter un écran.

```sh
cargo run --release -p ofm-cli -- contenu verifier examples/orvanie
cargo run --release -p ofm-cli -- nouveau essai.ofm --taille demo --contenu examples/orvanie
```

Un contenu peut aussi donner une saison entière, effectifs et calendrier compris. `ofm contenu relever` fait les joueurs et les matchs d'une saison
réelle à partir de sources libres (Wikipédia, openfootball) ; le jeu n'en livre aucune.

Le format, les greffons, l'import d'une base existante et ce relevé : [`docs/CONTENT-FORMAT.md`](docs/CONTENT-FORMAT.md).

## Documentation

- [`docs/SPEC.md`](docs/SPEC.md) : les règles du jeu, le modèle de données, la feuille de route.
- [`docs/SYSTEMS.md`](docs/SYSTEMS.md) : l'inventaire de tout ce qu'un jeu de ce genre doit simuler.
- [`docs/KNOWN-ISSUES.md`](docs/KNOWN-ISSUES.md) : les défauts du genre et les choix qui les évitent.
- [`docs/CONTENT-FORMAT.md`](docs/CONTENT-FORMAT.md) : faire un contenu, un greffon, un import.
- [`PROVENANCE.md`](PROVENANCE.md) : la charte clean-room.

## Contribuer

Le plus utile aujourd'hui : jouer une saison et ouvrir une issue pour dire ce qui bloque, ce qui ne se comprend pas ou
ce qui sonne faux ; ou lire la spec pour la critiquer et la compléter.

## Clean-room et mentions légales

OpenFootManager n'est affilié à aucun éditeur de jeu vidéo. Il reprend un genre, pas un jeu :
aucun code, nom, visuel, donnée ou valeur numérique d'un jeu existant n'est utilisé (voir
[`PROVENANCE.md`](PROVENANCE.md)). Aucune donnée réelle sous licence (clubs, joueurs) n'est fournie.

## Licence

[GNU GPL v3](LICENSE).

---

## English summary

OpenFootManager is a free and open-source football (soccer) management game written in Rust. A full
season can be played in a window: line-ups, training, transfers, matches led from the bench, dressing room, press and board.
Community content (nations, clubs, players, house rules, read-only scripts) is made in the built-in workshop or as plain TOML and
CSV files, and foreign databases can be imported through an adapter. Several managers can share a world and play their turns over the
network, each when it suits them.
There is no release yet (build it with `cargo run --release -p ofm-app`), and the game and its specification are in French.

Goals: a full match day simulated in under a second, a match in under 15 ms, explainable decisions
everywhere, data-driven moddable rules, a headless deterministic engine, a 2D match view (3D
optional), asynchronous multiplayer, no DRM. Clean-room: no code, names, assets or data from any
existing game. Licensed under the GPL v3.

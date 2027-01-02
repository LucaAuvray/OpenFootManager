# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Projet

**OpenFootManager** : jeu de gestion de football original, libre (GPL-3.0), écrit en Rust.
Même genre que les jeux de gestion commerciaux, mais code, données, noms et valeurs 100 % maison.
Cibles : plus rapide, explicable, moddable, sans dette technique.

**État : jalon 21 terminé** (division en deux phases, coupe réservée aux meilleurs et stades propres à deux coupes, pour un sixième championnat réel hors du dépôt), le dernier de SPEC §22. La suite est à choisir dans `docs/SYSTEMS.md` §5.

## Documents de référence (source de vérité)

| Fichier | Contenu | Quand le lire |
|---|---|---|
| `docs/SPEC.md` | règles du jeu, modèle de données, jalons (§22), non-objectifs (§23) | avant de coder un système : sa section |
| `docs/SYSTEMS.md` | inventaire des systèmes du genre, priorités v1 → v4 (§5) | pour cadrer un périmètre |
| `docs/KNOWN-ISSUES.md` | défauts du genre, décisions qui les corrigent, cibles chiffrées (§3) | avant toute décision d'architecture |
| `docs/SAVE-FORMAT.md` | format de sauvegarde, ordre de lecture, politique de version | avant de toucher à `save.rs` |
| `docs/CONTENT-FORMAT.md` | contenus communautaires : fichiers, colonnes, fonctions des greffons, adaptateur d'import | avant de toucher à `ofm-content` |
| `PROVENANCE.md` | charte clean-room | une fois, puis en cas de doute |

Si le code s'écarte de la spec par choix, mettre la spec à jour dans le même commit.

## Charte clean-room (non négociable)

- Implémenter **uniquement** à partir de `docs/`. Ne jamais lire, lister ni chercher en dehors de
  ce dépôt (ni `..`, ni chemins voisins), même pour « vérifier un détail ».
- Aucun nom de classe, fichier, variable, chaîne d'interface ou table de constantes repris d'un jeu
  existant. Une règle réécrite différemment n'est pas une copie : en cas de doute, réinventer.
- Toutes les valeurs numériques (poids, probabilités, courbes) sont les nôtres, calibrées par
  simulation de masse headless, jamais recopiées.
- Aucune marque, logo, nom de jeu, visuel ou maquette d'écran d'un jeu commercial. Aucune donnée
  réelle sous licence : monde fictif généré par défaut, données réelles seulement via import
  communautaire (adaptateur documenté).

## Priorités

- **Univers > interface > match** (SYSTEMS §6). Ne pas commencer par le moteur de match.
- Suivre les jalons de SPEC §22 dans l'ordre ; un jalon est fini quand son critère de sortie passe
  en test automatisé.
- Cinq systèmes excellents valent mieux que cinquante approximatifs (SPEC §23).

## Stack

- Rust stable, workspace cargo. Les crates de simulation n'ont **aucune** dépendance graphique,
  réseau ou plateforme.
- Décision volontairement ouverte, à trancher au jalon qui en a besoin (pas avant) : rendu 3D
  optionnel. Tranché : réseau en TCP et fils de la bibliothèque standard, chiffré par `snow`, connu du seul `ofm-play` ; sauvegarde postcard + zstd + CRC-32 (`docs/SAVE-FORMAT.md`) ; interface en
  egui, connue du seul `ofm-app` ; règles en TOML, surchargées clé par clé ; greffons en Rhai, en lecture seule, connus du seul `ofm-content`.

## Architecture visée

Les onze crates ci-dessous existent. Corriger ce bloc quand le code change :

```
crates/
  ofm-core/    dates, RNG par sous-système, index de groupes, agenda d'échéances
  ofm-world/   entités et identifiants, index dérivés, relations datées, générateur, sauvegarde ;
               `matches.rs` : feuilles des matchs récents, saison des joueurs, suspensions ;
               `economy.rs` : comptes des clubs, clauses, échéances, sanctions, discussions, budgets ;
               `life.rs` : sièges d'entraîneur, événements, promesses, départs, humains (équipe voulue, semaines,
               offres reçues, décisions en match, feuille du match commencé, rapports, joueurs suivis et missions des recruteurs) ;
               `international.rs` : sélections, joueurs appelés, matchs en sélection ;
               `columns.rs` : tables sauvegardées par colonnes ; `content.rs` : ce qu'un contenu apporte à un nouveau monde
  ofm-cli/     binaire `ofm` : nouveau, simuler, classement, calendrier, match, joueurs, joueur, effectif,
               transferts, finances, palmares, coefficients, qualification, selection, info ; `life.rs` : diriger, vestiaire,
               direction, parler, reunion, ecarter, reintegrer, presse, demander, recruteurs, suivre, delaisser, prospecter, rappeler, demissionner ; `content.rs` : contenu, relevé, greffon ; `host.rs` : heberger
  ofm-rules/   règles en TOML (calendriers, formats, classement, match, tactiques, confédération),
               algorithmes purs (places continentales, phase de ligue, tableau final, coefficients) ;
               `positions.rs` : ce que chaque poste demande de chaque qualité, donc le niveau et le profil d'un joueur ;
               `economy.rs` : règles du marché, des finances, des effectifs et du contrôle ;
               `development.rs` : progression, entraînement, fatigue et risque de blessure ;
               `life.rs` : moral, confiance, paroles, direction, supporters, entraîneurs, presse ;
               `scouting.rs` : ce qu'un club sait des joueurs des autres, ce qu'un match apprend ;
               `international.rs` : compétitions entre sélections, classement des nations, listes ;
               `news.rs` : sujets et textes du fil d'actualités
  ofm-sim/     création de partie (faisabilité des calendriers), calendrier de saison, jour
               simulé par agenda dérivé, coupes nationale et de la ligue, au tirage ou à tableau,
               supercoupe, clôture des championnats, division en deux phases (`stages.rs`), match d'appui, barrages de montée et de maintien, fin de saison avec
               montées, descentes et saison suivante planifiée ; `continental/` : ouverture, tours
               préliminaires, phase de ligue, phase finale, coefficients ; `international/` : éditions, tirages, amicaux,
               joueurs appelés, classement des nations, passé inventé ; `rest.rs` : repos de
               3 jours (2 en dernier recours), matchs décalés ou reportés ; `selection.rs` : onze et consignes de l'IA, fidèle au système de son club (`World::system_of`) ;
               `matchday.rs` : matchs joués en lots parallèles, forme, blessures, cartons,
               suspensions, statistiques, rejeu d'un match ; `finance.rs` : billetterie, paie, bilan de
               saison ; `control.rs` : contrôle financier ; `market/` : besoins, recherche, réponses
               du vendeur et du joueur, prêts, prolongations ; `generation.rs` : jeunes, retraites ;
               `development.rs` : bilan des joueurs toutes les quatre semaines et ses raisons, potentiel
               estimé ; `training.rs` : semaine de chaque équipe, staff ; `medical.rs` : fatigue
               accumulée, risque, blessures à l'entraînement ; `life/` : ce que chaque match change au vestiaire et à la
               direction, entretiens et promesses, renvois et marché des entraîneurs, conférences,
               intentions d'un humain (`Simulation::submit`) ; `market/human.rs` : offres d'un humain et réponses aux
               siennes ; `scouting.rs` : ce qu'un club croit d'un joueur
               (`Judge`), recruteurs d'un humain ; `news.rs` : fil d'actualités et ce qui arrête les jours ; `matchday.rs` : match en direct (`live`)
  ofm-view/    ce qu'une personne voit du monde, sans graphisme : textes (CLI et fenêtre) ; `view.rs` : un écran décrit en
               blocs ; `screens/` : une fonction pure par écran ; `film.rs` : le film d'un match
  ofm-content/ contenus communautaires, connus de la CLI et de la fenêtre, jamais du moteur : `files.rs` (dossier ou `.ofmpack`),
               `table.rs` (CSV), `pack.rs` (lecture et vérification), `assemble.rs` (règles fondues et contenu d'une partie),
               `adapter.rs` (import), `plugins.rs`, `api.rs` et `blocks.rs` (greffons : bornes, fonctions, blocs rendus),
               `draft.rs` (contenu en cours d'édition, contenus d'un dossier)
  ofm-gather/  relevé d'une saison réelle dans des sources libres, connu de la seule CLI : `survey.rs` (relevé), `fetch.rs` (pages par `curl`,
               gardées en cache), `wiki.rs` (modèles), `people.rs` (joueurs), `results.rs` (calendriers, notes des équipes),
               `estimate.rs` et `estimate.toml` (qualités estimées à partir de faits). Aucun nom réel, tests compris
  ofm-play/    une partie en cours, à une ou plusieurs places, sans graphisme : `game.rs` (places, tours, jours), `desk.rs` (fil de
               simulation, demandes et réponses), `places.rs` (fichiers `.places` et `.lien`), `wire.rs` (invitations, messages
               chiffrés), `host.rs` (écoute, lignes), `guest.rs` (appel, reconnexion)
  ofm-app/     binaire `openfootmanager`, seul à connaître egui : `shell.rs` (barre, navigation), `shared.rs` (invitation, managers),
               `draw.rs` (dessin des blocs), `pitch.rs` et `film.rs` (terrain, match),
               `start.rs`, `workshop.rs` (atelier : éditeur de contenus), `theme.rs`
  ofm-match/   moteur de match headless (dépend de core et de rules seulement) : `Engine::play`
               prend un `MatchInput`, rend une trace ; `Report` en tire score, statistiques,
               notes, buts et causes du résultat ; `bench.rs` : changements, décisions prises pendant le match
data/          règles livrées, lues par `ofm nouveau` puis copiées dans la partie : defaults.toml
               (points, repos minimum, pauses internationales, remplacements, discipline), calendars/ (modèles de
               calendrier), nations/ (profils de nation : pyramide, barrages, départages, coupe,
               supercoupe), continental/ (confédération : liste d'accès, coefficients ; c1 à c3 : tours et
               dates), international/ (sélections : réglages communs, un fichier par compétition, vérifiés par milestone12), balance.toml (contrats et niveau des nations, calibrés par
               calibration_targets_hold et nation_levels_are_calibrated), market.toml et finance.toml (valeur, salaires,
               négociation, recettes et dépenses, vérifiés par milestone3 ; places laissées aux recrues, par milestone11 ; joueurs sans club, par milestone13 ; salaires et budgets, par milestone14), development.toml (progression,
               entraînement, fatigue, vérifiés par milestone4), dressing_room.toml et press.toml (vestiaire, direction,
               entraîneurs ; questions et réponses, vérifiés par milestone5), scouting.toml (recruteurs, vérifié par milestone9), news.toml (sujets, textes et arrêts du fil d'actualités), match.toml (réglages du moteur, ce que chaque poste
               demande de chaque qualité, vérifié par milestone15, liste des
               blessures, calibrés par ofm-match/tests/ et les deux tests précédents), tactics.toml
               (formations, leur fréquence et rôles, vérifiés par milestone10 ; à joueurs égaux, aucune ne gagne :
               ofm-match/tests/tactics.rs)
```

Flux unique : l'interface (ou la CLI, ou un client multijoueur) envoie une **intention** →
`ofm-sim` valide et exécute → le monde publie un **instantané** immuable horodaté → l'interface lit
l'instantané. L'interface ne modifie jamais le monde : c'est ce qui rend replay et multijoueur
gratuits (le serveur multijoueur exécute le même moteur et ne reçoit que des intentions).

### Invariants (chacun corrige un défaut de KNOWN-ISSUES)

1. **Une représentation par entité.** Pas de copie « vue » ni de proxy pour l'interface : des vues
   en lecture seule (slices, projections, filtres) sur la structure canonique.
2. **Identifiants entiers stables, jamais réutilisés.** Les entités se référencent par id, pas par
   pointeur ni `Rc`. Les chaînes ne sont jamais des clés ; tri et recherche passent par des index.
3. **Stockage compact.** Tableaux contigus indexés par id, pas d'arbres profonds. Le monde complet
   (900 000 personnes) tient sous 3 Go (SPEC §3).
4. **Relations datées.** « Où jouait-il le 12 mars de la saison 3 ? » se répond sans rejouer
   l'historique.
5. **Le temps est une file d'échéances.** Un jour simulé dépile les échéances du jour, jamais de
   balayage de toutes les entités : le coût d'un jour suit le nombre d'événements.
6. **Déterminisme.** Même graine + mêmes entrées ⇒ même résultat, au tick près :
   - un RNG seedé par sous-système (duels, blessures, arbitrage, génération…), jamais de RNG
     global ni d'aléa non seedé dans la simulation ;
   - ordre d'itération stable : pas d'itération sur `HashMap`/`HashSet` de la std (ordre aléatoire
     d'un processus à l'autre) dans du code qui influe sur le résultat ; `Vec` indexé, `BTreeMap`
     ou tri par id ;
   - le parallélisme (matchs d'une journée en lots) ne change pas le résultat : chaque match a sa
     graine dérivée, et les résultats se fusionnent dans un ordre fixe ;
   - flottants : les fonctions transcendantes de la std ne sont pas garanties identiques d'une
     plateforme à l'autre, à prendre en compte pour ce qui doit être reproductible entre machines.
7. **Les règles sont des données.** Éligibilité, quotas, formats, départages, contrôles financiers :
   fichiers déclaratifs avec héritage nation → compétition → phase. Une nouvelle ligue ne demande
   pas de recompiler ; aucune règle de compétition codée en dur.
8. **Familles transverses = registres génériques.** Actualités (~1 300 types), actions (~680),
   filtres (~256), formats de texte (~316) : un gabarit en données + une instance compacte. Jamais
   un type Rust par actualité ou par action (SYSTEMS §4).
9. **Le match est une fonction de ses seules entrées** (SPEC §11.1) et produit une **trace
   d'événements**, source unique des stats, des notes, du rendu et du replay. Les rendus (texte,
   2D, 3D) consomment la trace ; le jeu reste entièrement jouable sans 3D. Zéro allocation dans la
   boucle de match : tout est préalloué.
10. **Explicabilité.** Chaque décision du moteur porte sa raison décomposée : refus de contrat,
    note de joueur, qualification, mécontentement (raison + attente chiffrée), choix de l'IA
    (score d'utilité : besoin, valeur, finances, timing).
11. **IA des clubs sous budget de calcul** : un quota de réflexion par club et par jour, pour
    qu'une journée reste bornée en temps.
12. **Sauvegarde** sectionnée, versionnée, compressée, avec somme de contrôle ; tout changement de
    format arrive avec sa migration et son test (avant la première version publique : on incrémente
    `FORMAT_VERSION`, sans migration). Une sauvegarde corrompue est le pire bug possible.
13. **Plateformes = greffons optionnels** (succès, boutique, atelier, cloud), jamais dans le moteur.

## Budgets de performance

Vérifiés en CI : un dépassement **fait échouer le build**, ce n'est pas un avertissement.
Toujours mesurer en `--release`.

| Mesure | Cible |
|---|---|
| Match headless | < 15 ms |
| Journée complète (toutes rencontres, tous clubs) | < 1 s |
| Saison complète (1 nation, 3 divisions) | < 2 min |
| Démarrage à froid (monde standard) | < 5 s |
| Chargement d'une sauvegarde | < 2 s |
| Écriture d'une sauvegarde | < 2 s, < 50 Mo |
| Recherche joueur sur 500 000 | < 100 ms |
| Changement d'écran | < 16 ms |
| Mémoire, monde complet | < 3 Go |
| Allocations dans la boucle de match | 0 |

## Commandes

```sh
cargo build --workspace
cargo test --workspace                       # debug : les budgets de perf sont ignorés
cargo test --workspace --release             # release : budgets de perf inclus (comme la CI)
cargo test -p ofm-world <filtre>             # un seul test ou un module
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo fmt --all
cargo run --release -p ofm-app               # le jeu ; parties dans %APPDATA%\OpenFootManager ou ~/.local/share/openfootmanager
cargo run -p ofm-app --features captures --example captures -- <dossier> [<jours>]  # images des écrans, sans fenêtre
cargo run --release -p ofm-cli -- nouveau monde.ofm --taille standard --graine 42 [--donnees data]
cargo run --release -p ofm-cli -- nouveau monde.ofm --taille demo --contenu examples/orvanie  # --contenu se répète
cargo run --release -p ofm-cli -- contenu verifier examples/orvanie         # toutes les erreurs, situées
cargo run --release -p ofm-cli -- contenu empaqueter <dossier> <fichier.ofmpack>   # deballer : l'inverse
cargo run --release -p ofm-cli -- contenu importer examples/import/adaptateur.toml --source examples/import --vers <dossier>
cargo run --release -p ofm-cli -- contenu relever <releve.toml> --vers <dossier>  # joueurs et matchs réels, hors du dépôt
cargo run --release -p ofm-cli -- greffon monde.ofm --contenu examples/orvanie [--ecran <id>] [--argument <texte>]
cargo run --release -p ofm-cli -- simuler monde.ofm --saisons 1     # ou --jours <n>, --jusqu-au AAAA-MM-JJ
cargo run --release -p ofm-cli -- classement monde.ofm [--competition <nom>]  # championnat, coupe continentale ou compétition de sélections
cargo run --release -p ofm-cli -- calendrier monde.ofm --club <nom> [--nation <nom>]  # nation : homonymes
cargo run --release -p ofm-cli -- match monde.ofm --club <nom> [--nation <nom>] [--date AAAA-MM-JJ]  # le dernier sans date
cargo run --release -p ofm-cli -- joueurs monde.ofm [--competition <nom> | --club <nom> [--nation <nom>]]
cargo run --release -p ofm-cli -- joueur monde.ofm --nom <nom> [--club <nom>] [--nation <nom>]  # attributs, état, progression et raisons
cargo run --release -p ofm-cli -- effectif monde.ofm --club <nom> [--nation <nom>]  # niveau, tendance, valeur, salaire, blessés
cargo run --release -p ofm-cli -- transferts monde.ofm [--club <nom>] [--nation <nom>]  # sans club : les plus chers
cargo run --release -p ofm-cli -- finances monde.ofm --club <nom> [--nation <nom>]
cargo run --release -p ofm-cli -- diriger monde.ofm --club <nom> [--nation <nom>] [--nom "<prénom nom>"]  # prendre un club
cargo run --release -p ofm-cli -- vestiaire monde.ofm [--club <nom> [--nation <nom>]]  # moral, confiance et raisons
cargo run --release -p ofm-cli -- direction monde.ofm [--club <nom> [--nation <nom>]]  # confiance, objectif, ultimatum, départs
cargo run --release -p ofm-cli -- parler monde.ofm --joueur <nom> --dire feliciter|critiquer|rassurer|promettre-du-temps|promettre-un-depart
cargo run --release -p ofm-cli -- reunion monde.ofm --ton calme|encourager|exiger
cargo run --release -p ofm-cli -- ecarter monde.ofm --joueur <nom>     # reintegrer : l'inverse
cargo run --release -p ofm-cli -- presse monde.ofm [--question <n> --reponse <n>]
cargo run --release -p ofm-cli -- demander monde.ofm --objet transferts|salaires|temps
cargo run --release -p ofm-cli -- recruteurs monde.ofm                 # moyens, missions, joueurs suivis, rapports
cargo run --release -p ofm-cli -- suivre monde.ofm --joueur <nom> [--club <nom>] [--nation <nom>]  # delaisser : l'inverse
cargo run --release -p ofm-cli -- prospecter monde.ofm --competition <nom> [--poste GB|DC|LAT|MDF|MC|ML|MO|AIL|BU] [--age <n>] [--semaines <n>]
cargo run --release -p ofm-cli -- rappeler monde.ofm --mission <n>
cargo run --release -p ofm-cli -- demissionner monde.ofm
cargo run --release -p ofm-cli -- heberger monde.ofm [--port <n>] [--delai <heures>]  # partie partagée, sans fenêtre
cargo run --release -p ofm-cli -- palmares monde.ofm [--nation <nom>]
cargo run --release -p ofm-cli -- coefficients monde.ofm [--clubs]
cargo run --release -p ofm-cli -- qualification monde.ofm --club <nom> [--nation <nom>]
cargo run --release -p ofm-cli -- selection monde.ofm [--nation <nom>]  # joueurs appelés, matchs ; sans nation : le classement
cargo run --release -p ofm-cli -- info monde.ofm
```

Mettre cette section à jour quand une commande change ou s'ajoute.

## Conventions

- Code, identifiants et commentaires de code en anglais (projet ouvert à l'international) ;
  documents de conception (`docs/`) en français.
- Tout système de simulation a un test de reproductibilité : deux exécutions avec la même graine
  produisent une trace et un état identiques (comparer un hash).
- Un bug de simulation se reproduit d'abord en une commande CLI (graine + jours), puis devient un
  test de régression.
- Les valeurs d'équilibrage vivent dans des fichiers de données, pas dans le code.

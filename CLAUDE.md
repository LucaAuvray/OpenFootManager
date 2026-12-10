# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Projet

**OpenFootManager** : jeu de gestion de football original, libre (GPL-3.0), écrit en Rust.
Même genre que les jeux de gestion commerciaux, mais code, données, noms et valeurs 100 % maison.
Cibles : plus rapide, explicable, moddable, sans dette technique.

**État : conception.** Aucun code pour l'instant. Le premier travail est le jalon 0 (SPEC §22).

## Documents de référence (source de vérité)

| Fichier | Contenu | Quand le lire |
|---|---|---|
| `docs/SPEC.md` | règles du jeu, modèle de données, jalons (§22), non-objectifs (§23) | avant de coder un système : sa section |
| `docs/SYSTEMS.md` | inventaire des systèmes du genre, priorités v1 → v4 (§5) | pour cadrer un périmètre |
| `docs/KNOWN-ISSUES.md` | défauts du genre, décisions qui les corrigent, cibles chiffrées (§3) | avant toute décision d'architecture |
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
- Décisions volontairement ouvertes, à trancher au jalon qui en a besoin (pas avant) : framework
  d'interface (jalon 6), rendu 2D puis 3D optionnelle, format de règles déclaratif, format binaire
  de sauvegarde, API de greffons (jalon 7), réseau multijoueur (jalon 8).

## Architecture visée

Proposition de découpage, à créer au jalon 0 et à corriger ici dès que le code existe :

```
crates/
  ofm-core/    identifiants, dates, agenda d'échéances, RNG par sous-système
  ofm-world/   entités, stockage compact, index, relations datées, sauvegarde
  ofm-rules/   moteur de règles déclaratif (nation → compétition → phase)
  ofm-sim/     journée de simulation : compétitions, marché, finances, effectifs, IA des clubs
  ofm-match/   moteur de match headless → trace d'événements
  ofm-cli/     binaire headless : simuler --graine 42 --jours 365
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
    format arrive avec sa migration et son test. Une sauvegarde corrompue est le pire bug possible.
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

Valables dès que le workspace existe (jalon 0) :

```sh
cargo build --workspace
cargo test --workspace
cargo test -p ofm-sim <filtre>             # un seul test (ou un module) d'une crate
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo run --release -p ofm-cli -- --graine 42 --jours 365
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

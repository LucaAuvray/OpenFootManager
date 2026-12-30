# Jalon 7 — contenus communautaires, éditeur, import, greffons : conception

SPEC §20 et §22 (« un contenu communautaire se charge »), KNOWN-ISSUES §2 (« modding impossible ») et §4.6.

## But

Quelqu'un qui ne programme pas ajoute un pays, ses divisions, ses clubs, ses joueurs ou une règle maison, vérifie
son travail, le partage en un fichier, et d'autres jouent avec. Quelqu'un qui sait écrire un petit script ajoute un écran.

Hors but : données réelles livrées avec le jeu, boutique ou atelier en ligne, greffons qui changent la simulation.

## Choix

| Question | Écarté | Retenu |
|---|---|---|
| Forme d'un contenu | base binaire à éditeur obligatoire ; un seul gros TOML | un **dossier** de textes : TOML pour ce qui se lit (paquet, nations, règles), CSV pour ce qui se compte (clubs, joueurs) ; et le même en **un fichier** compact `.ofmpack` pour partager |
| Règles maison | remplacer un fichier entier (casse à chaque mise à jour du jeu) | **surcharge clé par clé** des fichiers de `data/`, mêmes chemins, mêmes noms |
| Monde partiel | exiger une base complète | **le générateur complète** : club manquant, ville, stade, joueurs, attributs. Un pays de dix lignes est jouable |
| Greffons | Rust dynamique (pas d'ABI stable), WASM (lourd), Lua (C) | **scripts Rhai** : pur Rust, sans fichier, réseau ni horloge, bornés en calcul |
| Pouvoir des greffons | effets sur le monde | **lecture seule** : ils montrent des écrans et réagissent aux événements. Le monde ne dépend que de la graine, des règles et des intentions : rejeu et multijoueur restent gratuits. Ce qui change le jeu passe par les règles |
| Import | un lecteur par base connue | un **adaptateur** : un TOML qui dit d'où vient chaque colonne. Aucun nom de base tierce dans le code |

## Un contenu

```
mon-contenu/
  pack.toml            format, id, name, version, authors, description
  rules/…              surcharges : rules/match.toml, rules/nations/compact.toml…
  nations/<code>.toml  un pays : code, name, profile, calendar, strength, noms, coupes, divisions
  clubs.csv            nation, division, name, puis city, population, stadium, capacity, reputation, color1, color2
  players.csv          nation, club, first_name, last_name, birth, position, puis level, potential, attributs…
  scripts/*.rhai       greffons
```

- `format` est la version du format (1) : un contenu d'un format inconnu est refusé, avec la version attendue.
- Séparateur `,` ou `;` reconnu à l'en-tête, BOM accepté (tableurs français).
- Colonne inconnue, valeur hors bornes, club ou pays introuvable, doublon : **toutes** les erreurs sont rendues d'un coup,
  avec fichier, ligne, colonne et ce qu'il faut écrire.
- `.ofmpack` : même modèle que la sauvegarde (en-tête, version, CRC-32, postcard + zstd), taille décompressée bornée,
  jamais de chemin libre à l'écriture.

## Règles surchargées

Le fichier du contenu se fond dans celui du jeu : les tables fusionnent, tout le reste (nombre, liste) remplace. Un nom
nouveau sous `nations/`, `calendars/` ou `continental/` ajoute un profil, un calendrier, une coupe. Plusieurs contenus
s'appliquent dans l'ordre donné. Les règles fondues passent la validation habituelle, puis sont copiées dans la partie. Les profils et
calendriers ajoutés ne servent qu'aux pays qui les demandent : un pays inventé garde ceux du jeu.

## Monde

`ofm-world` : `Content` (pays → divisions → clubs → joueurs), lu par `generate_with`. Les pays des contenus prennent les premières
places du monde, les pays inventés complètent jusqu'à la taille choisie : « Petit » avec un contenu = ses pays seuls. Sans
contenu, le monde ne change pas d'un octet hors format. Dans un pays de contenu :

- la division a la taille dite ; les clubs qui manquent sont inventés ; idem ville, stade, réputation (selon la division), couleurs ;
- un joueur donné prend la place d'un joueur inventé de son poste ; `level` (sur 20) place ses attributs, un attribut donné l'emporte ;
- une nationalité sans pays dans le monde devient toujours le même pays inventé ;
- contrats et salaires sont inventés d'après le budget du club.

La faisabilité (barrages, coupe, dates sur toutes les saisons) est vérifiée comme pour un pays inventé, avec ses vraies divisions.

Sauvegarde : section `PACK` (identifiant, nom, version des contenus d'origine), format 11. Une partie n'a plus besoin des
contenus de pays et de règles qui l'ont créée.

## Greffons

Un script déclare `screens()`, `screen(id, arg)` et, s'il veut, `on_event(event)`. Il lit le monde par des fonctions (`club`, `squad`,
`player`, `table`, `fixtures`, `events`…) qui rendent **ce qu'une personne voit déjà** (le potentiel estimé, jamais le vrai), et rend des
blocs (titre, lignes, tableau, barres, colonnes) dessinés comme les écrans du jeu, avec leurs liens. `on_event` reçoit chaque actualité du
club et rend un texte, qui s'ajoute au fil et peut arrêter les jours. Rien n'est gardé : le fil se recalcule.

Limites par appel : opérations, profondeur, tailles, et données lues. Un script fautif montre son erreur (fichier, ligne) à la place de son
écran ; le jeu continue. `API_VERSION` = 1, donnée dans `pack.toml` (`api = 1`) par un contenu à scripts.

Les scripts viennent des contenus installés, pas de la partie : ils servent à toute partie, et leur auteur les corrige sans la refaire.

## Import

`ofm contenu importer adaptateur.toml --source <dossier> --vers <dossier>` lit des CSV, applique colonnes, constantes, tables de
correspondance, échelles et formats de date, et écrit un contenu en textes. Ce qui ne passe pas est compté et expliqué.

## Interface

- Contenus dans `contenus/`, à côté des parties. Écran de départ : ceux qui sont trouvés, à cocher pour la nouvelle partie, leurs erreurs.
- **Atelier** (éditeur intégré) : créer, ouvrir, vérifier, enregistrer un contenu ; onglets Contenu, Pays (compétitions), Clubs, Joueurs,
  Règles (l'original à côté de la surcharge), Greffons.
- En partie : les écrans des greffons dans le menu.
- CLI : `nouveau --contenu`, `contenu verifier|empaqueter|deballer|importer`, `greffon`.

## Crates

`ofm-content` (nouvelle) : paquet, CSV, assemblage, vérification, adaptateur, greffons ; dépend de rules, world, sim, view. Le moteur ne
la connaît pas (invariant 13). Dépendances ajoutées : `csv` (guillemets, champs sur plusieurs lignes) et `rhai`.

## Critère

`ofm-content/tests/milestone7.rs` : l'exemple livré `examples/orvanie/` (pays, clubs, joueurs, règle maison, greffon) est vérifié, empaqueté,
rechargé ; une partie se crée avec, ses clubs et joueurs y sont, une saison se joue, la partie se recharge, l'écran du greffon s'affiche ;
même graine ⇒ même monde.

## Écarts et résultats

- `API_VERSION` et `FORMAT` valent 1. Le format lui-même est décrit dans `docs/CONTENT-FORMAT.md`, qui fait foi.
- Le lien d'une case vers un match s'écrit `game`, pas `match` : c'est un mot réservé de Rhai.
- Limites ajoutées : une seconde par appel, mesurée à l'horloge. Elle ne joue que sur ce qu'un écran montre, jamais sur le monde.
- De deux contenus installés avec le même `id`, le premier trouvé compte, les dossiers d'abord.
- Dans la fenêtre, l'ordre des contenus est celui de la liste ; pour choisir l'ordre, la CLI.
- Laissé de côté : staff et entraîneurs donnés, contrats et salaires donnés, export d'un monde en contenu, import JSON, dépendances
  entre contenus, messages de syntaxe Rhai en français, `print` d'un script.
- Critère de sortie : `crates/ofm-content/tests/milestone7.rs`.

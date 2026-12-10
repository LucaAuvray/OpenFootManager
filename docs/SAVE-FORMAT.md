# Format de sauvegarde

Code : `crates/ofm-world/src/save.rs`. Version du format : **1**.

Une sauvegarde contient le monde canonique et rien d'autre. Les index dérivés (équipes d'un club,
contrats d'une personne…) ne sont jamais écrits : ils sont reconstruits au chargement.

## Disposition

Tous les entiers sont en little-endian.

| Position | Taille | Contenu |
|---|---|---|
| 0 | 8 | `MAGIC` = `OFMSAVE\0` |
| 8 | 4 | `FORMAT_VERSION` (u32) |
| 12 | 4 | nombre de sections (u32) |
| 16 | … | les sections, l'une après l'autre |

Chaque section :

| Taille | Contenu |
|---|---|
| 4 | tag ASCII |
| 4 | longueur des octets stockés (u32) |
| 4 | CRC-32 (IEEE) des octets stockés (u32) |
| longueur | octets stockés |

Octets stockés = `lz4_flex::block::compress_prepend_size(postcard::to_allocvec(&table))` : la
table est sérialisée en postcard, puis compressée en LZ4 bloc, précédée de sa taille décompressée
sur 4 octets.

## Sections

Écrites dans cet ordre, mais lues dans n'importe quel ordre.

| Tag | Contenu |
|---|---|
| `META` | `Meta` : graine du monde, date du jour |
| `NAME` | la table des noms internés, `Vec<String>` (l'indice est le `NameId`) |
| `NATN` | `Vec<Nation>` |
| `CITY` | `Vec<City>` |
| `STAD` | `Vec<Stadium>` |
| `CLUB` | `Vec<Club>` |
| `TEAM` | `Vec<Team>` |
| `COMP` | `Vec<Competition>` |
| `PERS` | `Vec<Person>` |
| `CONT` | `Vec<Contract>` |

L'identifiant d'une ligne est son indice dans sa table.

## Lecture

Le chargement ne panique jamais sur un fichier invalide : il renvoie la première erreur rencontrée,
dans cet ordre.

1. Moins de 8 octets, ou `MAGIC` différent → `NotASave`.
2. En-tête de moins de 16 octets → `Truncated`.
3. `FORMAT_VERSION` différent → `UnsupportedVersion`.
4. Pour chaque section, dans l'ordre du fichier :
   - en-tête ou contenu qui dépasse la fin du fichier → `Truncated` ;
   - CRC faux → `Checksum`, vérifié **avant** toute décompression ;
   - tag inconnu → section ignorée ;
   - tag connu déjà lu → `Decode` ;
   - taille décompressée annoncée supérieure à `MAX_SECTION_BYTES` (1 Gio) → `TooLarge`, avant
     toute allocation ;
   - échec de décompression → `Decode` ;
   - pour une table, nombre de lignes annoncé × taille d'une ligne en mémoire, cumulé sur toutes les
     tables, supérieur à 3 Gio (la cible mémoire de la SPEC pour un monde complet) → `TooLarge`,
     avant de décoder la table. Un nom vide tient en 1 octet sur disque mais en plusieurs dizaines
     en mémoire : la taille de la section ne suffit pas à borner la mémoire ;
   - échec de désérialisation → `Decode`.
5. Tag connu absent → `MissingSection`.
6. Le monde assemblé passe `World::validate()` (références hors bornes, dates de contrat, bornes des
   attributs…) → `Integrity`, puis ses index sont reconstruits.

Les octets en trop après la dernière section sont ignorés.

## Tags inconnus

Un tag inconnu est ignoré, pas refusé : une version ultérieure ou un mod peut ajouter une section
sans casser la lecture par cette version.

## Écriture

`save` écrit dans `<fichier>.tmp` (même dossier), force l'écriture sur disque (`sync_all`), puis
renomme ce fichier sur la cible. Si une étape échoue, le `.tmp` est supprimé et l'ancienne
sauvegarde reste intacte.

Pour un même monde, les octets écrits sont identiques d'une exécution à l'autre et d'une plateforme
à l'autre.

## Versions

Avant la première version publique, tout changement de format incrémente `FORMAT_VERSION`, sans
migration : une ancienne sauvegarde est refusée avec `UnsupportedVersion`. Les migrations arriveront
avec la première version publique.

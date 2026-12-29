# Jalon 4 : entraînement, blessures, progression, plan d'exécution

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** les joueurs grandissent, plafonnent, déclinent, se fatiguent et se blessent comme en vrai, avec la
raison de chaque évolution.

**Architecture:** règles pures et courbes dans `ofm-rules` (`development.rs`, `data/development.toml`), état dans
`ofm-world` (`Person`, `Change`), décisions dans `ofm-sim` (`training.rs` : semaine et staff ; `medical.rs` :
fatigue, risque, blessures d'entraînement ; `development.rs` : bilan des quatre semaines). Le bilan se calcule en
parallèle sur le monde du jour, puis s'applique dans l'ordre des joueurs.

**Spec:** `docs/superpowers/specs/2026-12-29-jalon-4-entrainement-blessures-progression-design.md`

## Global Constraints

- Même résultat quel que soit le nombre de fils, et après un rechargement n'importe quel jour.
- Calculs entiers, ou flottants avec les quatre opérations seulement : aucune fonction transcendante.
- Code et clés TOML en anglais, erreurs et CLI en français, valeurs d'équilibrage dans `data/`.
- Budgets : journée < 1 s, sauvegarde < 2 s et < 50 Mo après dix saisons du monde complet.
- `with_drawn_scores` : ni entraînement, ni blessures, ni progression.
- Commit par tâche après fmt, clippy et les tests touchés ; `gate.sh` complet avant de pousser.

## Review Focus

1. Rejeu d'un match joué avant un bilan, y compris le jour même du bilan et après deux bilans.
2. Rechargement la veille d'un bilan, et entre une blessure et le retour.
3. Joueur prêté, transféré en cours de saison, ou passé du centre de formation à l'équipe première.
4. Attributs à 1 ou à 20 : jamais hors bornes, et la marge d'un joueur déjà au-dessus de son potentiel est nulle.
5. Club dont tous les gardiens sont blessés.

## Tâches

### 1. Règles
`ofm-rules/src/development.rs` : `Development`, `Programme`, `Intensity`, `WeekPlan`, `Weeks`,
`Curve::at_months(i32) -> i64`. `match_rules.rs` : `Ailment { name, family, weight, days, plays_on }` remplace
`Severity` ; `MatchRules::draw_ailment(cause, weak, draw) -> (usize, u16)`.
Tests : interpolation au mois ; règles absurdes refusées avec leur clé ; un point faible redonne la même blessure
une fois sur quatre et plus longue ; l'usure ne sort jamais d'un choc.

### 2. Monde et sauvegarde (format 8)
`Person::{load, ailment, skill}`, `Role::Staff(Job)`, `TeamSheet::{risk, weak}`, `World::changes`,
`World::attrs_on(person, date)`, `forget_sheets_before` efface aussi les changements. Colonnes : réputation autour
de 40 par dixième de niveau, potentiel en écart au niveau.
Tests : aller-retour ; `attrs_on` défait un et deux bilans ; lignes fausses refusées.

### 3. Monde généré
Pyramide des âges, marge selon l'âge, familles selon l'âge, centre de formation croissant avec l'âge, staff avec
métier et compétence. Tests : âge moyen, marge nulle après 30 ans, niveau du club conservé.

### 4. Moteur
`PlayerInput::{risk, weak}` ; `hurt` tire une blessure nommée ; `Report` porte `ailment`.
Tests : risque double, blessures doubles ; 27 pour 1 000 h ; empreinte du moteur.

### 5. Fatigue, semaine, risque, entraînement
`training::week(w, club, day) -> Week` et `regime(w, club, end)`, `medical::{load_at, risk, day}`,
`energy_at(person, on, &RuleSet)`. Tests : chaque semaine du tableau ; charge d'équilibre 3,5 et 6,5 ; reprise ;
4 blessures pour 1 000 h d'entraînement ; personne ne s'entraîne un jour de match ni pendant la trêve.

### 6. Bilan
`development::{Progress, outlook, progress, review}`, `Due::Review` (tous les 28 jours, un lundi), journal, remise à
zéro des vieux champs, réputation. `generation::grow` disparaît.
Tests : chaque facteur dans le bon sens ; bornes ; rejeu avant, pendant et après un bilan ; agenda reconstruit.

### 7. Marché
Estimation du potentiel partout où `potential` était lu ; six mois avant une revente ; visite médicale ; absents de
longue durée hors des besoins. Tests : un par règle ; `milestone3` recalibré.

### 8. Ligne de commande
`ofm joueur <fichier> --nom <nom> [--club] [--nation]` : identité, attributs, état, progression et ses raisons,
carrière. `effectif` : état et tendance ; semaine d'entraînement en tête.

### 9. Critère de sortie
`milestone4.rs` (§9 de la conception), calibrage, budgets, documents à jour, relecture de toute la branche.

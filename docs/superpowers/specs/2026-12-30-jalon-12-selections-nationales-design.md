# Jalon 12 : sélections nationales

## Le problème

Les fenêtres internationales sont dans `data/defaults.toml` et arrêtent les championnats, mais personne n'y joue. Un
joueur n'a ni sélection ni but international, un club ne perd jamais un titulaire blessé avec son pays, et l'été des
années paires est vide.

## Ce qui se passe en réalité (repères)

- Quatre fenêtres par an : mars, juin, novembre (9 jours, 2 matchs) et, depuis 2026, une seule fenêtre fin septembre –
  début octobre (16 jours, 4 matchs). C'est déjà ce que disent les règles livrées.
- Automne des années paires : ligue par divisions de 16, groupes de 4 en aller-retour (6 matchs). En mars, quarts de
  finale aller-retour entre les deux premiers de chaque groupe de la première division ; en juin, dernier carré dans
  le pays d'un des quatre. Le premier de groupe monte, le dernier descend.
- Éliminatoires : groupes de 4 ou 5 en aller-retour, vainqueurs qualifiés, meilleurs suivants en barrages en mars de
  l'année du tournoi. Le pays hôte est qualifié.
- Tournoi en juin et juillet des années paires, le championnat du continent et celui du monde en alternance.
- Qui n'a pas de match officiel dans une fenêtre joue un match amical.
- Listes de 23 à 26 joueurs, dont 3 gardiens. Un club doit libérer ses joueurs pendant ces fenêtres.

## Décisions

1. **Une équipe a un propriétaire** : `Team { owner: Owner, kind }`, `Owner::Club` ou `Owner::Nation`. Une sélection
   est une équipe comme une autre pour les matchs, les classements et les statistiques. Pas de club fictif par nation :
   il apparaîtrait dans le marché, les finances et la liste des clubs à diriger.
2. **Rien de neuf par joueur.** Les sélections et les buts d'un joueur sont ses lignes de saison (`player_seasons`)
   dans les compétitions internationales. Seule table ajoutée : `call_ups`, la dernière liste de chaque nation
   (environ 1 000 lignes).
3. **Les compétitions sont des données** : `data/international/`. Un fichier de réglages communs et un fichier par
   compétition (première année, périodicité, format, dates). Deux formats : `divisions` et `qualified`.
4. **Les tours réutilisent `Stage`** : `q1` groupes éliminatoires, `playoff` barrages, `league` groupes (de la phase
   finale ou des divisions), puis quarts, demi-finales, finale. Les groupes se lisent dans les matchs.
5. **Taille selon le monde** : 4 qualifiés de 8 à 15 nations, 8 de 16 à 31, 16 à partir de 32. Sous 8 nations, pas de
   compétition internationale (monde « démo »). La première division a 16 nations, ou 8 sous 16 nations.
6. **Calendrier d'un cycle de deux ans** : divisions à l'automne de l'année paire, quarts en mars, dernier carré en
   juin, éliminatoires à l'automne de l'année impaire, barrages en mars, tournoi en juin et juillet. Le premier
   championnat est en 2028, le premier mondial en 2030.
7. **Classement des nations** : points échangés à chaque match selon l'écart attendu et l'importance du match,
   recalculés depuis les matchs joués, jamais stockés. Il fait les chapeaux des tirages.
8. **La liste** : le premier jour de la fenêtre, 26 joueurs par poste. Comptent le niveau, le temps de jeu récent et
   l'expérience internationale ; blessés et suspendus restent chez eux. À partir de 31 ans, un joueur peut mettre fin
   à sa carrière internationale après un tournoi (tirage fixe, rien de stocké).
9. **Ce que ça fait aux clubs** : un joueur parti ne joue ni ne s'entraîne avec son club, revient fatigué, parfois
   blessé. Ses cartons en sélection ne comptent qu'en sélection. Les matchs internationaux ne rapportent rien aux
   clubs et ne changent ni la direction ni les supporters.
10. **Avant la partie** : les internationaux du premier jour ont déjà des sélections et des buts inventés, dans une
    édition synthétique.

## Hors périmètre

Sélectionneur humain (et sélectionneurs nommés), sélections de jeunes, matchs de classement (3e place), barrages de
montée entre divisions, indemnités versées aux clubs, doubles nationalités, pause des championnats sur l'année civile
pendant un tournoi : ils jouent sans leurs internationaux.

## Critère de sortie (`milestone12`)

Sur quatre ans, sans intervention : toutes les éditions prévues ont un vainqueur ; tout match international tombe dans
une fenêtre ou un tournoi ; une nation joue de 8 à 12 matchs par an ; aucun joueur ne joue pour son club et sa sélection
dans la même fenêtre ; 26 convoqués dont 3 gardiens, tous valides ; les nations fortes gagnent plus ; même graine, même
monde ; budgets de temps et de sauvegarde tenus.

# Jalon 8 — multijoueur asynchrone : conception

**But :** plusieurs managers dirigent chacun un club dans le même monde, sans être devant l'écran en même temps.
**Critère (SPEC §22) :** deux managers terminent une saison.

## Ce que voit un manager

- L'hôte ouvre sa partie et clique « Inviter » : il obtient une **invitation** (`adresse:port/clé`) à envoyer. Sans fenêtre, sur une machine
  allumée en permanence, `ofm heberger partie.ofm` fait la même chose.
- L'invité colle l'invitation, donne son nom, choisit un club libre. Il retrouve ensuite la partie dans son écran de départ.
- « Continuer » veut dire : « j'ai fini mon tour, réveillez-moi quand il m'arrive quelque chose ». Les jours passent quand **tous** l'ont dit.
  Ils s'arrêtent pour celui que quelque chose attend (match, offre, conférence…) ; les autres attendent, peuvent regarder, agir encore,
  ou reprendre leur tour (« Arrêter »).
- Chacun voit qui la partie attend.

## Approches

| Approche | Pour | Contre |
|---|---|---|
| **A. Le serveur simule et envoie des écrans** (retenue) | un écran est déjà une description en données (jalon 6) ; l'invité ne reçoit que ce qu'il a le droit de voir ; rien à télécharger ; aucune divergence possible | l'invité ne joue pas sans réseau |
| B. Chaque machine simule, on n'échange que les intentions | presque rien sur le réseau | tout le monde a tout le monde sur son disque : tactiques et potentiels se lisent ; mêmes versions et mêmes flottants exigés |
| C. On s'envoie le fichier de sauvegarde à tour de rôle | pas de serveur | un seul joue à la fois ; un fichier perdu ou trafiqué casse tout |

## Règles d'une partie à plusieurs

1. **Le serveur est autoritaire.** Un invité envoie des demandes : regarder, une intention, prendre un club, continuer, arrêter. Tout identifiant
   reçu est vérifié avant usage. Il ne peut ni enregistrer, ni charger, ni agir pour un autre.
2. **Un club, un entraîneur.** Un club dirigé par un humain n'est pas à prendre.
3. **Marché commun.** L'offre d'un humain pour un joueur d'un autre humain qui recrute lui-même lui est **transmise** ; le joueur, lui, a déjà
   répondu. L'entraîneur accepte, refuse ou fait un prix ; l'acheteur est prévenu le lendemain. Sans réponse sous cinq jours, l'offre tombe,
   comme celles de l'ordinateur. Si le directeur sportif s'occupe des transferts, il répond tout de suite.
4. **Un match commencé ne bouge plus.** Les deux équipes sont figées au coup d'envoi : ce que les autres font pendant qu'un manager est sur son
   banc ne change pas un match dont il a déjà vu une partie.
5. **Deux humains face à face** ne sont pas là au même moment : le match se joue sur les consignes données avant, les adjoints font les
   changements, et chacun regarde le film ensuite. Le banc à deux, en direct, est l'affaire du mode temps réel.
6. **Absents.** Quand la partie n'attend plus que quelqu'un qui n'a rien demandé depuis `delai` (24 h par défaut), il devient absent : son
   adjoint dirige et les jours passent sans lui. N'importe quelle demande le fait revenir. L'hôte peut aussi ne plus l'attendre tout de suite.
   Une partie dont tout le monde est absent s'arrête.

## Construction

- **`ofm-play`**, nouvelle crate : une partie en cours, sans graphisme. `game.rs` (places, tours, jours), `desk.rs` (le fil qui tient la
  simulation, sorti de `ofm-app`), `places.rs` (qui est qui), `wire.rs` (messages chiffrés), `host.rs` (écoute), `guest.rs` (invité, reconnexion).
  Une partie solo est une partie à une place : il n'y a qu'un code.
- La fenêtre envoie les mêmes demandes et reçoit les mêmes réponses, que la simulation soit dans son fil ou au bout du réseau.
- **Réseau :** TCP et fils de la bibliothèque standard, sans exécuteur asynchrone ; messages postcard, compressés, bornés (64 Kio par demande,
  16 Mio par réponse). **Chiffrement** `Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s` (crate `snow`) : la clé de l'invitation chiffre et authentifie
  tout ; sans elle, on n'obtient pas un octet. Chaque manager reçoit ensuite une clé personnelle, gardée sur sa machine, qui lui rend sa place.
- **À côté de la sauvegarde**, `<partie>.places` (TOML) : clé de la partie, managers, clés, tours. Pas dans le `.ofm`, qu'on se passe entre amis :
  il ne doit contenir aucune clé.
- Une partie partagée s'enregistre dès que personne ne demande rien pendant dix secondes.

## Hors périmètre

Temps réel, discussion entre joueurs, annuaire de parties, relais Internet (il faut une adresse joignable : réseau local, VPN ou port ouvert),
avertissement par courriel quand c'est son tour.

## Écarts et résultats

- **Critère tenu** : `milestone8.rs` fait jouer Ada (hôte) et Bob (invité) du 1ᵉʳ juillet au 16 août suivant par de vraies connexions, hôte
  arrêté puis relancé en janvier. 80 et 86 tours, 22 et 26 matchs, conférences de presse ; Ada change deux fois de club en route. 7,5 s en release,
  11 à 15 s en debug ; même déroulé sur sept passages.
- **Deux fenêtres** (`ofm-app/tests/shared.rs`) partagent une partie au clic, de l'invitation à la fin du partage.
- **Solo inchangé** : les tests du jalon 6 passent sans être assouplis.
- **Demandes au hasard** : 400 000 suites d'octets lues comme des demandes d'invité, sans erreur ni monde incohérent (20 000 dans la suite).
- **Budget** de la journée la plus chargée : 0,93 à 0,95 s sur `main` comme sur `jalon-8`, mesurés en alternance sur la même machine.
- **Ajouté** : `ofm heberger` se choisit un port avec `--port` ; dans la fenêtre, un port déjà pris au premier partage est remplacé par un
  autre, puis gardé.
- **Limites connues** : IPv4 seulement ; le délai d'absence repart de zéro quand l'hôte redémarre ; hôte et invités doivent avoir la même
  version ; un hôte malveillant peut envoyer à ses invités des écrans mal formés, qui fermeraient leur fenêtre.

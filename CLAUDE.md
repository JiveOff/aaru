# Genshin → Discord Rich Presence (écoute réseau passive)

Afficher sur Discord la région/zone actuelle dans Genshin Impact, en lisant les
paquets du jeu. Windows natif, Rust, petit binaire en ligne de commande.

## Règles du projet

- Lecture seule. Pas d'injection, pas de lecture mémoire, pas de proxy, pas de
  paquet modifié ou émis vers le jeu.
- Aucune donnée ne sort de la machine, à part l'activité envoyée au client
  Discord local.
- Les captures contiennent des données de session et de compte : `captures/`
  va dans `.gitignore` dès le premier commit. Ne jamais les committer.
- Claude Code tourne dans un terminal **normal**. La capture exige les droits
  admin : c'est Antoine qui lance le binaire dans un terminal admin séparé.
  Claude lit ensuite les fichiers de `captures/`.
- Une étape à la fois : ne pas coder la partie Discord avant d'avoir identifié
  le paquet de zone sur une vraie capture.

## Base technique

Lib de décodage : https://github.com/konkers/auto-artifactarium (MIT).
Point de départ vérifié : rev `971b063d65e1ab8a6a411f25422c7a01d4af783c` (7.3).
Exemple d'intégration : https://github.com/konkers/irminsul (MIT), surtout
`src/monitor.rs`, `src/capture/pktmon_backend.rs` et `keys/gi.json`.

- Trafic UDP, ports 22101 et 22102.
- Capture Windows : crate `pktmon` (0.6.2 dans Irminsul, feature `tokio`),
  donc pas besoin de Npcap.
- `GameSniffer::new().set_initial_keys(...)`, puis `receive_packet(bytes)`
  renvoie `GamePacket::Commands(Vec<GameCommand>)`.
- La capture doit démarrer **avant** la connexion au jeu, sinon la clé de
  session est introuvable. Si elle est perdue : relancer le jeu.
- Irminsul utilise la toolchain nightly et l'édition 2024.

### Pièges repérés en lisant le code

- `GameCommand.proto_data` contient l'en-tête (`PacketHead`) **suivi** du
  message. Le vrai message est `proto_data[header_len as usize..]`. Sans cette
  découpe, les champs des deux se mélangent.
- L'option « Log raw packets » d'Irminsul écrit `proto_data` sans `header_len`.
  Mieux vaut notre propre log.
- `GamePacket::Commands` n'indique pas le sens (client/serveur).

## Ce qu'on cherche

Noms issus de l'implémentation d'un serveur privé, **à confirmer sur le trafic
officiel**. Ses ID de commandes ne valent pas pour la 7.3 : ne pas les reprendre.

| Message | Contenu attendu | Usage |
|---|---|---|
| `EnterWorldAreaReq` / `Rsp` | `area_type` (1 ou 2 = niveau de zone), `area_id` | Région et sous-zone |
| `PlayerEnterSceneNotify` | scène, position | Donjon, Sérénithéière, etc. |
| `CombatInvocationsNotify` | déplacements d'entités | Plan B seulement |

Les ID de commandes et numéros de champs changent selon les versions.
Heuristique à tester : dans ce serveur, `Rsp` renvoie les mêmes `area_type` et
`area_id` que `Req`. Chercher donc, au passage d'une frontière, deux petits
messages rapprochés, d'ID différents, portant les deux mêmes varints.

## Étapes

### 1. Enregistreur
Binaire `record` : capture, déchiffre, écrit une ligne JSON par commande dans
`captures/<date>.jsonl` : horodatage, `command_id`, `header_len`, taille,
message en base64 (sans l'en-tête). Touche Entrée = ligne « marqueur ».

Fini quand : une session, de la connexion à quelques minutes de jeu, est
déchiffrée sans erreur de clé.

### 2. Identification
Scénario joué par Antoine, avec un marqueur à chaque action :
1. lancer `record` en admin, puis le jeu, puis se connecter ;
2. rester immobile 30 s (bruit de fond) ;
3. passer à pied une frontière Mondstadt ↔ Liyue, aller-retour, trois fois ;
4. se téléporter dans une autre région ;
5. entrer dans un donjon et en sortir.

Binaire ou script `analyze` : décoder les protobuf sans schéma et classer les
commandes présentes autour des marqueurs mais absentes du bruit de fond.

Fini quand : le même ID de zone revient à chaque passage du même côté.

### 3. Table des zones
Associer `area_id` → nom dans un fichier de données éditable. Une zone inconnue
est affichée comme « Teyvat » et son ID est journalisé.

### 4. Discord
Client RPC local (crate à choisir après vérification de sa maintenance).
Créer l'application sur le portail développeur Discord : c'est Antoine qui le
fait et qui fournit le Client ID. N'envoyer une mise à jour que si la zone
change, et effacer l'activité à la fermeture du jeu.

### 5. Résistance aux patchs
Mettre ID de commandes et numéros de champs dans un fichier de config.
Automatiser l'heuristique de l'étape 2 si elle s'est révélée fiable.

## Contribution amont

Irminsul demande une relecture humaine de tout code généré, sa mention
explicite et un trailer `Assisted-by:`. Les agents autonomes y sont interdits :
ne pas ouvrir de PR ou d'issue là-bas.

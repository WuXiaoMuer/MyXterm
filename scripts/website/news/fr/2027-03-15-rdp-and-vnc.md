---
title: RDP et VNC : le client du système et le nouveau mode en onglet
slug: rdp-and-vnc
publish: 2027-03-15
summary: Les sessions RDP et VNC s’ouvrent dans le client du système, sans lui passer de mot de passe. RDP peut aussi s’ouvrir dans un onglet, en mode expérimental.
source: b12888da9dde
---

Qui administre des serveurs gère rarement du Linux seul. MyXterm enregistre les sessions RDP et VNC à côté des sessions SSH, et depuis le 27 novembre 2026 il sait les ouvrir ([5c7f4b9](https://github.com/adramelech/MyXterm/commit/5c7f4b9)). Par défaut, elles s’ouvrent dans le client de votre système. Depuis le 28 novembre 2026, une session RDP peut aussi s’ouvrir dans un onglet MyXterm, en option expérimentale. Voici les deux.

## Par défaut : le client de votre système

RDP et VNC sont des tuiles dans l’éditeur de session : hôte, port, nom d’utilisateur RDP, plein écran et confiance à la première utilisation pour FreeRDP. Elles ont leurs propres icônes dans la barre latérale, sur les cartes Hosts et dans la palette. En ouvrir une lance le client de la plateforme :

| | RDP | VNC |
|---|---|---|
| macOS | Windows App via un fichier `.rdp` temporaire ; FreeRDP de Homebrew si aucune application Microsoft n’est installée | Partage d’écran (`vnc://`) |
| Windows | `mstsc.exe` | TigerVNC, RealVNC, TightVNC ou UltraVNC |
| Linux | Remmina ou FreeRDP | `vncviewer` ou Remmina |

Un bandeau indique quel client s’est ouvert, ou pourquoi aucun n’a pu, avec ce qu’il faut installer.

**Aucun mot de passe n’est jamais écrit ni transmis au client.** Le fichier `.rdp` ne contient que l’adresse, le nom d’utilisateur et le mode d’écran. Il se trouve dans un dossier privé (0700, le fichier 0600) et est supprimé après le lancement. Chaque lancement a son propre dossier et le fichier porte le nom de la session, si bien que le titre de la fenêtre distante affiche le nom de la session ([86c81bb](https://github.com/adramelech/MyXterm/commit/86c81bb)). Les sessions de production demandent une seconde ouverture.

Un réglage facultatif « via SSH » établit une redirection locale à travers une session SSH enregistrée, avec le moteur de tunnels, et fait pointer le client vers `127.0.0.1`.

Sur le Mac de développement, Partage d’écran et Windows App ont démarré avec les bonnes adresses, et le fichier `.rdp` avait disparu 22 secondes après le lancement. Au 28 novembre 2026, les lancements sous Windows et Linux et le chemin « via SSH » complet ne sont couverts que par des tests unitaires des arguments générés, sans vérification sur de vraies machines.

## Nouveau : RDP dans un onglet MyXterm (expérimental)

Le [mode en onglet](/news/rdp-in-a-tab) affiche le bureau Windows dans son propre onglet, avec la même bande d’identité et les mêmes règles de clavier qu’un volet SSH. Il est désactivé par défaut : activez-le dans **Settings → Remote desktop → "Open RDP sessions in a tab"**, ou session par session avec **"Open in: MyXterm tab"**. VNC s’ouvre toujours dans le client du système.

- Le protocole est pris en charge par [IronRDP](https://github.com/Devolutions/IronRDP) dans un processus auxiliaire distinct par onglet, si bien qu’un serveur défaillant ne coûte qu’un onglet.
- MyXterm vérifie lui-même le certificat du serveur. À la première connexion, vous le voyez avec son empreinte SHA-256 avant que quoi que ce soit ne soit envoyé ; il est ensuite épinglé, et un certificat modifié est un arrêt net.
- Le mot de passe n’est demandé qu’après l’acceptation du certificat, et uniquement dans le cadre de l’authentification au niveau du réseau (NLA), exigée par défaut.
- Testé en CI contre xrdp, et à la main depuis macOS vers Windows Server 2022 le 28 novembre 2026 ; deux bugs de clavier trouvés à cette occasion sont en cours de correction. Pas encore testé : l’onglet sur les bureaux Windows et Linux.
- Pas encore là : presse-papiers, partage de disques et d’imprimantes, son, plusieurs écrans, RD Gateway, reconnexion automatique, et l’onglet à travers un tunnel SSH (une session tunnelisée s’ouvre dans le client du système).

Pour le reste, le client du système est à un clic.

---
title: Les premiers utilisateurs essaient MyXterm. Voici leurs demandes
slug: first-user-feedback-and-plans
publish: 2026-12-02
kind: announcement
summary: RDP intégré par défaut : corrigé. Copy on select, icône Mac, changement de mot de passe et étiquettes : en cours. Plus les résultats des tests RC et un plan.
source: fc05b2b763f2
---

Des personnes extérieures au projet utilisent désormais les préversions et nous écrivent dans [GitHub Discussions](https://github.com/adramelech/MyXterm/discussions). Six fils sont arrivés les 1er et 2 décembre 2026. Merci. Voici l’état au soir du 2 décembre.

## Ce que les testeurs ont demandé

| Demande | Statut |
|---|---|
| Ouvrir les sessions RDP sur Mac sans l’application de Microsoft ([#89](https://github.com/adramelech/MyXterm/discussions/89)) | **Corrigé** dans [#93](https://github.com/adramelech/MyXterm/pull/93) |
| Copy on select, comme dans PuTTY ([#90](https://github.com/adramelech/MyXterm/discussions/90)) | En cours, en revue ([#95](https://github.com/adramelech/MyXterm/pull/95)) |
| Icône vide dans le Dock sur le macOS le plus récent ([#88](https://github.com/adramelech/MyXterm/discussions/88)) | En cours, en revue ([#96](https://github.com/adramelech/MyXterm/pull/96)) |
| Changer ou oublier un mot de passe enregistré ([#87](https://github.com/adramelech/MyXterm/discussions/87)) | En cours |
| Vos propres étiquettes d’environnement à côté de PROD ([#86](https://github.com/adramelech/MyXterm/discussions/86)) | En cours |
| Un plugin Git ([#66](https://github.com/adramelech/MyXterm/discussions/66)) | Viendra avec le système de plugins, plus tard |

Nous n’écrivons « corrigé » qu’une fois la pull request fusionnée.

**RDP.** Sur un Mac, un testeur a ouvert une session RDP enregistrée et s’est vu demander d’installer Windows App, alors que MyXterm a son propre onglet RDP. Désormais, les sessions RDP s’ouvrent par défaut dans cet onglet. **Settings → Remote desktop → RDP client** bascule entre Built-in et System app, et chaque session a son propre choix **Open in**. Deux limites demeurent : une session via un tunnel SSH exige toujours l’application du système, et le VNC s’ouvre encore dans la visionneuse du système. Le changement arrivera avec la prochaine préversion.

**En cours.** Copy on select devient un réglage, désactivé par défaut, avec en option le collage par bouton de souris ; le collage dans une session PROD demande toujours confirmation. La nouvelle icône adopte le format qu’attendent les versions récentes de macOS. Nous développons sous macOS 26 et n’avons pas vu l’icône vide nous-mêmes : nous demanderons à l’auteur du fil de confirmer. **Change password** et **Forget password** arrivent dans l’éditeur de session et la fenêtre Credentials. Les étiquettes personnalisées (DEV, QA, DR, le nom d’un client) reçoivent leur propre couleur et, en option, un indicateur « comme la production » avec les mêmes confirmations que PROD. En attendant les plugins, `git`, `lazygit` et `tig` fonctionnent dans n’importe quel onglet.

## Ce qu’ont trouvé les tests de la version candidate

Le premier build de version candidate a subi des tests manuels indépendants sous macOS, Windows et Linux. Ils ont révélé de vrais problèmes, et RC1 ne sortira pas avec eux :

- Sous macOS, enregistrer un identifiant pouvait figer l’application.
- **Remember password** ne fonctionnait pas toujours.
- Un des chemins de collage vers une session PROD contournait la protection du collage.
- Les paquets Linux portables plantaient au démarrage.
- Un onglet RDP ne se redessinait pas toujours après un redimensionnement.

Aucun n’est encore corrigé.

## Téléchargements Mac signés : en cours

MyXterm dispose désormais d’un compte Apple Developer et d’un certificat Developer ID. La signature et la notarisation dans la CI sont en revue ([#98](https://github.com/adramelech/MyXterm/pull/98)). Dès le premier build après cette fusion, les téléchargements Mac seront signés avec Developer ID et notarisés par Apple, et s’ouvriront sans l’avertissement « endommagé » ou « développeur non identifié ». Nous n’utiliserons pas le Mac App Store : son bac à sable bloque les shells, ssh-agent, les ports série et `~/.ssh`. Nous prévoyons plutôt Homebrew.

## La suite, et quand

Tout ceci est **prévu**. Les dates sont approximatives, et les dates peuvent bouger.

| Quand (environ) | Quoi |
|---|---|
| Décembre 2026 | **RC1**, après les correctifs ci-dessus et la nouvelle icône Mac. |
| Décembre 2026 ou janvier 2027 | **RC2**, pour tester les avis de mise à jour signés dans l’application. Les clés du propriétaire pour signer les mises à jour sont désormais intégrées ([#94](https://github.com/adramelech/MyXterm/pull/94)), et RC1 pourra apprendre que RC2 existe. |
| 1er trimestre 2027 | Le Microsoft Store ; Homebrew pour macOS. |
| 2027 | Le système de plugins (et Git avec lui), un écran pour le coffre, le VNC intégré. |

La [feuille de route](/roadmap) reprend le même plan.

## Dites-nous ce qui manque

Vous avez essayé une préversion ? Dites-nous ce qui a cassé ou manque dans [GitHub Discussions](https://github.com/adramelech/MyXterm/discussions). Masquez les noms d’hôtes et adresses sur vos captures d’écran.

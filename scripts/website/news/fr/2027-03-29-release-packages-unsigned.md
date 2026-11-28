---
title: Des paquets pour chaque système, et pourquoi ils ne sont pas encore signés
slug: release-packages-unsigned
publish: 2027-03-29
summary: Le workflow de release produit des paquets .deb, .rpm, AppImage, .dmg et .msi avec un seul SHA256SUMS. Aucun n’est encore signé : pourquoi, et le plan.
source: 10ea9aafcf84
---

Depuis le 28 novembre 2026, le workflow de release de MyXterm produit de vrais paquets installables, pas seulement des fichiers zip ([503740a](https://github.com/adramelech/MyXterm/commit/503740a)). Ils sont tous non signés, et cet article explique pourquoi.

## Ce qui est produit

À partir d’une seule exécution de `release-build.yml`, avec le profil `release` et l’optimisation complète à l’édition des liens :

| Système | Fichiers |
|---|---|
| Linux x86_64 | `.tar.gz`, `.deb`, `.rpm`, AppImage |
| macOS Apple silicon | `.zip` et `.dmg` (MyXterm.app avec un lien vers Applications) |
| Windows x86_64 | `.zip` et `.msi` (installation pour toute la machine avec une entrée dans le menu Démarrer) |

Un seul fichier `SHA256SUMS` les couvre tous. Sous Linux, il y a une entrée de bureau et des métadonnées AppStream, et la fenêtre annonce l’identifiant `org.myxterm.MyXterm` pour que les docks la regroupent avec son lanceur ([d2ab4b7](https://github.com/adramelech/MyXterm/commit/d2ab4b7)). Les versions de release affichent la version du tag dans `--version`, la page About et l’Info.plist de macOS. Les outils d’empaquetage sont épinglés à des versions exactes, et l’outil AppImage et son runtime sont vérifiés par rapport à des sommes SHA-256 enregistrées avant usage.

Le workflow teste aussi ce qu’il produit sur les runners de CI. Il vérifie les métadonnées des `.deb` et `.rpm`, lance l’AppImage avec `--version`, monte le `.dmg` et lance l’application qu’il contient, et installe, lance puis désinstalle le MSI. Une exécution manuelle le 28 novembre [a réussi](https://github.com/adramelech/MyXterm/actions/runs/46162473662). Un correctif le même jour a retiré des dépendances de bibliothèques en double que les outils `.deb` et `.rpm` détectent déjà ([9d1aa43](https://github.com/adramelech/MyXterm/commit/9d1aa43)).

Pousser un tag `v*` aboutit à une préversion en **brouillon** qui reste privée jusqu’à ce qu’elle soit relue et publiée à la main. Une exécution manuelle ne publie rien. Le fonctionnement de l’ensemble est décrit dans le [guide de compilation](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/BUILD_GUIDE.md).

Au 28 novembre 2026, aucun tag `v*` n’existe, il n’y a donc pas de release de MyXterm. Les préversions sur GitHub Releases sont des versions de test de la CI et le disent.

## Pourquoi pas de signature

Sous Windows, SmartScreen affiche « Windows protected your PC » et « Unknown publisher » pour un programme non signé. Sur macOS, Gatekeeper refuse d’ouvrir une application téléchargée tant que vous ne l’avez pas autorisée dans Réglages Système > Confidentialité et sécurité. Seule une signature par un certificat reconnu par le système supprime ces avertissements, et chaque façon d’en obtenir une demande l’identité du mainteneur, et pour Apple un abonnement payant. La signature est donc une étape que le mainteneur doit franchir ; la CI ne peut pas le faire seule.

Le plan est consigné dans [SIGNING.md](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/release/SIGNING.md) :

- **Windows :** SignPath Foundation, qui signe gratuitement les projets open source. La demande a été déposée le 28 novembre 2026. Un paquet Microsoft Store et winget sont aussi prévus, et un générateur de manifeste winget existe déjà ([0747db9](https://github.com/adramelech/MyXterm/commit/0747db9)).
- **macOS :** un certificat Developer ID et la notarisation Apple.
- **Linux :** aucun verrou. Des dépôts apt et dnf signés et Flathub sont possibles plus tard.

Les étapes de signature en CI sont décrites dans ce document. Elles s’activeront dès que les certificats existeront.

D’ici là, la page de téléchargement présente les préversions comme « Download unsigned preview », et chaque préversion sur GitHub Releases est accompagnée d’un fichier `SHA256SUMS` pour vérifier le téléchargement. « More info > Run anyway » sous Windows, ou « Open Anyway » sur macOS, convient pour une préversion que vous avez vérifiée. Ne désactivez pas SmartScreen ou Gatekeeper pour lancer MyXterm, et n’utilisez pas une préversion sur des hôtes de production.

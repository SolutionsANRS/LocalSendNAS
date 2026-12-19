<p align="center">
  <img src="assets/logo-256.png" width="112" alt="LocalSendNAS">
</p>

<h1 align="center">LocalSendNAS</h1>

<p align="center">
  Faites de votre NAS Synology un récepteur <a href="https://localsend.org">LocalSend</a> permanent.<br>
  Envoyez photos, vidéos et documents depuis l'application LocalSend officielle de n'importe quel appareil : ils arrivent directement sur le NAS.
</p>

<p align="center">
  <a href="https://github.com/SolutionsANRS/LocalSendNAS/releases/latest/download/LocalSendNAS-armv7-dsm7.spk"><img src="https://img.shields.io/badge/T%C3%A9l%C3%A9charger%20pour%20DS216-DSM%207-0e7c86?style=for-the-badge&logo=synology&logoColor=white" alt="Télécharger pour DS216 (DSM 7)" height="44"></a>
  &nbsp;
  <a href="docs/telecharger.md"><img src="https://img.shields.io/badge/Autres%20mod%C3%A8les-DSM%206.2%2C%20ARMv8%2C%20Intel%2FAMD-5a6b7b?style=for-the-badge&logo=synology&logoColor=white" alt="Autres modèles de NAS" height="44"></a>
  &nbsp;
  <a href="TUTORIEL.md"><img src="https://img.shields.io/badge/Tutoriel-pas%20%C3%A0%20pas-f59e0b?style=for-the-badge&logo=bookstack&logoColor=white" alt="Tutoriel pas à pas" height="44"></a>
</p>

<p align="center"><sub>Le bouton vert télécharge directement le fichier <code>.spk</code> de la dernière version (DS216, DS216j, DS218j, DS116… sous DSM 7). À installer dans DSM : <b>Centre de paquets → Installation manuelle</b>.</sub></p>

---
LocalSendNAS est un paquet Synology natif (SPK) : un seul programme de quelques mégaoctets, sans Docker, sans PC allumé, sans service en ligne. Le NAS apparaît dans la liste des appareils de LocalSend sur iPhone, Android, Windows, macOS et Linux, comme n'importe quel autre appareil du réseau local. **Les applications LocalSend ne sont pas modifiées.**

## Fonctionnalités

- **Compatible avec les applications LocalSend officielles** (protocole v2, HTTPS, découverte multicast, code PIN). Aucune extension propriétaire du protocole.
- **Plusieurs destinations** : chaque dossier activé apparaît comme un appareil LocalSend distinct (« NAS - Photos », « NAS - Documents »…). Chacun a sa propre identité, son port, ses règles et ses statistiques.
- **Règles par destination** : acceptation automatique ou manuelle, code PIN, appareils autorisés, types de fichiers, taille maximale, quota, classement automatique (année, mois, date de prise de vue, expéditeur, type).
- **Aucune perte de données** : réception en flux continu dans des fichiers temporaires, contrôle de la somme SHA-256 quand l'appareil la fournit, jamais d'écrasement silencieux. En cas de doublon, renommage `IMG (1).jpg`, doublons identiques ignorés, ou question posée à l'administrateur.
- **Interface web** en français (anglais disponible), thème clair ou sombre :
  - interface pensée pour le smartphone, utilisable aussi sur ordinateur ;
  - accueil : état, derniers transferts, statistiques ;
  - fichiers du NAS, avec menu « Activer la réception LocalSend » sur les dossiers ;
  - galerie photos et vidéos ;
  - transferts en temps réel, appareils autorisés, paramètres, mises à jour et diagnostics.
- **Appareils** : confiance, confirmation obligatoire ou blocage. L'identité d'un appareil est son empreinte de certificat, jamais son nom ni son adresse IP.
- **Mises à jour signées** depuis les GitHub Releases de ce dépôt (canaux Stable et Bêta). Le manifeste est signé en Ed25519 et chaque paquet est contrôlé par SHA-256. L'installation passe par le Centre de paquets de DSM, sans contourner ses protections.
- **Sécurité** :
  - service exécuté sans les droits root ;
  - mots de passe hachés avec Argon2id ;
  - protection CSRF et contre la force brute ;
  - écriture limitée au dossier de chaque destination ;
  - aucune télémétrie, aucun port ouvert sur Internet, pas d'UPnP.

## Compatibilité

| NAS | Processeur | DSM 7.x | DSM 6.2 |
|---|---|---|---|
| DS216, DS216j, DS218j, DS116, DS416… (armada38x, armada375, alpine, monaco) | ARMv7 32 bits | paquet `armv7-…-dsm7` | paquet `armv7-…-dsm6` |
| DS218, DS418, DS220j, DS120j… (rtd1296, rtd1619, armada37xx) | ARMv8 64 bits | paquet `aarch64-…-dsm7` | paquet `aarch64-…-dsm6` |
| Modèles Intel / AMD (« + », xs, Celeron, Ryzen…) | x86_64 | paquet `x86_64-…-dsm7` | paquet `x86_64-…-dsm6` |

État des vérifications, sans rien annoncer de plus que ce qui a été vérifié :

- **Compilation** : vérifiée pour les trois architectures (binaires Linux statiques musl). La CI de publication exécute en plus chaque binaire, sous QEMU pour ARM.
- **Tests automatisés** : exécutés sous Windows et Linux x86_64.
- **Fonctionnement sur un vrai NAS** : **pas encore vérifié**, ni sur DS216 ni sur un autre modèle. La procédure de validation à suivre est décrite dans [docs/tests.md](docs/tests.md).

Le DSM 6.2 est pris en charge avec des limites, détaillées dans [docs/limitations.md](docs/limitations.md).

## Installation rapide

> **Première fois ?** Suivez le [tutoriel pas à pas](TUTORIEL.md) : publication de la version sur GitHub, installation sur le NAS, mises à jour.


1. Cliquez sur le bouton **Télécharger** en haut de cette page, ou choisissez votre modèle sur la [page de téléchargement](docs/telecharger.md).
2. Dans DSM : **Centre de paquets → Installation manuelle** → choisissez le fichier.
3. Ouvrez **LocalSendNAS** depuis le menu principal de DSM (ou `http://<ip-du-nas>:53380`) et suivez l'assistant de premier démarrage.
4. Sur votre téléphone, ouvrez LocalSend : le NAS apparaît dans **Envoyer**.

Guide complet, permissions des dossiers et pare-feu : [docs/installation.md](docs/installation.md).

## Documentation

| Document | Contenu |
|---|---|
| [Installation](docs/installation.md) | Choix du paquet, installation, permissions, pare-feu, désinstallation |
| [Utilisation](docs/utilisation.md) | Assistant, destinations, fichiers, photos, transferts, appareils, paramètres |
| [Destinations multiples](docs/destinations-multiples.md) | Fonctionnement des appareils LocalSend virtuels, preuve de concept |
| [Mises à jour](docs/mises-a-jour.md) | Canaux, vérifications, source de paquets DSM, restauration |
| [Publication d'une version](docs/publication.md) | Clés de signature, secrets GitHub, tag, dépôt privé |
| [Développement](docs/developpement.md) | Mode développement, scripts, architecture du code |
| [Tests](docs/tests.md) | Tests automatisés et tests sur matériel réel |
| [Sécurité](SECURITY.md) | Modèle de sécurité, signalement d'une faille |
| [Limitations](docs/limitations.md) | Ce qui n'est pas possible, et les alternatives |
| [Dépannage](docs/depannage.md) | Le NAS n'apparaît pas, transfert refusé, journaux |
| [Performances](docs/performances.md) | Mesures réelles et méthode de mesure |

## Développement

```bash
scripts/dev.sh                       # Linux / macOS : backend en mode démo + interface (http://localhost:5173)
powershell -File scripts\dev.ps1     # Windows
scripts/build.sh armv7               # paquets SPK pour DS216 (nécessite Zig + cargo-zigbuild)
```

Backend en Rust (Axum, rustls, SQLite), interface en React + TypeScript (Vite), embarquée dans le binaire. Détails : [docs/developpement.md](docs/developpement.md).

## Licence

MIT, voir [LICENSE](LICENSE). LocalSendNAS est un projet indépendant : il n'est affilié ni au projet LocalSend ni à Synology Inc.

# Tutoriel : de GitHub à votre NAS, pas à pas

> **Pressé ?** Téléchargez directement le fichier pour DS216 sous DSM 7, puis allez à l'étape [C2. Installer](#c2-installer) :
>
> <a href="https://github.com/SolutionsANRS/LocalSendNAS/releases/latest/download/LocalSendNAS-armv7-dsm7.spk"><img src="https://img.shields.io/badge/T%C3%A9l%C3%A9charger%20pour%20DS216-DSM%207-0e7c86?style=for-the-badge&logo=synology&logoColor=white" alt="Télécharger pour DS216 (DSM 7)" height="40"></a>
>
> Autre modèle ou DSM 6.2 : [tous les boutons de téléchargement](docs/telecharger.md).

Ce guide explique, dans l'ordre :

- **A.** préparer le dépôt GitHub (une seule fois) ;
- **B.** publier une version (créer les paquets à installer) ;
- **C.** installer LocalSendNAS sur le NAS ;
- **D.** recevoir les mises à jour automatiquement ;
- **E.** publier les versions suivantes.

Aucune ligne de commande n'est nécessaire, sauf mention contraire : tout se fait dans le navigateur.

---

## Méthode la plus simple : publier depuis le PC de développement

La version **1.0.0 est déjà publiée** : passez directement à la partie **[C. Installer sur le NAS](#c-installer-sur-le-nas)**. Le bouton de téléchargement s'y trouve.

Pour les versions suivantes, le plus simple est de les publier depuis le PC qui contient la clé de signature (`D:\LocalSendNAS`), sans rien configurer sur GitHub :

```powershell
& "C:\Program Files\Git\bin\bash.exe" scripts/release-local.sh
```

Ce script teste le code, fabrique les 6 paquets, signe le manifeste avec la clé locale (jamais envoyée sur GitHub) et publie la version. Il suffit d'avoir mis à jour le numéro de version et le CHANGELOG avant (partie E, étapes 1 et 2).

Les parties A et B décrivent l'autre méthode : faire publier les versions par GitHub Actions, depuis n'importe où.

## A. Préparer le dépôt GitHub (une seule fois, pour publier avec GitHub Actions)

Les NAS n'installent que les mises à jour **signées** par votre clé. La clé publique est déjà dans le dépôt (`keys/update-signing.pub`). La **clé privée**, elle, n'est jamais publiée : il faut la confier à GitHub comme « secret », pour que GitHub puisse signer les versions.

### A1. Ajouter la clé privée comme secret

1. Sur le PC qui a servi au développement, ouvrez le fichier `D:\LocalSendNAS\.secrets\update-signing.key` avec le Bloc-notes. Il contient une seule ligne de lettres et de chiffres.
2. Sur GitHub, ouvrez votre dépôt **LocalSendNAS** → onglet **Settings** → menu de gauche **Secrets and variables** → **Actions**.
3. Bouton **New repository secret** :
   - **Name** : `LSN_UPDATE_SIGNING_KEY`
   - **Secret** : collez la ligne copiée.
4. **Add secret**.
5. Gardez une copie de ce fichier en lieu sûr (gestionnaire de mots de passe, clé USB rangée).
   - Si vous la perdez, il faudra une nouvelle clé : les NAS déjà installés devront être mis à jour une fois à la main.
   - Ne l'envoyez jamais par e-mail et ne la mettez jamais dans le dépôt.

### A2. Vérifier que GitHub Actions est actif

Onglet **Actions** du dépôt : si GitHub demande d'activer les workflows, acceptez. Le workflow **CI** s'exécute à chaque modification du code ; une coche verte signifie que tout compile et que les tests passent.

---

## B. Publier une version (créer les paquets)

1. Onglet **Actions** → dans la liste de gauche, **Release** → bouton **Run workflow** (à droite).
2. Champ **Version à publier** : `1.0.0` → **Run workflow**.
3. Attendez la fin, environ 15 à 25 minutes. GitHub :
   - vérifie et teste le code ;
   - compile pour les trois types de processeurs ;
   - fabrique les paquets pour DSM 7 et DSM 6.2 ;
   - signe le tout et publie la version.
4. Le résultat apparaît dans **Releases** (colonne de droite de la page d'accueil du dépôt) → **LocalSendNAS 1.0.0**, avec :
   - 6 fichiers `.spk` (les paquets à installer) ;
   - `manifest.json` et `manifest.json.sig` (servent aux mises à jour automatiques) ;
   - `SHA256SUMS` (empreintes des fichiers).

Si une étape échoue (croix rouge), rien n'est publié. Cliquez sur l'étape en rouge pour lire l'erreur. La cause la plus fréquente est le secret `LSN_UPDATE_SIGNING_KEY` absent ou mal collé (étape A1).

---

## C. Installer sur le NAS

### C1. Télécharger le fichier

Cliquez sur **un seul** bouton, celui de votre NAS. Le fichier `.spk` se télécharge directement sur votre ordinateur, dans le dossier **Téléchargements**.

| Votre NAS | DSM 7 (le plus courant) | DSM 6.2 |
|---|---|---|
| **DS216**, DS216j, DS218j, DS116, DS416j… | <a href="https://github.com/SolutionsANRS/LocalSendNAS/releases/latest/download/LocalSendNAS-armv7-dsm7.spk"><img src="https://img.shields.io/badge/T%C3%A9l%C3%A9charger-DSM%207-0e7c86?style=for-the-badge&logo=synology&logoColor=white" alt="Télécharger ARMv7 DSM 7"></a> | <a href="https://github.com/SolutionsANRS/LocalSendNAS/releases/latest/download/LocalSendNAS-armv7-dsm6.spk"><img src="https://img.shields.io/badge/T%C3%A9l%C3%A9charger-DSM%206.2-5a6b7b?style=for-the-badge&logo=synology&logoColor=white" alt="Télécharger ARMv7 DSM 6.2"></a> |
| DS218, DS418, DS118, DS220j, DS223j… | <a href="https://github.com/SolutionsANRS/LocalSendNAS/releases/latest/download/LocalSendNAS-aarch64-dsm7.spk"><img src="https://img.shields.io/badge/T%C3%A9l%C3%A9charger-DSM%207-0e7c86?style=for-the-badge&logo=synology&logoColor=white" alt="Télécharger ARMv8 DSM 7"></a> | <a href="https://github.com/SolutionsANRS/LocalSendNAS/releases/latest/download/LocalSendNAS-aarch64-dsm6.spk"><img src="https://img.shields.io/badge/T%C3%A9l%C3%A9charger-DSM%206.2-5a6b7b?style=for-the-badge&logo=synology&logoColor=white" alt="Télécharger ARMv8 DSM 6.2"></a> |
| Intel / AMD : DS220+, DS920+, DS1621+… | <a href="https://github.com/SolutionsANRS/LocalSendNAS/releases/latest/download/LocalSendNAS-x86_64-dsm7.spk"><img src="https://img.shields.io/badge/T%C3%A9l%C3%A9charger-DSM%207-0e7c86?style=for-the-badge&logo=synology&logoColor=white" alt="Télécharger x86_64 DSM 7"></a> | <a href="https://github.com/SolutionsANRS/LocalSendNAS/releases/latest/download/LocalSendNAS-x86_64-dsm6.spk"><img src="https://img.shields.io/badge/T%C3%A9l%C3%A9charger-DSM%206.2-5a6b7b?style=for-the-badge&logo=synology&logoColor=white" alt="Télécharger x86_64 DSM 6.2"></a> |

**Pour votre DS216** : si vous ne savez pas quelle version de DSM vous avez, regardez dans DSM, **Panneau de configuration → Centre d'infos**, ligne « Version de DSM ». Elle commence par 7 ou par 6.

Un modèle absent du tableau ? Cherchez son processeur dans [docs/installation.md](docs/installation.md#quelle-architecture). Pas d'inquiétude en cas d'erreur : DSM refuse un paquet qui ne correspond pas.

### C2. Installer

1. Connectez-vous à DSM avec un compte administrateur.
2. **Centre de paquets** → bouton **Installation manuelle** (en haut à droite) → **Parcourir** → choisissez le `.spk` → **Suivant**.
3. DSM prévient que le paquet ne vient pas de Synology : c'est normal pour un paquet indépendant, confirmez.
   - Sous DSM 6.2, il faut d'abord autoriser les éditeurs tiers : **Centre de paquets → Paramètres → Général → Niveau de confiance → N'importe quel éditeur**.
4. Laissez cochée l'option de démarrage après l'installation → **Terminé**.

Sous DSM 7, DSM crée au passage le dossier partagé **LocalSend**, où les fichiers arriveront.

### C3. Premier démarrage

1. Menu principal de DSM (icône en haut à gauche) → **LocalSendNAS**, ou dans le navigateur : `http://ADRESSE-DU-NAS:53380`.
2. L'assistant s'ouvre :
   - créez le compte administrateur de LocalSendNAS (8 caractères minimum) ;
   - donnez un nom (« NAS » fait apparaître « NAS - LocalSend » dans l'application) ;
   - gardez le dossier proposé ;
   - choisissez si les envois sont acceptés automatiquement, ajoutez un code PIN si vous le souhaitez ;
   - gardez le canal **Stable**.
3. **Terminer la configuration** : l'accueil s'affiche et, dans **Paramètres → Destinations**, la destination doit être « À l'écoute ».

### C4. Premier envoi

Sur votre téléphone (même Wi-Fi que le NAS) : application **LocalSend** → **Envoyer** → choisissez une photo → touchez **NAS - LocalSend**. La photo arrive dans le dossier partagé **LocalSend**, et le transfert apparaît dans l'onglet **Transferts** de l'interface.

Le NAS n'apparaît pas ? Voir [docs/depannage.md](docs/depannage.md). En bref : même réseau, pare-feu DSM, isolation Wi-Fi.

### C5. Recevoir dans d'autres dossiers (facultatif)

Pour avoir par exemple « NAS - Photos » qui range dans le dossier `photo` :

1. **DSM → Panneau de configuration → Dossier partagé** → `photo` → **Modifier** → **Permissions**. Dans la liste déroulante, choisissez **Utilisateurs internes du système**, puis cochez **Lecture/Écriture** pour `localsendnas` → **Enregistrer**.
2. **LocalSendNAS → Fichiers** → bouton **•••** à droite du dossier → **Activer la réception LocalSend**, ou **Paramètres → Destinations → +**.

---

## D. Mises à jour automatiques sur le NAS

À faire une seule fois : **ajouter LocalSendNAS comme source de paquets** dans DSM.

1. LocalSendNAS → **Mises à jour** : l'adresse de la source est affichée, par exemple `http://192.168.1.20:53380/pkgsrc`. Copiez-la avec le bouton de copie.
2. DSM → **Centre de paquets** → **Paramètres** → onglet **Sources de paquets** → **Ajouter** :
   - **Nom** : `LocalSendNAS`
   - **Emplacement** : l'adresse copiée
   - **OK**.
3. Facultatif, pour que DSM installe tout seul : **Centre de paquets → Paramètres → Mises à jour automatiques** → activez-les pour tous les paquets, ou pour LocalSendNAS.

Ensuite, à chaque nouvelle version publiée (partie E) :

1. LocalSendNAS la détecte (bandeau, page **Mises à jour**, toutes les 24 h, ou bouton **Rechercher une mise à jour**).
2. **Télécharger la mise à jour** : le paquet est téléchargé et sa signature vérifiée.
3. **Installer la mise à jour** : LocalSendNAS fait une sauvegarde, attend qu'aucun transfert ne soit en cours, puis présente la version à DSM.
4. **Centre de paquets** → LocalSendNAS → **Mettre à jour**. DSM le fait lui-même si les mises à jour automatiques sont activées.

Vos réglages, vos destinations et vos fichiers sont conservés.

> Pourquoi ce détour par le Centre de paquets ? DSM interdit à une application de se réinstaller elle-même. LocalSendNAS respecte cette protection au lieu de la contourner.

Sans source de paquets, on peut aussi télécharger le `.spk` (bouton **Télécharger le paquet SPK**, ou page Releases), puis l'installer par **Installation manuelle** par-dessus l'ancienne version.

Dans les paramètres de LocalSendNAS :

- **Mode automatique** : la recherche et le téléchargement se font seuls ;
- **Canal Bêta** : pour recevoir aussi les préversions.

---

## E. Publier une nouvelle version

Quand le code a été modifié et que vous voulez le distribuer :

1. Changez le numéro de version (par exemple `1.0.1`) dans **deux fichiers**, en les modifiant directement sur GitHub (icône crayon) :
   - `backend/Cargo.toml` : ligne `version = "1.0.1"` (la première du fichier) ;
   - `frontend/package.json` : ligne `"version": "1.0.1"`.
2. Dans `CHANGELOG.md`, ajoutez sous `## [Non publié]` une section :

   ```markdown
   ## [1.0.1]

   ### Corrigé
   - Description de ce qui change.
   ```

   Ce texte devient les notes de version affichées sur le NAS.
3. **Actions → Release → Run workflow** → version `1.0.1`.

Règles de numérotation :

- `1.0.1` pour une correction, `1.1.0` pour une nouveauté, `2.0.0` pour un changement majeur ;
- `1.1.0-beta.1` pour une préversion : elle n'est proposée qu'aux NAS réglés sur le canal Bêta, jamais sur Stable ;
- on ne peut pas republier un numéro déjà publié.

Pour un développeur, l'équivalent en ligne de commande est `git tag v1.0.1 && git push origin v1.0.1`.

---

## Désinstaller

**Centre de paquets → LocalSendNAS → Désinstaller.**

- Les fichiers reçus ne sont **jamais** supprimés.
- Les réglages sont conservés pour une réinstallation, sauf si vous cochez la case de suppression dans l'assistant.

## Aller plus loin

- [Guide d'utilisation complet](docs/utilisation.md)
- [Installation détaillée, pare-feu, code d'accès oublié](docs/installation.md)
- [Fonctionnement des mises à jour](docs/mises-a-jour.md)
- [Dépannage](docs/depannage.md)
- [Tests à faire sur le NAS](docs/tests.md#tests-nécessitant-du-matériel-réel) : merci de noter ce qui fonctionne ou non sur votre DS216 ; c'est la première installation réelle.

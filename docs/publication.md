# Publier une version

Les Releases sont construites et publiées **uniquement par GitHub Actions** (`.github/workflows/release.yml`), au moment où un tag de version est poussé. Rien n'est publié automatiquement depuis une branche.

## Préparation (une seule fois)

### 1. Clé de signature des mises à jour

Les NAS n'acceptent que les manifestes signés par la clé du projet.

- **Clé publique** : `keys/update-signing.pub`. Elle est versionnée dans le dépôt et compilée dans le programme.
- **Clé privée** : générée en même temps, dans `.secrets/update-signing.key`. Ce dossier est **exclu de Git** (`.gitignore`).

Pour régénérer une paire (par exemple en cas de fuite) :

```sh
cargo run --manifest-path backend/Cargo.toml --bin lsn-release -- keygen .secrets/update-signing.key keys/update-signing.pub
```

> Changer de clé rend les NAS déjà installés incapables de vérifier les nouvelles versions. Il faudra les mettre à jour une fois manuellement avec un paquet contenant la nouvelle clé publique.

### 2. Secret GitHub

1. Dépôt GitHub → **Settings → Secrets and variables → Actions → New repository secret**.
2. Nom : `LSN_UPDATE_SIGNING_KEY` ; valeur : le contenu de `.secrets/update-signing.key` (une ligne en base64).
3. Conservez ensuite une copie de la clé privée hors de l'ordinateur, par exemple dans un gestionnaire de mots de passe. Ne l'envoyez jamais par e-mail ou par messagerie, et ne la committez jamais.

Optionnel mais conseillé : **Settings → Environments → New environment** nommé `release`, avec des *required reviewers*. Le workflow de publication attend alors une approbation manuelle avant de signer et de publier, et le secret peut être rattaché à cet environnement plutôt qu'au dépôt.

### 3. Permissions du workflow

Le workflow ne demande que `contents: read`, sauf pour l'étape finale de publication (`contents: write`). Il utilise le `GITHUB_TOKEN` fourni par GitHub : **aucun jeton personnel** n'est nécessaire ni stocké dans le code.

## Publier

1. Mettez la même version dans `backend/Cargo.toml` et `frontend/package.json`, par exemple `1.1.0`.
2. Ajoutez la section `## [1.1.0]` dans `CHANGELOG.md`. Elle sert de notes de version.
3. Committez, puis créez et poussez le tag :

   ```sh
   git tag v1.1.0
   git push origin v1.1.0
   ```

4. Le workflow vérifie que le tag, `Cargo.toml`, `package.json` et le CHANGELOG concordent. Il exécute ensuite les contrôles et les tests, compile pour ARMv7, ARMv8 et x86_64, teste chaque binaire (sous QEMU pour ARM), construit les SPK DSM 7 et DSM 6.2, génère et signe le manifeste, **vérifie la signature avec la clé publique du dépôt**, puis publie la Release avec :
   - `LocalSendNAS-<arch>-<version>-dsm7.spk` et `…-dsm6.spk` (6 paquets) ;
   - `manifest.json` et `manifest.json.sig` ;
   - `SHA256SUMS`.

Si une étape échoue, rien n'est publié.

## Préversions (canal Bêta)

Un tag `v1.2.0-beta.1` (ou `-rc.1`, `-alpha.1`) produit une Release marquée **pre-release**. Elle n'est proposée qu'aux NAS réglés sur le canal **Bêta**.

Numéro de build Synology : `majeur×1 000 000 + mineur×10 000 + correctif×100 + rang`. Le rang vaut N pour alpha.N, 20+N pour beta.N, 60+N pour rc.N et 99 pour la version finale. Ainsi `1.2.0-beta.1` (1020021) précède bien `1.2.0` (1020099) pour DSM.

## Dépôt privé

Les NAS doivent pouvoir lire les Releases. Créez un *fine-grained personal access token* limité à ce dépôt avec la permission **Contents : Read-only**, et saisissez-le dans **Paramètres → Recherche de mises à jour → Jeton GitHub** de chaque NAS. Ce jeton n'est jamais intégré au code ni au frontend.

## Construire localement (pour tester avant de tagger)

```sh
scripts/build.sh armv7    # nécessite Node.js, Rust, Zig et cargo-zigbuild
```

Les paquets sont produits dans `dist/`. Ils ne sont pas signés : on les installe manuellement, ce qui suffit pour tester.

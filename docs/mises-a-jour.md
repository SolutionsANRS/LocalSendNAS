# Mises à jour

## Source

Les mises à jour viennent **uniquement** des GitHub Releases du dépôt configuré dans **Paramètres → Recherche de mises à jour → Dépôt GitHub** (format `propriétaire/dépôt`). Les paquets publiés par la CI ont pour valeur par défaut le dépôt d'où ils ont été construits.

Pour un **dépôt privé**, renseignez un jeton GitHub à permissions minimales :

- *fine-grained token* limité à ce seul dépôt ;
- permission **Contents : Read-only**, et rien d'autre.

Ce jeton reste sur le NAS : il n'est jamais renvoyé à l'interface ni inclus dans les exports ou les diagnostics. Pour un dépôt public, aucun jeton n'est nécessaire.

## Canaux et modes

| Canal | Versions proposées |
|---|---|
| **Stable** (par défaut) | Versions finales uniquement (`1.2.3`). Une préversion n'est **jamais** proposée sur ce canal. |
| **Bêta** | Versions finales et préversions (`1.3.0-beta.1`, `-rc.1`…) |

| Mode | Comportement |
|---|---|
| Manuel | Aucune recherche automatique : bouton **Rechercher une mise à jour** |
| Notification (par défaut) | Recherche périodique (toutes les 24 h par défaut), bandeau dans l'interface |
| Automatique (désactivé par défaut) | Recherche, téléchargement et vérification automatiques ; la version est mise à disposition de DSM (voir plus bas) |

## Vérifications

Avant de proposer une version :

1. **Signature** : le manifeste `manifest.json` de la Release doit être signé (`manifest.json.sig`, Ed25519) par la clé du projet. La clé publique est compilée dans le programme ; une Release sans signature valide est ignorée.
2. **Cohérence** : la version du manifeste doit correspondre au tag de la Release, et un manifeste plus ancien que le dernier déjà vu est refusé (protection contre le rejeu).
3. **Pas de rétrogradation**, sauf si l'option est activée explicitement dans les paramètres.
4. **Compatibilité** : architecture, plateforme et version de DSM du NAS. La version minimale requise (`min_upgrade_from`) est respectée.
5. **Téléchargement** : contrôle de l'espace libre, puis du SHA-256, du MD5 et de la taille du paquet.

Avant l'installation :

6. **Aucun transfert en cours** : la réception est suspendue (mode maintenance, 30 minutes maximum) le temps de l'opération.
7. **Sauvegarde** de la configuration et de la base (dossier `backups`, 10 dernières conservées).

## Installation : pourquoi via le Centre de paquets

DSM n'autorise pas un paquet à se remplacer lui-même, et LocalSendNAS ne contourne pas cette protection (pas de droits root, pas d'appel détourné à `synopkg`). La mise à jour passe donc par le **Centre de paquets**, de l'une de ces deux façons.

### 1. Source de paquets locale (recommandé)

LocalSendNAS publie la version téléchargée et vérifiée à l'adresse `http://<ip-du-nas>:53380/pkgsrc`, au format attendu par DSM. À faire une seule fois :

1. **Centre de paquets → Paramètres → Sources de paquets → Ajouter**.
2. Nom : `LocalSendNAS` ; emplacement : `http://<ip-du-nas>:53380/pkgsrc` (adresse affichée et copiable sur la page **Mises à jour**).

Ensuite, quand une version est prête, cliquez sur **Installer la mise à jour** dans LocalSendNAS (ce qui la met à disposition de DSM), puis sur **Mettre à jour** dans le Centre de paquets. Si les mises à jour automatiques de DSM sont activées pour les paquets, DSM l'installe lui-même.

La source ne propose que le paquet **déjà vérifié** par LocalSendNAS (signature, SHA-256). Elle est servie localement, sans Internet.

### 2. Installation manuelle

Le bouton **Télécharger le paquet SPK** de la page Mises à jour fournit le paquet vérifié. Installez-le ensuite par **Centre de paquets → Installation manuelle**.

## En cas de problème

- Si le service ne redémarre pas après une mise à jour, réinstallez la version précédente (Releases GitHub) par installation manuelle : la configuration est conservée.
- La base est migrée automatiquement par la nouvelle version. Si une migration échoue, restaurez la sauvegarde faite avant la mise à jour :

  ```sh
  sudo synopkg stop localsendnas
  sudo -u localsendnas /var/packages/localsendnas/target/bin/localsendnas backups --data /var/packages/localsendnas/var
  sudo -u localsendnas /var/packages/localsendnas/target/bin/localsendnas restore <NOM> --data /var/packages/localsendnas/var
  sudo synopkg start localsendnas
  ```

- Une version ne démarre pas avec une base créée par une version **plus récente** : elle refuse de l'ouvrir plutôt que de l'abîmer.
- La maintenance (réception suspendue) se lève d'elle-même après 30 minutes, ou avec le bouton **Réactiver les transferts**.

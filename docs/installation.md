# Installation

## Quelle architecture ?

Le nom du paquet indique l'architecture et la version de DSM :
`LocalSendNAS-<architecture>-<version>-dsm<7|6>.spk`.

Pour connaître le processeur de votre NAS : **Panneau de configuration → Centre d'infos → Général** (ligne « Processeur »), ou la page « Spécifications » du modèle sur le site de Synology.

| Processeur indiqué | Plateforme Synology | Paquet |
|---|---|---|
| Marvell Armada 385 / 388 (DS216, DS216j, DS116, DS416j, DS218j…) | armada38x | `armv7` |
| Marvell Armada 375 (DS215j, DS115) | armada375 | `armv7` |
| Annapurna Labs Alpine AL-212 / AL-314 / AL-514 (DS416, DS1515, DS2015xs…) | alpine, alpine4k | `armv7` |
| STM Monaco STiH412 (DS216play) | monaco | `armv7` |
| Marvell Armada 370 / XP, Mindspeed Comcerto 2000 (anciens modèles) | armada370, armadaxp, comcerto2k | `armv7`, **DSM 6.2 uniquement** |
| Realtek RTD1296 / RTD1619 / RTD1619B (DS118, DS218, DS418, DS220j, DS223j…) | rtd1296, rtd1619, rtd1619b | `aarch64` |
| Marvell Armada 3720 (DS119j) | armada37xx | `aarch64` |
| Intel Celeron, Atom, Pentium, Xeon, AMD Ryzen, V1000… | (toutes) | `x86_64` |

Le Centre de paquets refuse un paquet qui ne correspond pas à la plateforme du NAS : une erreur de choix ne présente aucun risque.

DSM 7.0, 7.1 et 7.2 : prenez `-dsm7`. DSM 6.2 : prenez `-dsm6`.

## Installer

1. Téléchargez le `.spk` depuis la page **Releases** du dépôt GitHub.
2. DSM → **Centre de paquets** → **Installation manuelle** → sélectionnez le fichier → **Suivant**.
3. DSM indique que le paquet provient d'un éditeur tiers (il n'est pas signé par Synology) : acceptez pour continuer.
   - Sous DSM 6.2, il faut d'abord autoriser les paquets de tout éditeur : **Centre de paquets → Paramètres → Général → Niveau de confiance → Synology Inc. et éditeurs de confiance** ou **N'importe quel éditeur**.
4. **DSM 7** : DSM crée le dossier partagé **LocalSend** (s'il n'existe pas) et donne au compte `localsendnas` le droit d'y écrire.
5. À la fin, le paquet démarre et s'ouvre depuis le menu principal de DSM (icône **LocalSendNAS**), ou à l'adresse `http://<ip-du-nas>:53380`.

## Assistant de premier démarrage

À la première ouverture, l'assistant demande :

1. **Compte administrateur** de LocalSendNAS (distinct des comptes DSM). Le mot de passe doit faire au moins 8 caractères.
2. **Nom du NAS** : préfixe affiché dans LocalSend, par exemple « NAS » donne « NAS - LocalSend ».
3. **Dossier de réception principal** : par défaut, le dossier partagé LocalSend créé par DSM 7. Vous pouvez en choisir un autre, sur n'importe quel volume.
4. **Port de l'interface web** (53380 par défaut).
5. **Sécurité** :
   - acceptation automatique, ou validation de chaque envoi dans l'interface ;
   - code PIN facultatif, demandé par LocalSend avant chaque envoi.
6. **Mises à jour** : canal (Stable par défaut) et comportement (notification par défaut).

## Donner accès à d'autres dossiers

Le service tourne sous le compte système `localsendnas` et **ne peut écrire que là où ce compte a des droits**. Pour recevoir dans un autre dossier partagé (par exemple `photo` ou `homes/alice`) :

1. **Panneau de configuration → Dossier partagé** → sélectionnez le dossier → **Modifier** → onglet **Permissions**.
2. Dans la liste déroulante en haut, choisissez **Utilisateurs internes du système**.
3. Cochez **Lecture/Écriture** pour `localsendnas` → **Enregistrer**.

Dans LocalSendNAS, le bouton **Tester le dossier** d'une destination vérifie l'accès en écriture. La page **Diagnostics** indique les permissions de chaque destination.

> **DSM 6.2** : DSM ne crée pas le dossier partagé automatiquement. Créez-le (par exemple `LocalSend`) puis donnez-lui les droits comme ci-dessus. Sous DSM 6, `localsendnas` apparaît dans la liste des **utilisateurs locaux**, avec les autres comptes.

## Pare-feu

Si le pare-feu de DSM est activé (**Panneau de configuration → Sécurité → Pare-feu**), autorisez sur le réseau local les applications **LocalSendNAS (web)** et **LocalSend**, déclarées par le paquet :

| Port | Protocole | Rôle |
|---|---|---|
| 53380 | TCP | Interface web (modifiable dans les paramètres) |
| 53317 | UDP | Découverte multicast LocalSend (groupe 224.0.0.167) |
| 53317 à 53340 | TCP | Réception LocalSend, un port par destination |

LocalSendNAS n'ouvre aucun port sur Internet et ne crée aucune redirection de port sur votre box.

## Mettre à jour

Voir [mises-a-jour.md](mises-a-jour.md). On peut aussi installer manuellement un `.spk` plus récent par-dessus l'ancien : paramètres, destinations et historique sont conservés, et une sauvegarde de la base est faite juste avant.

## Désinstaller

**Centre de paquets → LocalSendNAS → Désinstaller.**

- Les **photos, vidéos et documents reçus ne sont jamais supprimés** : ils restent dans vos dossiers partagés.
- Par défaut, la **configuration est conservée** dans le dossier caché `.localsendnas/saved-config` du dossier partagé LocalSend. Elle comprend les destinations, les identités LocalSend, les appareils autorisés et le compte administrateur. Elle est restaurée automatiquement si vous réinstallez le paquet.
- Pour tout effacer, cochez **« Supprimer aussi les paramètres et la base de données »** dans l'assistant de désinstallation. Ce choix est irréversible.

## Mot de passe administrateur oublié

En SSH sur le NAS, avec un compte administrateur DSM :

```sh
sudo synopkg stop localsendnas
sudo -u localsendnas /var/packages/localsendnas/target/bin/localsendnas reset-admin --data /var/packages/localsendnas/var
sudo synopkg start localsendnas
```

L'assistant de création du compte réapparaît à la prochaine ouverture. Les destinations et l'historique sont conservés. Sous DSM 6.2, le dossier de données est `/var/packages/localsendnas/target/var`.

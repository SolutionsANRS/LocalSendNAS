# Tests

## Tests automatisés

Ils s'exécutent sur n'importe quel ordinateur (Windows, Linux, macOS) et en CI à chaque commit.

```bash
cd backend && cargo test        # 30 tests unitaires + 15 tests de protocole
cd frontend && npm test         # 9 tests (traductions, formats)
```

### Backend : tests unitaires (`src/**`)

| Module | Ce qui est vérifié |
|---|---|
| `fsx` | Assainissement des noms (`..`, chemins absolus, noms réservés Windows, `@eaDir`, longueur), confinement dans un dossier, liens symboliques, numérotation `nom (n).ext` |
| `db` | Migrations idempotentes, refus d'un schéma plus récent, sauvegarde |
| `destinations` | Création, attribution de ports libres, modification, suppression |
| `devices` | Enregistrement, empreinte vérifiée conservée, niveaux de confiance |
| `media` | Date de création QuickTime (atome `mvhd`) des MP4/MOV, données invalides ignorées |
| `tls` | Génération d'identité, empreinte, rechargement |
| `updates` | Signature Ed25519 valide ou altérée, choix du paquet selon architecture et DSM, préversion refusée en Stable, rétrogradation, `min_upgrade_from`, numéros de build croissants, versions DSM |
| `web/auth` | Hachage Argon2id, limitation des tentatives de connexion |
| `web/files` | Requêtes HTTP `Range`, tri naturel |
| `logging` | Masquage des mots de passe, jetons, PIN et en-têtes `Authorization` |
| `system` | Lecture de `/etc.defaults/VERSION` et de `synoinfo.conf`, volumes du mode démo |
| `discovery` | Anti-rebond des réponses |

### Backend : tests de protocole de bout en bout (`tests/protocol.rs`)

Un client HTTPS qui se comporte comme l'application LocalSend, avec ou sans certificat client, envoie de vraies requêtes à de vrais écouteurs :

- identification de chaque destination (`register`, `info`) et épinglage de l'empreinte ;
- routage vers la bonne destination, renommage en cas de doublon ;
- traversée de répertoires (`../`, chemins absolus) refusée, sous-dossiers conservés ;
- PIN : absent (401), faux, 3 essais puis 429 ;
- jetons invalides (403), somme SHA-256 incorrecte (422 puis nouvel essai possible), corps trop long (400) ;
- empreinte annoncée différente du certificat client (403) ;
- validation manuelle acceptée, refusée ;
- appareils de confiance et bloqués ;
- règles de type et de taille (acceptation partielle) ;
- doublons identiques ignorés (204), classement par type ;
- annulation par l'expéditeur, limite de transferts simultanés ;
- envoi interrompu : aucun fichier partiel ne reste ;
- deux envois parallèles de 32 Mo ;
- destination désactivée : plus d'écoute ;
- ancien protocole v1.

### Frontend (`src/*.test.ts`)

- Chaque texte existe en français et en anglais, avec les mêmes variables.
- Chaque clé de traduction utilisée dans l'interface existe.
- Formats de taille, durée, pourcentage, empreinte.

### Compilation croisée

La CI compile pour `armv7-unknown-linux-musleabihf`, `aarch64-unknown-linux-musl` et `x86_64-unknown-linux-musl`. Elle vérifie que chaque binaire est statique et l'exécute (`localsendnas version`), sous QEMU pour ARM.

## Tests nécessitant du matériel réel

Ces tests **ne peuvent pas être automatisés** : ils demandent un NAS Synology et des appareils réels. Ils sont à faire avant de déclarer une architecture « vérifiée en fonctionnement ».

### Sur le NAS (par architecture et par version de DSM)

| # | Test | Résultat attendu |
|---|---|---|
| N1 | Installation manuelle du SPK | Paquet installé et démarré, dossier partagé LocalSend créé (DSM 7) |
| N2 | `ps` : utilisateur du processus | `localsendnas`, pas `root` |
| N3 | Arrêt / démarrage depuis le Centre de paquets | Arrêt en moins de 30 s, redémarrage correct |
| N4 | Redémarrage du NAS | Service relancé automatiquement |
| N5 | Assistant de premier démarrage | Compte créé, destination principale à l'écoute |
| N6 | Raccourci DSM | Ouvre l'interface |
| N7 | Destination dans un autre dossier partagé, sans droits | « Tester le dossier » signale l'écriture impossible |
| N8 | Même chose, après avoir donné les droits à `localsendnas` | Test réussi, réception possible |
| N9 | Mise à jour par installation manuelle d'une version plus récente | Configuration conservée, sauvegarde créée |
| N10 | Mise à jour via la source de paquets `/pkgsrc` | Version proposée par le Centre de paquets et installée |
| N11 | Désinstallation sans cocher la suppression, puis réinstallation | Fichiers reçus intacts, configuration restaurée |
| N12 | Désinstallation avec suppression | Fichiers reçus intacts, configuration effacée |
| N13 | Consommation mémoire au repos et pendant un transfert (voir [performances.md](performances.md)) | Mesures notées |
| N14 | Disque plein pendant un transfert | Erreur claire, aucun fichier partiel |
| N15 | Pare-feu DSM activé avec les règles du paquet | Découverte et réception fonctionnent |

### Avec les applications LocalSend officielles

À faire avec **iOS, Android, Windows, macOS et Linux**, en notant la version de LocalSend :

| # | Test | Résultat attendu |
|---|---|---|
| A1 | Le NAS apparaît dans « Envoyer » | Une entrée par destination active, avec le bon nom |
| A2 | Envoi d'une photo | Reçue dans le bon dossier, date de modification conservée |
| A3 | Envoi de 200 photos | Toutes reçues, aucune en double |
| A4 | Envoi d'une vidéo de plus de 4 Go | Reçue entière, SHA-256 identique à l'original |
| A5 | Envoi d'un dossier | Arborescence conservée |
| A6 | Code PIN | Demandé, refusé s'il est faux, accepté s'il est bon |
| A7 | Mode manuel | L'application attend, accepter / refuser depuis l'interface |
| A8 | Annulation depuis le téléphone | Transfert annulé, pas de fichier partiel |
| A9 | Coupure Wi-Fi pendant l'envoi | Transfert en échec, pas de fichier partiel |
| A10 | Deux destinations | Chaque envoi arrive dans le dossier choisi |
| A11 | Appareil bloqué | Envoi refusé |
| A12 | Empreinte « vérifiée » | Affichée pour les versions récentes de LocalSend |
| A13 | HEIC (iPhone) et vidéo HEVC | Fichiers originaux reçus sans conversion |

### État actuel

| Élément | État |
|---|---|
| Tests automatisés (Windows x86_64) | 30 + 15 tests backend, 9 tests frontend : **réussis** |
| Compilation ARMv7, ARMv8, x86_64 (musl statique) | **Réussie** pour les trois cibles sur le poste de développement (Zig 0.17.1) ; binaires inspectés : ELF ARM EABI5 32 bits, ARM aarch64 et x86-64, tous statiques. Non exécutés (pas de QEMU sur ce poste : la CI de publication les exécute) |
| Construction des SPK ARMv7 DSM 7 et DSM 6.2 | **Réussie** ; contenu, droits et INFO inspectés |
| Chaîne de signature (manifeste, signature, vérification, détection d'altération) | **Réussie** |
| Découverte multicast sur un vrai réseau | **Observée** : un appareil LocalSend tiers (protocole v2.0) a été détecté depuis le mode démo sous Windows |
| Réception conforme au protocole v2 en conditions réelles (HTTPS) | **Réussie** avec `curl` et `tests/localsend-send.sh` : petits fichiers, doublons renommés, fichier de 1 Go à l'identique (SHA-256) |
| Exécution sur un NAS Synology (N1 à N15) | **Non réalisée** : aucun NAS disponible pendant le développement |
| Applications LocalSend officielles (A1 à A13) | **Non réalisés** |

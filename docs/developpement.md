# Développement

## Prérequis

- **Rust** stable (rustup), édition 2024.
- **Node.js** 20 ou plus et npm.
- Pour construire les paquets Synology : **Zig** et **cargo-zigbuild** (`cargo install cargo-zigbuild`). Les cibles Rust s'ajoutent avec `rustup target add armv7-unknown-linux-musleabihf aarch64-unknown-linux-musl x86_64-unknown-linux-musl`.

Windows, Linux et macOS sont pris en charge pour le développement.

## Lancer en mode développement

```bash
scripts/dev.sh                                         # Linux / macOS
powershell -ExecutionPolicy Bypass -File scripts\dev.ps1   # Windows
```

Le script compile le backend, le lance en **mode démonstration** et démarre Vite avec rechargement à chaud :

- interface en développement : <http://localhost:5173> (les appels `/api` passent par le proxy vers le backend) ;
- backend seul, avec l'interface compilée : <http://localhost:53380>.

Le **mode démonstration** (`localsendnas run --demo <dossier>`) :

- simule les informations du NAS (modèle DS216, DSM 7.1.1, deux volumes `volume1` et `volume2` qui sont des dossiers de `.dev/nas`) ;
- affiche un bandeau « Mode démonstration » ;
- **n'existe que sur demande** : le paquet SPK ne l'active jamais.

Tout le reste est réel : la découverte multicast, les écouteurs HTTPS et la réception. Un téléphone sur le même réseau peut envoyer des fichiers au PC de développement avec l'application LocalSend. Si un pare-feu ou un autre programme bloque un port (par exemple 53317), le tableau de bord l'indique ; choisissez un autre port pour la destination.

Données de développement : `.dev/` (ignoré par Git). Pour repartir de zéro, supprimez ce dossier.

## Commandes utiles

```bash
# Backend
cd backend
cargo run -- run --demo ../.dev/nas --data ../.dev/data -v
cargo test                      # tests unitaires + tests de protocole de bout en bout
cargo clippy --all-targets -- -D warnings
cargo fmt

# Frontend
cd frontend
npm run dev        # Vite (proxy vers le backend sur 53380, ou LSN_BACKEND=http://...)
npm run typecheck
npm test           # Vitest
npm run build      # produit frontend/dist, embarqué dans le binaire à la compilation

# Paquets
scripts/build.sh armv7                 # SPK DSM 7 + DSM 6.2 pour ARMv7 dans dist/
bash scripts/build-spk.sh --help       # empaqueter un binaire déjà compilé
powershell -File scripts\make-icons.ps1    # régénérer les icônes PNG (Windows)
```

> L'interface est **incluse dans le binaire** (`rust-embed`). Après `npm run build`, recompilez le backend pour qu'il serve la nouvelle version.

## Architecture

```
backend/                     Rust (tokio, axum, rustls, rusqlite)
  src/main.rs                ligne de commande (run, backup, restore, reset-admin…)
  src/lib.rs                 démarrage, arrêt propre, redémarrage de l'interface web
  src/config.rs              constantes, chemins, paramètres
  src/db.rs                  SQLite (migrations par user_version, sauvegarde VACUUM INTO)
  src/tls.rs                 identités ECDSA, empreintes, configs serveur/client
  src/net.rs                 boucle d'acceptation TLS commune, infos de connexion
  src/protocol.rs            API LocalSend v2 et v1 d'une destination
  src/runtime.rs             écouteurs des destinations (démarrage/arrêt à chaud)
  src/discovery.rs           multicast UDP : annonces et réponses
  src/transfers.rs           sessions, PIN, règles, validation, écriture en flux, doublons
  src/destinations.rs        destinations (CRUD, règles, statistiques)
  src/devices.rs             appareils connus et niveaux de confiance
  src/fsx.rs                 chemins sûrs (confinement, noms, liens symboliques)
  src/media.rs, thumbs.rs    EXIF, dates vidéo, miniatures
  src/jobs.rs                copier / déplacer / supprimer en arrière-plan
  src/updates.rs             recherche, vérification, téléchargement des mises à jour
  src/backup.rs              sauvegardes, export/import
  src/diagnostics.rs         ZIP de diagnostic sans secrets
  src/logging.rs             journaux quotidiens avec masquage des secrets
  src/system.rs              informations DSM, volumes, mémoire (mode démo)
  src/web/                   API d'administration (auth, fichiers, mises à jour, pkgsrc)
  src/bin/lsn-release.rs     outil de publication (clés, manifeste, signature)
  tests/protocol.rs          tests de bout en bout avec un client LocalSend
frontend/                    React 19 + TypeScript + Vite, sans bibliothèque d'UI
  src/pages/                 une page par menu
  src/components/            composants communs (ui, graphiques, visionneuse…)
  src/i18n.ts                textes français / anglais
packaging/
  synology/                  fichiers communs : scripts, icônes, ui DSM, assistant
  dsm7/, dsm6/               conf/privilege et conf/resource propres à chaque DSM
scripts/                     dev, build, build-spk, make-icons
keys/update-signing.pub      clé publique de vérification des mises à jour
```

### Points de conception

- **Un processus, plusieurs écouteurs** : chaque destination a son écouteur HTTPS. La découverte se fait sur un seul socket UDP. Modifier une destination ne redémarre que son propre écouteur.
- **Écriture en flux** : le corps de la requête est écrit par blocs dans `.lsn-<uuid>.part` à la racine de la destination (même système de fichiers, donc le renommage final est instantané), avec calcul du SHA-256 au fil de l'eau. La mémoire utilisée ne dépend pas de la taille des fichiers.
- **SQLite** en mode WAL, une connexion protégée par mutex, accédée depuis des tâches bloquantes.
- **Événements temps réel** : un bus `broadcast` diffusé à l'interface par SSE (`/api/events`).
- **Mémoire réduite** : runtime tokio à 2 threads, 1 tâche de miniature par défaut, décodage JPEG à échelle réduite, binaire optimisé en taille (`opt-level = "s"`, LTO).

### Variables de compilation

| Variable | Rôle |
|---|---|
| `LSN_DEFAULT_REPO` | Dépôt GitHub de mises à jour par défaut (la CI y met `github.repository`) |
| `LSN_BUILD_ARCH` | Famille d'architecture du paquet (`armv7`, `aarch64`, `x86_64`) |
| `keys/update-signing.pub` | Lue par `build.rs` : clé publique compilée dans le binaire |

### Variables d'exécution

| Variable | Rôle |
|---|---|
| `SYNOPKG_PKGVAR` / `LSN_DATA_DIR` | Dossier de données (sinon `./data`) |
| `LSN_DEFAULT_FOLDER` | Dossier de réception proposé par l'assistant (fourni par le script de service DSM) |
| `LSN_LOG` | Filtre de journalisation (`localsendnas=debug`…) |
| `LSN_LOG_STDERR=0` | Ne pas recopier les journaux sur la sortie d'erreur |

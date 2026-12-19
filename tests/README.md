# Tests

| Emplacement | Contenu |
|---|---|
| `backend/src/**` (`#[cfg(test)]`) | Tests unitaires Rust : `cd backend && cargo test --lib` |
| `backend/tests/protocol.rs` | Tests de bout en bout du protocole LocalSend : `cd backend && cargo test --test protocol` |
| `frontend/src/*.test.ts` | Tests de l'interface (Vitest) : `cd frontend && npm test` |
| `tests/localsend-send.sh` | Envoi réel de fichiers vers un NAS ou un poste de développement, depuis n'importe quel ordinateur |

La liste des tests sur matériel réel (NAS Synology, applications LocalSend iOS, Android, Windows, macOS, Linux) et l'état des vérifications sont dans [docs/tests.md](../docs/tests.md).

## Envoyer des fichiers sans téléphone

```bash
tests/localsend-send.sh 192.168.1.20 53317 photo.jpg video.mp4
tests/localsend-send.sh --pin 1234 192.168.1.20 53318 document.pdf
```

Le script interroge `/info`, prépare l'envoi (`prepare-upload`, avec le SHA-256 de chaque fichier), puis envoie chaque fichier (`upload`). Il affiche le code HTTP de chaque étape. Le code de sortie vaut 0 si tous les fichiers ont été acceptés.

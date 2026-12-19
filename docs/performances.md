# Performances

Seuls des **chiffres mesurés** figurent ici, avec la machine et la méthode. Aucune mesure n'a encore été faite sur un NAS.

## Mesures sur le poste de développement

- **Machine** : PC Windows 11, Intel Core i5-9400F, 16 Go de RAM, SSD.
- **Binaire** : `localsendnas.exe` en version release, Windows x86_64, compilé avec le même profil que les paquets NAS (`opt-level = "s"`, LTO).
- **Configuration** : mode démo, une destination en HTTPS.
- **Date** : 19/12/2026.

| Mesure | Résultat |
|---|---|
| Mémoire au repos (*working set*, 20 s après le démarrage) | **11,1 Mo** (mémoire privée : 3,9 Mo) |
| Pic de mémoire pendant la réception d'un fichier de **1 Go** en HTTPS | **13,0 Mo** (mémoire privée : 5,8 Mo) |
| Durée de l'envoi de 1 Go, client `curl` sur la même machine | 18,1 s, dont le calcul préalable du SHA-256 côté client |
| Temps CPU du service pour recevoir 1 Go (TLS, SHA-256, écriture) | 8,8 s |
| Intégrité | SHA-256 du fichier reçu identique à l'original, aucun fichier temporaire restant |

Taille des binaires (statiques, *strippés*) :

| Cible | Taille |
|---|---|
| ARMv7 (`armv7-unknown-linux-musleabihf`) | 6,4 Mo |
| ARMv8 (`aarch64-unknown-linux-musl`) | 6,5 Mo |
| x86_64 (`x86_64-unknown-linux-musl`) | 7,2 Mo |
| Paquet SPK ARMv7 (compressé) | 3,4 Mo |

Ce que montrent ces mesures : la mémoire utilisée ne grandit pas avec la taille des fichiers, puisque la réception écrit au fil de l'eau. Elles **ne disent rien** du débit ni de la charge CPU sur un NAS ARM, dont le processeur est beaucoup plus lent.

## À mesurer sur NAS (non réalisé)

Sur un DS216 (Armada 385, 2 cœurs à 1,8 GHz, 1 Go de RAM), il faudra mesurer :

| Mesure | Méthode |
|---|---|
| Mémoire au repos | `grep VmRSS /proc/$(pidof localsendnas)/status`, ou la page Diagnostics (« Processus LocalSendNAS ») |
| Mémoire pendant un transfert | Même commande, toutes les secondes, pendant l'envoi d'une vidéo de plus de 1 Go |
| Débit en HTTPS | Envoi d'un fichier de 1 Go depuis un PC en Ethernet (application LocalSend, ou `tests/localsend-send.sh`), durée affichée dans Transferts |
| Charge CPU | `top -p $(pidof localsendnas)` pendant le transfert |
| Débit en HTTP | Même chose avec **Paramètres → Réseau et LocalSend → Protocole : HTTP** (pour comparer le coût du chiffrement) |
| Génération de miniatures | Galerie de 500 photos, temps d'affichage complet, CPU |

Sur les processeurs ARM sans accélération AES, le chiffrement TLS limite probablement le débit. Le protocole HTTP, si l'application LocalSend l'accepte, est l'alternative sur un réseau de confiance. C'est une hypothèse à confirmer par la mesure.

## Réglages pour les NAS à faible mémoire

| Réglage | Défaut | Effet |
|---|---|---|
| Transferts simultanés | 3 | Moins de sessions TLS ouvertes en parallèle |
| Tâches de miniatures | 1 | Une seule miniature calculée à la fois |
| Cache de miniatures | 256 Mo | Espace disque, pas mémoire |
| Calcul du SHA-256 (par destination) | activé | Désactiver économise du CPU, mais les doublons identiques ne sont plus détectés |

# Sécurité

## Signaler une faille

Ne publiez pas de ticket public pour une faille de sécurité. Utilisez l'onglet
**Security → Report a vulnerability** du dépôt GitHub (signalement privé).
Indiquez la version, le modèle de NAS et les étapes pour reproduire.

Seule la dernière version publiée reçoit des correctifs de sécurité.

## Modèle de sécurité

LocalSendNAS est conçu pour un **réseau local de confiance**. Il ne doit pas être
exposé sur Internet : il n'ouvre aucun port sur la box, n'utilise pas UPnP et les
règles de ports qu'il déclare à DSM ont `port_forward="no"`.

### Exécution
- Le service tourne sous le compte système dédié `localsendnas`, **jamais en root**
  (`conf/privilege` : `run-as: package`).
- Il ne peut écrire que dans les dossiers partagés auxquels l'administrateur a
  donné accès à ce compte.
- Les fichiers reçus ne sont **jamais exécutés** ni ouverts automatiquement. Le
  téléchargement depuis l'interface force la pièce jointe pour les types actifs
  (HTML, SVG, scripts) et applique une politique `Content-Security-Policy: sandbox`.

### Réception LocalSend
- Chaque destination n'écrit que sous son propre dossier.
- Les noms de fichiers sont assainis : `..`, chemins absolus, caractères de
  contrôle, noms réservés et liens symboliques sont refusés. Le chemin final est
  vérifié après résolution, et un lien symbolique placé dans le dossier ne permet
  pas d'en sortir.
- Les fichiers sont d'abord écrits sous un nom temporaire (`.lsn-*.part`), puis
  renommés une fois complets et vérifiés (taille et SHA-256 quand l'appareil le
  fournit).
- Le code PIN admet 3 essais par adresse IP, puis l'adresse est bloquée 5 minutes
  (HTTP 429).
- L'identité d'un appareil est l'empreinte SHA-256 de son certificat. Les versions
  récentes de LocalSend présentent un certificat client : l'empreinte est alors
  **vérifiée**, et une empreinte annoncée qui ne correspond pas au certificat est
  refusée. Les anciennes versions ne présentent pas de certificat : l'empreinte est
  seulement **déclarée**, ce que l'interface indique. Le nom et l'adresse IP ne
  servent jamais de preuve.

### Interface web
- Mots de passe hachés avec Argon2id.
- Session : cookie `HttpOnly`, `SameSite=Strict` (et `Secure` en HTTPS), jeton
  stocké haché en base, expiration glissante.
- Protection CSRF : en-tête `X-CSRF-Token` obligatoire pour toute requête qui
  modifie quelque chose, et contrôle de l'origine.
- Force brute : 5 échecs, puis blocage d'une minute, doublé à chaque nouvel échec
  jusqu'à une heure ; seuil global de 20 échecs par heure, toutes adresses confondues.
- L'interface est protégée par un code à 6 chiffres, plus simple mais moins robuste
  qu'un long mot de passe : n'exposez jamais le port 53380 sur Internet.
- En-têtes : CSP stricte, `X-Frame-Options: DENY`, `nosniff`, `Referrer-Policy`.
- Requêtes SQL toujours paramétrées. React échappe tout contenu affiché.
- L'explorateur est limité aux volumes de données (`/volumeN`, `/volumeUSBN`) ou
  aux racines définies dans les paramètres. Les dossiers système (`/etc`, `/usr`,
  `/var`, `/root`…) et les dossiers internes de DSM (`@eaDir`, `#snapshot`,
  `@appstore`…) sont inaccessibles.
- HTTPS (certificat autosigné) peut être activé dans les paramètres. En HTTP, le
  code d'accès circule en clair sur le réseau local : activez HTTPS si votre
  réseau n'est pas de confiance.

### Mises à jour
- Le manifeste de chaque version est signé en Ed25519. La clé publique est
  compilée dans le programme (`keys/update-signing.pub`).
- La clé privée n'est **jamais** dans le dépôt : elle est conservée dans le secret
  GitHub Actions `LSN_UPDATE_SIGNING_KEY`.
- Chaque paquet est vérifié (SHA-256, MD5 et taille) avant d'être proposé à DSM.
- Les retours à une version antérieure et les manifestes rejoués sont refusés.
  Une préversion n'est jamais installée sur le canal Stable.
- Le jeton GitHub, facultatif et seulement utile pour un dépôt privé, est stocké
  sur le NAS. Il n'est jamais renvoyé à l'interface et est absent des exports et
  des diagnostics.

### Données personnelles
Aucune télémétrie. Le seul accès à Internet est la recherche de mises à jour sur
`api.github.com` (et le téléchargement depuis GitHub), qui peut être désactivée en
choisissant le mode « manuel ».

### Ce que l'export des diagnostics contient
Informations système, paramètres (jeton masqué), destinations (sans clé privée ni
PIN), historique des transferts et journaux. Les motifs `password`, `token`, `pin`
et `Authorization` y sont masqués. Il ne contient ni code d'accès, ni clé privée,
ni jeton.

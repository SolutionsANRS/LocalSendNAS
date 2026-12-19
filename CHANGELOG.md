# Journal des modifications

Toutes les modifications notables sont consignées ici. Le format suit
[Keep a Changelog](https://keepachangelog.com/fr/1.1.0/) et le projet respecte le
[versionnement sémantique](https://semver.org/lang/fr/).

La section d'une version sert de notes de publication : le workflow de publication
la reprend telle quelle dans la Release GitHub et dans le manifeste de mise à jour.
Chaque version publiée doit donc avoir sa section `## [X.Y.Z]` avant de créer le tag.

## [Non publié]

## [1.2.0]

### Modifié
- Interface entièrement refaite, pensée d'abord pour le smartphone : barre d'onglets en bas, listes au lieu des tableaux, menus et formulaires qui montent depuis le bas de l'écran, gros boutons. Sur ordinateur, le menu reste sur le côté.
- Le geste ou le bouton « retour » du téléphone ferme d'abord le menu, la photo ou le dossier ouvert.
- Fichiers et Photos : bouton **Sélectionner** pour télécharger, déplacer ou supprimer plusieurs éléments au doigt.
- Paramètres : une page par sujet, et un rappel tant que des modifications ne sont pas enregistrées.
- L'interface peut être ajoutée à l'écran d'accueil du téléphone, avec le logo de l'application.

### Corrigé
- Une photo envoyée par un appareil qui n'indique pas son type est maintenant bien affichée dans Photos.
- Le thème choisi dans les paramètres s'applique aussi sur les autres appareils.

## [1.1.0]

### Ajouté
- Conversion automatique des photos HEIC/HEIF reçues en JPG, à activer dans **Paramètres → Réception**. La date et les informations de prise de vue sont conservées. Une option permet de garder aussi le fichier HEIC original.

### Modifié
- L'interface d'administration s'ouvre avec un **code à 6 chiffres**, à la place de l'identifiant et du mot de passe. Après la mise à jour, l'ancien mot de passe est demandé une dernière fois pour choisir ce code.
- Nouveau logo, dérivé de celui de LocalSend avec « NAS » au centre.

### Corrigé
- Accents illisibles dans les messages de la page Mises à jour.

## [1.0.2]

### Corrigé
- Source de paquets locale : l'identifiant annoncé ne correspondait pas à celui du paquet installé, le Centre de paquets pouvait donc ne pas proposer la mise à jour. La mise à jour silencieuse est aussi déclarée, comme dans le paquet.
- Le développeur affiché dans DSM est maintenant Solutions ANRS.

## [1.0.1]

### Corrigé
- L'application ne démarrait pas depuis le Centre de paquets : le script de service renvoyait une erreur à la vérification que DSM fait avant le démarrage (`prestart`) et avant l'arrêt (`prestop`).

## [1.0.0]

Première version.

### Ajouté
- Réception LocalSend (protocole v2, compatibilité v1) avec les applications officielles : découverte multicast, HTTPS, code PIN, certificats clients.
- Destinations multiples : chaque dossier activé apparaît comme un appareil LocalSend distinct, avec son identité, son port, ses règles et ses statistiques.
- Règles par destination : acceptation automatique ou manuelle, PIN, appareils autorisés, types, taille maximale, quota, classement automatique, stratégie de doublons.
- Gestion des appareils (confiance, confirmation, blocage) fondée sur l'empreinte du certificat.
- Interface web (français et anglais, thème clair ou sombre) : assistant de premier démarrage, tableau de bord, explorateur de fichiers, galerie, destinations, transferts en temps réel, appareils, paramètres, mises à jour, diagnostics.
- Mises à jour signées (Ed25519, SHA-256) depuis les GitHub Releases, canaux Stable et Bêta, installation par le Centre de paquets de DSM.
- Paquets SPK pour DSM 7 et DSM 6.2 (ARMv7, ARMv8, x86_64), exécutés sans les droits root.
- Sauvegarde, export et import de la configuration ; export des diagnostics sans secrets.

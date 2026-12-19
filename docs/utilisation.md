# Utilisation

## Envoyer vers le NAS

Sur le téléphone ou l'ordinateur, ouvrez **LocalSend → Envoyer**, choisissez les fichiers, puis touchez l'appareil du NAS (par exemple « NAS - Photos »). L'appareil émetteur et le NAS doivent être sur le même réseau local.

Si un code PIN est configuré, LocalSend le demande. Si la destination est en validation manuelle, l'envoi attend qu'un administrateur l'accepte dans l'interface web : une carte apparaît en bas de toutes les pages, avec une notification du navigateur si vous l'avez autorisée.

## Sur un smartphone

Ouvrez `http://<ip>:53380` dans le navigateur du téléphone. Les cinq onglets du bas donnent accès à **Accueil**, **Fichiers**, **Photos**, **Transferts** et **Paramètres**. Destinations, Appareils, Mises à jour et Diagnostics se trouvent dans **Paramètres**. Sur ordinateur, tout est dans le menu de gauche.

Pour l'ouvrir comme une application :

- iPhone, Safari : **Partager → Sur l'écran d'accueil** ;
- Android, Chrome : **⋮ → Ajouter à l'écran d'accueil**.

Le bouton ou le geste « retour » ferme d'abord le menu, la fiche ou la photo ouverte.

## Accueil

- État de la réception, avec la progression des transferts en cours.
- Dernières photos reçues et derniers transferts.
- **État du NAS** : fichiers et volume reçus, espace libre de chaque volume, destinations, découverte réseau, version.
- **Statistiques de réception** : par jour, semaine, mois, année ou période choisie, par destination, en nombre de fichiers ou en volume.
- Les problèmes (port indisponible, dossier introuvable, erreurs récentes) s'affichent en haut de la page.

## Destinations

Une destination est un dossier du NAS publié comme appareil LocalSend. Le principe est détaillé dans [destinations-multiples.md](destinations-multiples.md).

Actions : **Ajouter**, **Modifier**, **Activer/Désactiver** (interrupteur), **Dupliquer**, **Tester le dossier**, **Supprimer**. La suppression ne retire que la destination : **les fichiers du dossier sont conservés**.

Onglets du formulaire :

| Onglet | Réglages |
|---|---|
| Général | Nom affiché dans LocalSend, dossier, mode de réception (automatique ou manuel), port, activation |
| Sécurité | Code PIN, appareils autorisés (tous, ou une liste d'empreintes) |
| Règles de réception | Types acceptés, taille maximale par fichier, quota du dossier, classement automatique, stratégie de doublons (ou réglage général), calcul du SHA-256 |
| Identité | Modèle et type d'appareil annoncés, empreinte, régénération de l'identité |

**Classement automatique** : directement dans le dossier, par année, par année/mois, par date de prise de vue (EXIF des photos, date des vidéos MP4/MOV), par date de réception, par expéditeur ou par type de fichier. Les dossiers envoyés depuis LocalSend gardent leur arborescence.

**Régénérer l'identité** change l'empreinte. Les appareils qui avaient mémorisé la destination la verront comme un nouvel appareil.

## Fichiers

- Vue en liste ou en grille, miniatures, tri, filtre par type, recherche dans le dossier et ses sous-dossiers. Sur smartphone, ces réglages et le choix du volume sont derrière le bouton à droite de la recherche.
- Bouton **+** : envoyer des fichiers, créer un dossier, activer la réception LocalSend dans le dossier ouvert.
- Bouton **•••** d'un élément (ou clic droit) : ouvrir, télécharger (en ZIP pour un dossier), renommer, copier, déplacer, supprimer, propriétés. Sur un dossier, il permet aussi d'activer, de modifier ou de désactiver la réception LocalSend. Une icône d'antenne signale les dossiers qui sont des destinations.
- Plusieurs éléments : bouton **Sélectionner** sur smartphone ; cases, Ctrl/Maj + clic et glisser-déposer sur ordinateur.
- La suppression passe par la corbeille du dossier partagé (`#recycle`) lorsqu'elle est activée dans DSM. Sinon, la boîte de confirmation précise que la suppression est définitive.
- Les copies et déplacements s'exécutent en arrière-plan, avec leur progression. En cas de conflit de nom, on choisit entre renommer, ignorer ou remplacer.

## Photos

- Galerie des photos et vidéos **reçues par LocalSend**, groupées par mois (date de prise de vue, sinon date de réception).
- Filtres : photos / vidéos, destination, mois.
- Visionneuse plein écran : navigation au clavier (← →) ou par glissement (vers le bas pour fermer), informations EXIF (appareil, objectif, exposition, GPS…), téléchargement de l'original, suppression.
- **Albums** : un album est un vrai dossier, sans base de données cachée. **Sélectionner** des photos → **Déplacer** → choisissez ou créez un dossier.
- Les originaux ne sont jamais recompressés ni convertis. Les miniatures sont gardées dans un cache de taille limitée (256 Mo par défaut), et les miniatures déjà calculées par Synology Photos sont réutilisées.
- Les formats que le navigateur ne lit pas (HEIC, RAW, certaines vidéos) affichent une miniature quand c'est possible, et se téléchargent. Voir [limitations.md](limitations.md).

## Transferts

- **En cours** : progression, vitesse et fichier en cours, en temps réel. Le bouton **Annuler** arrête la réception ; les fichiers incomplets sont supprimés.
- **En attente** : envois à valider (mode manuel ou appareil « confirmation requise »).
- **Historique** : filtres par statut, destination et texte (expéditeur, nom de fichier). Le détail de chaque fichier donne son chemin final, sa taille, son statut et l'erreur éventuelle. L'historique peut être vidé.

Le nombre de transferts simultanés est limité (3 par défaut). Au-delà, LocalSend reçoit une réponse « occupé ».

## Appareils

Chaque appareil qui a envoyé au NAS est listé avec son nom, son modèle, son empreinte, ses première et dernière connexions et le nombre de transferts.

| Niveau | Effet |
|---|---|
| Règles de la destination | Comportement par défaut |
| De confiance | Acceptation sans validation (PIN toujours exigé s'il est défini), éventuellement limitée à certaines destinations |
| Confirmation requise | Chaque envoi doit être validé dans l'interface |
| Bloqué | Tous les envois sont refusés |

L'empreinte est **vérifiée** quand l'application présente un certificat (versions récentes de LocalSend), et seulement **déclarée** sinon. Le nom et l'adresse IP ne servent jamais d'identité.

La section **Appareils détectés sur le réseau** liste les appareils LocalSend qui se sont annoncés en multicast.

## Paramètres

| Section | Contenu |
|---|---|
| Général | Nom du NAS, langue, thème |
| Réseau et LocalSend | Port web, HTTPS pour l'interface, groupe multicast, port de découverte, protocole de transfert (HTTPS par défaut), intervalle d'annonce |
| Réception | Transferts simultanés, taille maximale par fichier, stratégie de doublons, délai de validation, conversion des photos HEIC en JPG |
| Dossiers et stockage | Racines accessibles à l'interface, cache de miniatures, nombre de tâches de miniatures |
| Historique et journaux | Durée de l'historique et des journaux |
| Recherche de mises à jour | Dépôt GitHub, jeton (dépôt privé), canal, mode, fréquence, rétrogradation |
| Sécurité | Durée de session, changement du code d'accès |
| Sauvegarde | Export et import de la configuration (identités incluses ou non), sauvegardes de la base |

Une barre **Modifications non enregistrées** reste affichée tant que les changements ne sont pas enregistrés.

Changer le port web redémarre l'interface sur le nouveau port, et le navigateur y est redirigé. Le raccourci du menu DSM continue de pointer sur le port 53380 : utilisez directement `http://<ip>:<port>`.

**Conversion HEIC en JPG** (désactivée par défaut) : chaque photo HEIC ou HEIF reçue est convertie juste après sa réception, en JPG de qualité 92. La date du fichier et les informations EXIF (date, appareil, lieu) sont conservées, l'orientation est appliquée et les couleurs sont converties en sRGB. Le JPG remplace le fichier HEIC, sauf si vous cochez **Garder aussi le fichier HEIC original**. Si une photo ne peut pas être convertie, l'original est gardé et un avertissement apparaît sur la page d'accueil. Les photos déjà présentes sur le NAS ne sont pas modifiées.

**Stratégies de doublons** (fichier de même nom déjà présent) :

- *Renommer* (par défaut) : `IMG.jpg` devient `IMG (1).jpg`.
- *Ignorer les doublons identiques* : si le contenu est identique (SHA-256), le fichier n'est pas reçu une seconde fois ; sinon il est renommé.
- *Demander* : l'envoi attend une décision dans l'interface.
- *Remplacer* : seulement si vous le choisissez explicitement. L'ancien fichier est remplacé une fois le nouveau complètement reçu et vérifié.

## Mises à jour et diagnostics

Voir [mises-a-jour.md](mises-a-jour.md) et [depannage.md](depannage.md).

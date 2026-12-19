# Limitations et alternatives

## Vérification sur matériel réel

LocalSendNAS a été compilé et testé automatiquement, mais **pas encore exécuté sur un NAS Synology** ni avec les applications LocalSend officielles. La liste des tests à réaliser se trouve dans [tests.md](tests.md#tests-nécessitant-du-matériel-réel). Tant qu'ils ne sont pas faits, considérez la version 1.0.0 comme à valider sur votre NAS avant un usage critique.

## Installation et mises à jour

- **DSM ne permet pas à un paquet de s'installer lui-même.** La mise à jour automatique télécharge et vérifie la nouvelle version, puis la met à disposition du Centre de paquets via la source locale `/pkgsrc`. L'installation finale est faite par DSM : automatiquement si les mises à jour automatiques de DSM sont activées pour les paquets, sinon en un clic. Contourner cette protection demanderait les droits root, ce que le projet exclut.
- **Paquet non signé par Synology** : DSM affiche un avertissement « éditeur tiers » à l'installation. Seul Synology signe les paquets de son Centre de paquets officiel.
- **Raccourci DSM** : il pointe sur le port 53380. Si vous changez le port de l'interface, ouvrez directement `http://<ip>:<nouveau-port>`.

## DSM 6.2

- Pas de création automatique du dossier partagé : créez-le et donnez les droits à `localsendnas` (voir [installation.md](installation.md#donner-accès-à-dautres-dossiers)).
- Les données sont dans le dossier du paquet : elles sont mises de côté puis restaurées automatiquement pendant une mise à jour.
- Les plateformes armada370, armadaxp et comcerto2k ne sont proposées que pour DSM 6.2, car Synology ne leur a pas livré DSM 7.

## LocalSend

- **Réception seulement** : LocalSendNAS ne propose pas d'envoyer des fichiers du NAS vers un téléphone. Les requêtes `prepare-download`/`download` reçoivent un refus propre (403). Alternative : téléchargez depuis l'explorateur de l'interface web, sur le téléphone.
- **Ancienne découverte HTTP** : si le multicast est bloqué sur le réseau (isolation Wi-Fi, VLAN, certains routeurs maillés), LocalSend peut se rabattre sur un balayage HTTP qui ne teste que le port 53317. Seule la destination sur 53317 est alors trouvée. Alternatives :
  - autoriser le multicast (désactiver l'isolation des clients Wi-Fi) ;
  - dans LocalSend, ajouter l'appareil manuellement par son adresse IP et le port de la destination.
- **Pas d'Internet** : LocalSend fonctionne uniquement sur le réseau local, et LocalSendNAS n'ajoute aucun relais. Pour recevoir depuis l'extérieur, utilisez un VPN vers votre réseau (par exemple le serveur VPN de DSM ou Tailscale). Ne redirigez pas les ports sur votre box.
- **Empreinte non vérifiable** pour les anciennes versions de LocalSend, qui ne présentent pas de certificat client : l'appareil est alors marqué « déclaré ». Pour une destination sensible, utilisez un code PIN.

## Photos et vidéos

- **Pas de transcodage** : les vidéos sont lues telles quelles par le navigateur. Les formats non pris en charge par le navigateur (HEVC sur certains navigateurs, MKV, AVI…) se téléchargent au lieu de se lire.
- **HEIC et vidéos** : les miniatures demandent `ffmpeg` sur le NAS, ou des miniatures déjà calculées par Synology Photos (dossiers `@eaDir`, réutilisés automatiquement). Sans l'un ni l'autre, une icône est affichée. Le fichier HEIC original est conservé tel quel, sauf si la conversion en JPG est activée.
- **Conversion HEIC en JPG** : le JPG garde 8 bits par couleur, sans le HDR ni la carte de profondeur de l'original. Une photo à la fois est convertie ; au-delà de 64 mégapixels, elle est laissée en HEIC. Si le paquet s'arrête pendant une conversion, la photo concernée reste en HEIC.
- **RAW** : pas de miniature, sauf celle de Synology Photos.
- La galerie ne montre que les fichiers **reçus par LocalSend** (avec leurs métadonnées). Pour parcourir tout le NAS, utilisez l'explorateur, qui affiche aussi les miniatures.

## Sécurité réseau

- L'interface web est en **HTTP par défaut** : le code d'accès circule en clair sur le réseau local. Activez HTTPS dans les paramètres (certificat autosigné, avertissement du navigateur au premier accès). Le certificat de DSM n'est pas réutilisé, car le compte `localsendnas` n'a pas accès aux clés privées de DSM.
- Une seule personne administre : il n'y a pas de comptes multiples avec des droits différents.

## Performances

La consommation **n'a pas encore été mesurée sur un NAS**. Sur PC (Windows x86_64), le service occupe 11 Mo au repos et 13 Mo pendant la réception d'un fichier de 1 Go (voir [performances.md](performances.md)). Le débit et la charge CPU sur un NAS ARM restent à mesurer.

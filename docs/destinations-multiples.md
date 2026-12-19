# Destinations multiples

## Objectif

Chaque dossier activé apparaît dans LocalSend comme **un appareil indépendant** (« NAS - Photos », « NAS - Documents », « NAS - Alice »…). On choisit la destination en choisissant l'appareil, sans modifier l'application LocalSend et sans extension du protocole.

## Fonctionnement

Un seul service, `localsendnas`, gère toutes les destinations. Pour chacune, il crée un **appareil LocalSend virtuel** complet :

| Élément | Propre à chaque destination |
|---|---|
| Identité | Certificat TLS (ECDSA P-256) et clé privée, générés à la création |
| Empreinte | SHA-256 du certificat, annoncée comme `fingerprint` |
| Nom | `alias` annoncé (par exemple « NAS - Photos ») |
| Port | Port TCP HTTPS dédié (53317, 53318…) |
| Règles | Mode, PIN, appareils, types, taille, quota, classement, doublons |
| Statistiques | Fichiers et volume reçus, dernier transfert |

La découverte utilise **un seul socket UDP** sur le port 53317, abonné au groupe multicast 224.0.0.167 sur chaque interface IPv4 :

- au démarrage puis périodiquement, LocalSendNAS envoie **une annonce par destination**, chacune avec son `alias`, son `fingerprint` et son `port` ;
- quand un appareil LocalSend s'annonce, LocalSendNAS lui répond **pour chaque destination** qu'il est autorisé à voir. La réponse se fait par `POST /api/localsend/v2/register` vers l'appareil, comme le fait LocalSend lui-même, avec un repli en UDP.

## Pourquoi cela fonctionne avec l'application officielle

L'application LocalSend range les appareils proches **par empreinte**, pas par adresse IP. Plusieurs appareils qui partagent la même adresse IP mais ont des empreintes et des ports différents apparaissent donc **séparément** dans la liste. L'envoi utilise ensuite l'adresse IP et le **port** de l'appareil choisi : la requête arrive sur l'écouteur de la bonne destination.

Les clients récents épinglent l'empreinte du serveur : chaque écouteur présente le certificat de sa destination, donc l'empreinte vue pendant la connexion TLS correspond à celle annoncée.

**Aucune adresse IP supplémentaire** n'est nécessaire, et LocalSendNAS ne modifie jamais la configuration réseau du NAS.

## Preuve de concept

Le comportement est couvert par des tests automatisés (`backend/tests/protocol.rs`) :

- `register_and_info_identify_each_destination` : deux destinations sur deux ports. Pour chacune, `register` et `info` renvoient son alias et son empreinte, et l'empreinte du certificat TLS présenté (épinglage) est bien la sienne.
- `files_go_to_the_right_destination` : un client LocalSend envoie à chaque destination ; chaque fichier arrive dans le bon dossier, et un nom existant est renommé, jamais écrasé.
- Test de découverte (`discovery.rs`) : anti-rebond des réponses par couple (appareil, destination).
- Essai réel sur le réseau de développement (Windows, mode démo) : le multicast de LocalSendNAS a détecté un appareil LocalSend tiers présent sur le réseau (protocole v2.0), et un envoi conforme au protocole v2 (`prepare-upload` puis `upload`) a bien été reçu dans la destination visée.

Les tests de bout en bout avec les applications LocalSend iOS, Android, Windows, macOS et Linux sur un vrai NAS figurent dans la liste des tests sur matériel physique ([tests.md](tests.md)). Ils restent **à réaliser**.

## Limites connues

- **Ancienne découverte HTTP** : certaines versions de LocalSend, quand le multicast est bloqué, balaient le sous-réseau en HTTP sur le seul port **53317**. Elles ne trouvent alors que la destination qui écoute sur 53317. Avec le multicast (cas normal), toutes les destinations apparaissent.
- Une destination désactivée cesse d'écouter et de s'annoncer. Elle n'apparaît plus lors des recherches suivantes de LocalSend (une liste déjà affichée peut la garder jusqu'à son actualisation).
- Le nombre de destinations n'est pas limité par le logiciel. Chaque destination ajoute un écouteur TLS (quelques centaines de Ko de mémoire) et une annonce multicast. Une vingtaine de destinations reste raisonnable sur un NAS de 512 Mo.
- Les ports des destinations sont attribués à partir de 53317, en sautant ceux déjà utilisés sur le NAS. La règle de pare-feu déclarée couvre 53317 à 53340 : au-delà de 24 destinations, ajoutez une règle.

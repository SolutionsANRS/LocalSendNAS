# Dépannage

Commencez par la page **Paramètres → Diagnostics** de l'interface. Elle indique :

- l'état du multicast et les interfaces réseau utilisées ;
- les ports de chaque destination, leurs permissions d'écriture et les erreurs récentes ;
- les dernières lignes du journal.

Le bouton **Exporter les diagnostics (ZIP)** produit une archive sans mot de passe, clé, jeton ni PIN, que vous pouvez joindre à un ticket.

## Le NAS n'apparaît pas dans LocalSend

1. **Même réseau** : le téléphone doit être sur le Wi-Fi du même réseau local que le NAS, et pas sur un réseau « invités ».
2. **Destination à l'écoute** : la page Destinations doit afficher « À l'écoute ». Si elle affiche « Port … indisponible », un autre programme utilise ce port : choisissez-en un autre dans **Modifier → Général → Port**.
3. **Pare-feu DSM** : autorisez les applications **LocalSend** et **LocalSendNAS (web)** (voir [installation.md](installation.md#pare-feu)).
4. **Multicast bloqué** : l'isolation des clients Wi-Fi, certains systèmes maillés ou des VLAN séparés bloquent le multicast. Dans **Diagnostics → Réseau et LocalSend**, « Annonces reçues » doit augmenter quand LocalSend est ouvert sur un téléphone. Si ce n'est pas le cas :
   - désactivez l'isolation des clients sur le point d'accès ;
   - ou, dans LocalSend, ajoutez l'appareil manuellement par l'adresse IP du NAS et le port de la destination.
5. Dans LocalSend, actualisez la liste (glisser vers le bas) : la découverte peut prendre quelques secondes.
6. **Plusieurs interfaces réseau** (agrégation, Docker, VPN) : le multicast est envoyé sur chaque interface IPv4. Vérifiez dans Diagnostics que l'interface du réseau local figure dans la liste.

## Le transfert est refusé

Le message de LocalSend et l'historique des **Transferts** indiquent la cause :

| Cause | Solution |
|---|---|
| PIN requis / incorrect | Saisir le PIN de la destination. Après 3 erreurs, attendre 5 minutes |
| Appareil bloqué ou non autorisé | **Paramètres → Appareils** : changer le niveau de confiance ; **Destinations → Sécurité** : liste des appareils autorisés |
| Type ou taille refusé | **Destinations → Règles de réception** |
| Quota atteint, espace insuffisant | Libérer de l'espace ou relever le quota (LocalSendNAS garde 256 Mo de marge sur le volume) |
| Occupé (trop de transferts simultanés) | Attendre, ou augmenter la limite dans **Paramètres → Réception** |
| Refusé par l'administrateur / délai dépassé | Validation manuelle non faite dans le délai (10 minutes par défaut) |
| Maintenance | Une mise à jour est en préparation ; **Mises à jour → Réactiver les transferts** |
| Permission refusée | Donner l'accès en écriture au compte `localsendnas` sur le dossier partagé |

## L'interface ne s'ouvre pas

- Vérifiez que le paquet est **en cours d'exécution** dans le Centre de paquets. S'il s'arrête aussitôt, consultez `/var/packages/localsendnas/var/logs/service-output.log` (DSM 7) en SSH.
- Si vous avez changé le port ou activé HTTPS, utilisez `http(s)://<ip>:<port>`.
- Code d'accès oublié : voir [installation.md](installation.md#code-daccès-oublié).

## Journaux

Dossier `logs` des données du paquet :

- DSM 7 : `/var/packages/localsendnas/var/logs/` ;
- DSM 6.2 : `/var/packages/localsendnas/target/var/logs/`.

Il y a un fichier par jour, conservé 14 jours par défaut. Les secrets y sont masqués.

Pour plus de détails, en SSH :

```sh
sudo synopkg stop localsendnas
sudo -u localsendnas env LSN_LOG=localsendnas=debug /var/packages/localsendnas/target/bin/localsendnas run --data /var/packages/localsendnas/var
# Ctrl+C pour arrêter, puis :
sudo synopkg start localsendnas
```

## Restaurer une sauvegarde

Voir [mises-a-jour.md](mises-a-jour.md#en-cas-de-problème). Les sauvegardes sont aussi listées dans **Paramètres → Sauvegarde**.

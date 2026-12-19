[localsendnas_web]
title="LocalSendNAS (web)"
desc="LocalSendNAS - interface d'administration"
port_forward="no"
dst.ports="53380/tcp"

[localsendnas_localsend]
title="LocalSend"
desc="LocalSendNAS - découverte et réception LocalSend"
port_forward="no"
dst.ports="53317/udp,53317:53340/tcp"

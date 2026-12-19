#!/usr/bin/env bash
# Prints the GitHub release notes of a version: a "which file to download"
# table with direct links, then the CHANGELOG section of that version.
#   scripts/release-notes.sh VERSION OWNER/REPO
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
V="${1#v}" REPO="$2"
U="https://github.com/${REPO}/releases/download/v${V}"

cat <<EOF
## ⬇️ Quel fichier télécharger ?

Cliquez sur le lien de votre NAS, puis installez le fichier dans DSM : **Centre de paquets → Installation manuelle**.

| Votre NAS | DSM 7 | DSM 6.2 |
|---|---|---|
| **DS216**, DS216j, DS218j, DS116, DS416j… (ARMv7) | **[⬇️ LocalSendNAS-armv7-dsm7.spk](${U}/LocalSendNAS-armv7-dsm7.spk)** | [⬇️ LocalSendNAS-armv7-dsm6.spk](${U}/LocalSendNAS-armv7-dsm6.spk) |
| DS218, DS418, DS118, DS220j, DS223j… (ARMv8) | **[⬇️ LocalSendNAS-aarch64-dsm7.spk](${U}/LocalSendNAS-aarch64-dsm7.spk)** | [⬇️ LocalSendNAS-aarch64-dsm6.spk](${U}/LocalSendNAS-aarch64-dsm6.spk) |
| Intel / AMD : DS220+, DS920+, DS1621+… (x86_64) | **[⬇️ LocalSendNAS-x86_64-dsm7.spk](${U}/LocalSendNAS-x86_64-dsm7.spk)** | [⬇️ LocalSendNAS-x86_64-dsm6.spk](${U}/LocalSendNAS-x86_64-dsm6.spk) |

Guide complet : [tutoriel pas à pas](https://github.com/${REPO}/blob/main/TUTORIEL.md).

<sub>Les fichiers dont le nom contient le numéro de version (\`LocalSendNAS-armv7-${V}-dsm7.spk\`…) sont identiques ; ils servent aux mises à jour automatiques, avec \`manifest.json\` et sa signature.</sub>

---

EOF
awk -v v="$V" '$0 ~ "^## \\[" v "\\]" {p=1; next} /^## \[/ {p=0} p' "$ROOT/CHANGELOG.md"

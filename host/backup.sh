#!/usr/bin/env bash
# Writes the whole database to /opt/meldworld/backups and keeps the newest 14.
# It runs every day, before every update and before every restore: sudo /opt/meldworld/backup.sh
set -euo pipefail
cd /opt/meldworld/backups
name="meldworld-$(date -u +%Y%m%d-%H%M%S).dump"
umask 077
trap 'rm -f "$name.part"' EXIT
docker exec meld-postgres pg_dump -U meld -Fc meldworld > "$name.part"
# A copy that cannot be read back is no backup.
docker exec -i meld-postgres pg_restore --list < "$name.part" | grep -q 'TABLE DATA public players'
mv "$name.part" "$name"
ls -1t meldworld-*.dump | tail -n +15 | xargs -r rm -f --
echo "› saved /opt/meldworld/backups/$name"

#!/usr/bin/env bash
# Puts a backup back: sudo /opt/meldworld/restore.sh /opt/meldworld/backups/<file>
# Everything since that backup is lost, so it backs up what is there now first.
set -euo pipefail
[ $# = 1 ] && [ -r "$1" ] || { echo "Usage: sudo $0 <backup file>" >&2; exit 2; }
FILE="$(realpath "$1")"
cd /opt/meldworld
# Copied into the container before anything is touched, since taking a new backup can clear out
# the oldest one.
docker exec -i meld-postgres sh -c 'cat > /tmp/restore.dump' < "$FILE"
docker exec meld-postgres pg_restore --list /tmp/restore.dump | grep -q 'TABLE DATA public players' \
  || { echo "$FILE is not a Meldworld backup." >&2; exit 1; }
if [ "$(docker exec meld-postgres psql -U meld -d meldworld -tAc "SELECT to_regclass('players') IS NOT NULL")" = t ]; then
  ./backup.sh
fi
docker stop meld-server >/dev/null
trap 'docker start meld-server >/dev/null' EXIT
# Into a new database first: if that fails, the one in use is still there.
docker exec meld-postgres dropdb -U meld --if-exists meldworld_restored
docker exec meld-postgres createdb -U meld meldworld_restored
docker exec meld-postgres pg_restore -U meld --exit-on-error -d meldworld_restored /tmp/restore.dump
docker exec meld-postgres dropdb -U meld --force meldworld
docker exec meld-postgres psql -q -U meld -d postgres -c 'ALTER DATABASE meldworld_restored RENAME TO meldworld'
docker exec meld-postgres rm -f /tmp/restore.dump
echo "› restored $(basename "$FILE")"

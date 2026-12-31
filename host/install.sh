#!/usr/bin/env bash
# Sets up the public server on a new Debian 13 machine, and updates one that is already running.
# Run it from the unpacked package: sudo ./install.sh
# An update ends every run in progress. Accounts and banked items are saved first.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
[ "$(id -u)" = 0 ] || { echo "Run this with sudo." >&2; exit 1; }
FROM="$(cd "$(dirname "$0")" && pwd)"
HOME_DIR=/opt/meldworld

if ! docker compose version >/dev/null 2>&1; then
  echo "› installing Docker"
  apt-get update -q
  apt-get install -y -q docker.io docker-cli docker-compose
fi
if ! dpkg -s unattended-upgrades >/dev/null 2>&1; then
  echo "› turning on automatic security updates"
  apt-get update -q
  apt-get install -y -q unattended-upgrades
fi
printf 'APT::Periodic::Update-Package-Lists "1";\nAPT::Periodic::Unattended-Upgrade "1";\n' \
  > /etc/apt/apt.conf.d/20auto-upgrades

# 1 GB of memory is tight, so give the machine somewhere to put what it is not using.
if [ -z "$(swapon --noheadings --show)" ] && [ ! -e /swapfile ]; then
  echo "› adding 1 GB of swap"
  dd if=/dev/zero of=/swapfile bs=1M count=1024 status=none
  chmod 600 /swapfile
  mkswap /swapfile >/dev/null
  if swapon /swapfile; then
    echo '/swapfile none swap sw 0 0' >> /etc/fstab
  else
    echo "  this machine does not allow swap; carrying on without it" >&2
    rm -f /swapfile
  fi
fi

install -d -m 700 "$HOME_DIR" "$HOME_DIR/backups"
if [ ! -e "$HOME_DIR/meld.env" ]; then
  install -m 600 "$FROM/meld.env.example" "$HOME_DIR/meld.env"
  printf '\n# Made by install.sh. The database keeps the first one it was given, so do not change it.\nMELD_PGPASSWORD=%s\n' \
    "$(od -An -N24 -tx1 /dev/urandom | tr -d ' \n')" >> "$HOME_DIR/meld.env"
fi
if grep -q '^MELD_SITE=play.example.com' "$HOME_DIR/meld.env"; then
  echo "Now put your server's name and your own address in it, then run this again:"
  echo "  sudo nano $HOME_DIR/meld.env"
  exit 0
fi

if [ -n "$(docker ps -q -f name=^meld-postgres$)" ]; then
  "$HOME_DIR/backup.sh"
fi

if [ "$FROM" != "$HOME_DIR" ]; then
  for f in compose.yml Caddyfile meld.env.example; do install -m 644 "$FROM/$f" "$HOME_DIR/$f"; done
  for f in install.sh backup.sh restore.sh; do install -m 755 "$FROM/$f" "$HOME_DIR/$f"; done
  VERSION="$(cat "$FROM/VERSION")"
  echo "› loading version $VERSION"
  docker load -q -i "$FROM/server-image.tar"
  sed -i '/^MELD_VERSION=/d' "$HOME_DIR/meld.env"
  echo "MELD_VERSION=$VERSION" >> "$HOME_DIR/meld.env"
fi

cat > /etc/systemd/system/meld-backup.service <<UNIT
[Unit]
Description=Back up the Meldworld database
[Service]
Type=oneshot
ExecStart=$HOME_DIR/backup.sh
UNIT
cat > /etc/systemd/system/meld-backup.timer <<UNIT
[Unit]
Description=Back up the Meldworld database every day
[Timer]
OnCalendar=*-*-* 09:00:00 UTC
Persistent=true
[Install]
WantedBy=timers.target
UNIT
systemctl daemon-reload
systemctl enable --now meld-backup.timer >/dev/null

cd "$HOME_DIR"
docker compose --env-file meld.env pull -q postgres caddy
docker compose --env-file meld.env up -d --wait --wait-timeout 180
# Caddy reads its file only when it starts, and compose does not notice that the file changed.
docker compose --env-file meld.env restart caddy
# The disk is small, and an older version comes back by installing its package.
docker image prune -af >/dev/null
echo "› running version $(sed -n 's/^MELD_VERSION=//p' meld.env)"

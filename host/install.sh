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
# Some updates count for nothing until a restart. This one waits for the quiet hour after the backup,
# and happens only when an update asked for it.
printf 'Unattended-Upgrade::Automatic-Reboot "true";\nUnattended-Upgrade::Automatic-Reboot-Time "09:30";\n' \
  > /etc/apt/apt.conf.d/52meld-reboot

# Google's sign-in proxy is the only way to remote login. This is for the day that rule is wrong.
install -d -m 755 /etc/ssh/sshd_config.d
printf 'PermitRootLogin no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nX11Forwarding no\nAllowAgentForwarding no\nMaxAuthTries 3\n' \
  > /etc/ssh/sshd_config.d/10-meld.conf
if command -v sshd >/dev/null; then sshd -t && systemctl reload ssh; fi

# Nothing here sends mail, looks for other machines nearby or is managed from Google's console.
systemctl disable -q --now exim4 google-osconfig-agent serial-getty@ttyS0 2>/dev/null || true
install -d -m 755 /etc/systemd/resolved.conf.d
printf '[Resolve]\nLLMNR=no\nMulticastDNS=no\n' > /etc/systemd/resolved.conf.d/meld.conf
if systemctl -q is-active systemd-resolved; then systemctl restart systemd-resolved; fi

cat > /etc/sysctl.d/60-meld.conf <<'KERNEL'
kernel.kptr_restrict = 2
kernel.dmesg_restrict = 1
kernel.unprivileged_bpf_disabled = 1
net.core.bpf_jit_harden = 2
kernel.yama.ptrace_scope = 2
net.ipv4.conf.all.accept_redirects = 0
net.ipv4.conf.default.accept_redirects = 0
net.ipv4.conf.all.send_redirects = 0
net.ipv4.conf.all.accept_source_route = 0
net.ipv4.tcp_syncookies = 1
KERNEL
sysctl -q --system >/dev/null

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

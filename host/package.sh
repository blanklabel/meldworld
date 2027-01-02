#!/usr/bin/env bash
# Builds the server for a rented machine and packs it with everything the machine needs:
#   host/package.sh [amd64|arm64]   → dist/meldworld-server-<arch>.tar.gz
# Needs Docker. Google's free e2-micro is amd64.
set -euo pipefail
ARCH="${1:-amd64}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
VERSION="$(git rev-parse --short=10 HEAD)"
[ -z "$(git status --porcelain -- Cargo.toml Cargo.lock balance shared server host .dockerignore)" ] \
  || VERSION="$VERSION-changed-$(date +%H%M%S)"
# A game already downloaded cannot be updated from here, so ask before one is broken.
RELEASED="$(git tag --list 'v*' --sort=-v:refname --merged HEAD | head -1)"
if [ -n "$RELEASED" ] && number="$(git show "$RELEASED:shared/meld-proto/src/lib.rs" | grep '^pub const PROTOCOL: ')" \
  && grep -qxF "$number" shared/meld-proto/src/lib.rs && ! git diff --quiet "$RELEASED" -- shared/meld-proto; then
  echo "! shared/meld-proto has changed since $RELEASED and PROTOCOL has not. If that game can no longer" >&2
  echo "  play on this server, raise PROTOCOL and release a new game with it." >&2
fi
docker buildx build --platform "linux/$ARCH" --load -f host/Dockerfile -t "meld-server:$VERSION" .
OUT="$(mktemp -d)"
trap 'rm -rf "$OUT"' EXIT
mkdir "$OUT/meldworld-server"
cp host/{compose.yml,Caddyfile,meld.env.example,install.sh,backup.sh,restore.sh} "$OUT/meldworld-server/"
echo "$VERSION" > "$OUT/meldworld-server/VERSION"
docker save "meld-server:$VERSION" -o "$OUT/meldworld-server/server-image.tar"
mkdir -p dist
COPYFILE_DISABLE=1 tar --no-xattrs -C "$OUT" -czf "dist/meldworld-server-$ARCH.tar.gz" meldworld-server
echo "› dist/meldworld-server-$ARCH.tar.gz (version $VERSION)"

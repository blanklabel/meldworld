# MELDWORLD — one place for the commands you actually run.
#
#   make play         → boot everything + the native desktop window (packed assets)
#   make play-dev     → same, but hot-reload loose assets from disk (dev loop)
#   make test         → run the end-to-end test suite
#   make help         → list all targets
#
# play / play-dev boot a local Postgres that keeps your saves in ~/.meldworld/pg, and
# the server on $(MELD_ADDR). Requires a local Postgres install
# (initdb/pg_ctl/createdb on PATH). Native is the only client — the browser/wasm
# build is gone (see `make play-solo` for a zero-setup one-file run).

MELD_ADDR ?= 127.0.0.1:18090
SERVE     := client/scripts/serve.sh
# Your saves. Kept apart from the Postgres on 5433 that tests and other worktrees share:
# that one belongs to whichever checkout booted first, and goes when its target/ does.
SERVE_PLAY := MELD_PGDATA="$${MELD_PGDATA:-$$HOME/.meldworld/pg}" MELD_PGPORT="$${MELD_PGPORT:-5435}" MELD_PGSOCK="$${MELD_PGSOCK:-/tmp/meldworld-play}" $(SERVE)
PORT      := $(word 2,$(subst :, ,$(MELD_ADDR)))
DIST      := $(CURDIR)/client/crates/meld-client/dist
URL       := http://$(MELD_ADDR)

# The self-contained ("play-solo"/"dist") build lives in the client workspace and
# writes to its target dir — honour a shared CARGO_TARGET_DIR if one is set, else
# the per-workspace client/target. `meld-client` is the default-run binary name.
CLIENT_TARGET ?= $(if $(CARGO_TARGET_DIR),$(CARGO_TARGET_DIR),$(CURDIR)/client/target)
SOLO_BIN      := $(CLIENT_TARGET)/release/meld-client
DIST_OUT      := $(CURDIR)/dist
DIST_NAME     := meldworld-$(shell uname -s | tr '[:upper:]' '[:lower:]')-$(shell uname -m)

# owner/repo from the origin remote (handles git@ and https forms), for the URLs
# `make release` prints. Empty if there's no GitHub origin.
GH_SLUG := $(shell git remote get-url origin 2>/dev/null | sed -E 's|^.*github\.com[:/]||; s|\.git$$||')

export MELD_ADDR

.DEFAULT_GOAL := help
.PHONY: help play play-dev play-solo dist host-package release look server smoke check \
        check-server check-world check-world-unit check-world-integration \
        check-client test stop

help:
	@echo "MELDWORLD — common tasks:"
	@echo ""
	@echo "  make play         Boot Postgres + server + the native desktop window,"
	@echo "                     with all art PACKED into the binary (release build —"
	@echo "                     representative + robust; first build is slow)."
	@echo "  make play-dev     Same, but a debug build that hot-reloads loose assets"
	@echo "                     from disk — the fast art/UI iteration loop."
	@echo "  make play-solo    Run the SELF-CONTAINED build: one native window, server"
	@echo "                     baked in (in-memory DB, no Postgres, no config). Great"
	@echo "                     for a quick local try; state is ephemeral (resets on exit)."
	@echo "  make dist         Build the shippable single-file QA binary (embeds the"
	@echo "                     server + all assets). Hand the one file to a remote tester;"
	@echo "                     they just run it — no Rust, no Postgres, nothing beside it."
	@echo "  make host-package  Pack the server for a rented machine, with its database and"
	@echo "                     encryption (docs/hosting.md; needs Docker)."
	@echo "  make release VERSION=v0.1.0"
	@echo "                     Tag latest main + push it → CI builds the win/mac/linux"
	@echo "                     binaries and attaches them to a GitHub Release."
	@echo "  make look         HD-2D render look-dev scene (standalone; tune it live, native)."
	@echo "  make server       Boot Postgres + server only (no client)."
	@echo "  make smoke        Headless client run against the server (exits 0 on victory)."
	@echo "  make check        Build + lint + test BOTH workspaces (no Postgres needed)."
	@echo "                     What CI runs; run it before opening a PR."
	@echo "  make test         Run the end-to-end test suite (throwaway Postgres)."
	@echo "  make stop         Stop the local server (Postgres is left running)."
	@echo ""
	@echo "  build your party of 4 on the Join screen (keys 1-4), or preset it, e.g.:"
	@echo "    MELD_PARTY=squire,psyker,resonant,squire make play   (or MELD_CLASS=psyker for the lead)"

# The native desktop window is how we play. `make play` boots Postgres + the server
# (serve.sh) and runs the client with art PACKED into the binary (embedded-assets)
# in release — representative + robust (no loose-file descriptor storms). First build
# is slow (embeds ~84 MB); leave it running (Ctrl-C to stop).
play:
	$(SERVE_PLAY) cargo run -p meld-client --features embedded-assets --release

# The fast iteration loop: a debug build that loads loose assets from disk, so art
# and UI hot-reload without a rebuild. Same server/Postgres as `make play`.
play-dev:
	$(SERVE_PLAY) cargo run -p meld-client

# The self-contained build: a single native binary that boots the whole server
# in-process (in-memory DB + embedded balance — no Postgres, no separate server)
# and embeds every asset, then opens the game window. Nothing to set up; state is
# ephemeral. Built from the client workspace with the `embedded-server` feature.
# `play-solo` runs it straight; `dist` packages the release binary to hand off.
play-solo:
	@echo "→ Building + running the self-contained game (first build is slow — server + Bevy + 84MB of assets)…"
	cd client && cargo run -p meld-client --features embedded-server --release

# The server for a rented machine (docs/hosting.md). ARCH=arm64 for an Arm host.
host-package:
	@host/package.sh $(or $(ARCH),amd64)

dist:
	@echo "→ Building the shippable single-file QA binary (release; first build is slow)…"
	cd client && cargo build -p meld-client --features embedded-server --release
	@mkdir -p "$(DIST_OUT)"
	@cp "$(SOLO_BIN)" "$(DIST_OUT)/$(DIST_NAME)"
	@echo ""
	@echo "✔ Self-contained QA binary:  $(DIST_OUT)/$(DIST_NAME)"
	@echo "  size: $$(du -h "$(DIST_OUT)/$(DIST_NAME)" | cut -f1)   (one file — no Postgres, no assets folder, no config)"
	@echo "  Hand it to a tester; they just run it. Party/flags still work via env, e.g.:"
	@echo "    MELD_PARTY=squire,psyker,resonant,squire $(DIST_OUT)/$(DIST_NAME)"

# Cut a cross-platform QA release. Tags the LATEST origin/main (not your local
# branch — releases ship canonical main, and this sidesteps tagging an orphaned
# commit) with VERSION, then pushes the tag. The `dist` GitHub Actions workflow
# picks up the `v*` tag, builds for win/mac/linux (x86-64 and ARM64)/Android/iOS, and attaches
# them to a GitHub Release. Builds happen in CI, so this is quick + local-toolchain
# free. Needs only git + a GitHub origin.
#
#   make release VERSION=v0.1.0
release:
	@if [ -z "$(VERSION)" ]; then echo "✗ VERSION is required, e.g.  make release VERSION=v0.1.0"; exit 1; fi
	@case "$(VERSION)" in v*) ;; *) echo "✗ VERSION must start with 'v' to match the dist workflow (got '$(VERSION)')"; exit 1;; esac
	@echo "→ Fetching latest origin/main…"
	@git fetch -q origin main
	@if git rev-parse -q --verify "refs/tags/$(VERSION)" >/dev/null || git ls-remote --tags --exit-code origin "$(VERSION)" >/dev/null 2>&1; then \
		echo "✗ tag $(VERSION) already exists (local or remote) — pick a new version"; exit 1; \
	fi
	@echo "→ Tagging origin/main ($$(git rev-parse --short origin/main)) as $(VERSION) and pushing…"
	@git tag -a "$(VERSION)" origin/main -m "MELDWORLD $(VERSION) — self-contained QA builds (win/mac/linux/android/ios)"
	@git push origin "$(VERSION)" || { git tag -d "$(VERSION)" >/dev/null; echo "✗ push failed; removed the local tag. Nothing published."; exit 1; }
	@echo ""
	@echo "✔ Pushed $(VERSION). CI is building every platform now (about 40 minutes)."
	@echo "  Actions:  https://github.com/$(GH_SLUG)/actions/workflows/dist.yml"
	@echo "  Release:  https://github.com/$(GH_SLUG)/releases/tag/$(VERSION)   (it appears once every platform has built; if one fails, re-run that job)"

# HD-2D render look-dev scene — a standalone diorama (no Postgres/server) for
# tuning the camera / bloom / tilt-shift DoF / fog live with the keyboard. The
# on-screen readout prints the current values so we can bake in a look. Native
# only (the post stack needs a real GPU).
look:
	cd client && cargo run --bin hd2d

# Server only — handy for pointing your own client/tests at it. Blocks until Ctrl-C.
server:
	$(SERVE) bash -c 'echo "server ready at $$MELD_SERVER — Ctrl-C to stop"; tail -f /dev/null'

smoke:
	$(SERVE) cargo run -p meld-client --bin smoke

# Everything that does not need Postgres, across BOTH workspaces — the one command CI runs
# (`.github/workflows/check.yml`) and the one to run before opening a PR.
#
# It covers both on purpose. The Bevy client is a SEPARATE cargo workspace sharing only
# `meld-proto` by path, so `cargo test --workspace` at the root never touches it: a variant
# added to a shared enum can pass every server check and still leave the game unbuildable.
# That is not hypothetical — `ConsumableEffect::ThrownAll` did exactly that (#264/#268) and
# `main` could not build the client until someone tried.
#
# `clippy --all-targets` is doing double duty: it COMPILES every target including the `qa/`
# tests, so a broken test there fails here even though the suite itself needs a database and
# runs in `make test`.
# ⚠️ **THE TWO HALVES ARE SEPARATE TARGETS SO CI CAN RUN THEM IN PARALLEL.**
#
# One job doing both was taking 49-83 minutes against a 75-minute timeout, so `main` was
# red-by-timeout roughly a third of the time — and a gate that fails on its own schedule
# trains everyone to ignore the light, which is the same reasoning that keeps the `qa/`
# suite out of CI. The halves are genuinely independent: separate cargo workspaces sharing
# only `meld-proto` by path, and nothing in one's tests reads the other's output.
#
# `make check` still runs BOTH, which is the property worth protecting: the command that
# gates a merge is the command a developer runs, so the two cannot drift. Adding a check
# still means editing this file rather than the workflow — put it in the half it belongs to.
#
# ⚠️ **GENERATING WORLDS IS NOT IN `check`.** It is most of an hour, and the first release is
# the dungeons, so `check-world` runs only for a change to the world itself: CI looks at what
# the change touches, or for the label `world`. `DELVE_USES` is the part of `meld-world` a
# delve does play with, and that is always run.
DELVE_USES := abilities:: tempo_tests:: approach_tests:: chest_ gear loot affix smith forge troph potion

check-server:
	@echo "→ server workspace: clippy (all targets, warnings are errors)"
	cargo clippy --workspace --all-targets -- -D warnings
	@echo "→ server workspace: tests (meld-qa needs Postgres — that is 'make test')"
	cargo test --workspace --exclude meld-qa --exclude meld-world
	cargo test -p meld-world --lib -- $(DELVE_USES)

check-world: check-world-unit check-world-integration

check-world-unit:
	@echo "→ meld-world: unit and doc tests"
	cargo test -p meld-world --lib
	cargo test -p meld-world --doc

check-world-integration:
	@echo "→ meld-world: integration tests"
	cargo test -p meld-world --test '*'

check-client:
	@echo "→ client workspace: clippy (all targets, warnings are errors)"
	cd client && cargo clippy -p meld-client --all-targets -- -D warnings
	@echo "→ client workspace: tests"
	cd client && cargo test -p meld-client

check: check-server check-client
	@echo ""
	@echo "✔ check passed — both workspaces build clean and their DB-free tests pass."
	@echo "  Changed how worlds are generated? Run 'make check-world' too."
	@echo "  Postgres-backed conformance is 'make test'."

# `--no-fail-fast`: each qa test is its own binary, and cargo stops at the FIRST one that
# fails — so a single red test silently skips every binary after it and the run still reads
# as "one failure". A stale `dungeon_trap_death` hid real breakage in the potion, portal and
# harvest tests that way for a whole session. Run them all, always.
test:
	bash qa/scripts/local_pg.sh cargo test -p meld-qa --no-fail-fast

stop:
	@lsof -ti tcp:$(PORT) 2>/dev/null | xargs -r kill 2>/dev/null || true
	@echo "server on port $(PORT) stopped (Postgres left running; 'make test'/'make play' reuse it)."

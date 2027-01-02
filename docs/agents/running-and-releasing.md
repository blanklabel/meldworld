# Running, shipping and hosting

Windows, the single-file build, the phone apps, which server the game plays on, and the public server. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## On Windows

- **`make play` needs `MELD_PGSOCK` set to a native Windows path**, e.g.
  `MELD_PGSOCK=C:/code/meldworld/target/pg-sock make play`. `serve.sh` defaults the Postgres
  socket directory to `/tmp/meldworld-pg`, and that path sits inside the `-o "-p … -k …"`
  argument handed to `pg_ctl`, so Git Bash never translates it and native `postgres.exe`
  fails with *could not create lock file "/tmp/meldworld-pg/.s.PGSQL.5433.lock"*.
- **Never force the DX12 backend (`WGPU_BACKEND=dx12`).** Without `dxcompiler.dll` beside
  the game, Bevy falls back to the **FXC** shader compiler, which compiles this game's
  pipelines for **about two minutes on every launch**, with nothing cached between runs:
  black screen, then sky only, then the world popping in piece by piece, the ground last.
  Measured on an i5-10300H/RTX 3050 laptop, same build: DX12 still had not drawn the
  ground at +115 s and ran at ~15 FPS; the default, **Vulkan**, drew the whole world by
  +8 s and ran at ~75 FPS with no stalls. Leave the backend alone and wgpu picks Vulkan.
  (DX12 had been forced to dodge a Vulkan "Out of Memory" crash; that was VRAM exhausted
  by the whole art library loading at startup, and is fixed.)
- **Don't build while a Postgres-backed game is running.** A heavy compile has taken the
  throwaway Postgres down mid-session with `0xC0000142` (`STATUS_DLL_INIT_FAILED`), after
  which every login is an internal server error. Stop it first
  (`pg_ctl -D target/pg stop -m fast`); `serve.sh` restarts it on the next `make play`.
- **`Can't select current monitor on window creation` is harmless** and fires every launch.

## The single-file build

For handing the game to someone who just wants to *play it* — remote QA, a
demo — there is a single-file native build that needs **no Postgres, no server
process, no Rust toolchain, and no files beside it**. `make dist` produces one
executable (`dist/meldworld-<os>-<arch>`); the tester runs it and the game window
opens. `make play-solo` builds and runs it in place for a quick local try.

It's the `meld-client` binary built with the `embedded-server` feature (native
only): `main()` boots the whole authoritative server on a background thread with
an **in-memory** DB ([`meld-db`](../../server/crates/meld-db/src/lib.rs) `Backend::Mem`,
selected by a `memory://` URL) and the **embedded** balance
([`meld-balance`](../../server/crates/meld-balance/src/lib.rs) `EMBEDDED_DEFAULT`), on
an ephemeral localhost port; [`bevy_embedded_assets`](../../client/crates/meld-client/src/main.rs)
bakes all 84 MB of assets into the file. Everything is **ephemeral** — accounts,
Vault, progression live in RAM and reset on exit (a clean slate every launch),
which is what you want for QA. The party/flag env vars (`MELD_PARTY`,
`MELD_CLASS`, `MELD_AUTOPLAY`) still apply. This does **not** touch the normal
server/Postgres path — default builds are unchanged.

`make dist` builds for the host OS/arch only. For **cross-platform** binaries
(Windows `.exe`, macOS, Linux on x86-64 and ARM64) there's a `dist` GitHub Actions workflow
([`.github/workflows/dist.yml`](../../.github/workflows/dist.yml)) that runs the same
`embedded-server` release build on each native runner — no flaky cross-compiling. It also builds
the phone apps (below).
It runs on every merge to `main` (binaries are downloadable run artifacts — the
"latest main" build), on demand from the Actions tab ("dist" → "Run workflow"),
and on a `v*` tag (which also attaches every platform's file to a GitHub Release, and makes none if one of them failed).
`make release VERSION=v0.1.0` is the one-liner for the tag path: it tags the
latest `origin/main` and pushes, and CI does the rest.

## Phones, servers and hosting

**The phone apps** are the same game with its server inside (`own-server`), and their assets
beside it as files. `client/scripts/build_android.sh` makes the APK from the `meld-android` crate,
which lists its own dependencies, so a new one in `meld-client` goes there too.
`client/scripts/build_ios.sh sim|device` makes an app for the simulator or an unsigned `.ipa`, which a
phone refuses until it is signed. A crate with no phone support belongs in `meld-client`'s
`cfg(not(any(target_os = "android", target_os = "ios")))` list. A phone's graphics driver can quit the app
while it compiles a shader, and no build or test here shows it: a PowerVR chip (Pixel 10 and later) is spared Bevy's
occlusion culling for that ([`phone_gpu.rs`](../../client/crates/meld-client/src/phone_gpu.rs), `SC-37`), so run the
APK on a phone before a release, and read `adb logcat` for `Fatal signal`. With no name or password, Play
starts as a guest on the phone's own server, unless somebody typed in another one. A phone's keyboard comes up only for a box marked
`TypingBox` ([`phone_keys.rs`](../../client/crates/meld-client/src/phone_keys.rs), `SC-31`), which also keeps the box
above the keyboard and turns what is written into keys, so a new box needs the marker and no more.

**Which server the game plays on** is decided in [`server.rs`](../../client/crates/meld-client/src/server.rs)
(`SC-20`): `MELD_SERVER`, else the Server box as somebody last changed it, else the `MELD_DEFAULT_SERVER`
it was built with, else our own `play.meldworld.net` in a build with its own server (`SC-33`), else this computer.
Such a build starts its own server unless `MELD_SERVER` names another one on this computer, and plays
there as a guest when no name is typed. Autoplay and capture runs never read or keep the box, and never go to our server. Addresses are read by
`meld_proto::address`, for the game and for agents alike. Only certificates from public authorities are
trusted, so a home-made one is refused.

**The public server** is packed by `make host-package` from [`host/`](../../host/) and run as
[`docs/hosting.md`](../hosting.md) says. Anybody may make an account there, so many a day for each
address (`SC-35`, `meld_api::door`). `MELD_PUBLIC=1` turns the limits on and trusts `X-Forwarded-For`, so
set it only behind a web server. **A change a downloaded game could not read needs `PROTOCOL` raised**
(`SC-36`), and the new game released with the server. Asked to stop, the server ends without ending anybody's run as a death and
waits for what the loop queued to be saved, so a new write belongs in `DbWrite` or an awaited call,
never in a loose `tokio::spawn`.

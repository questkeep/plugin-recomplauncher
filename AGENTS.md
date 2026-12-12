# AGENTS.md

Guide for humans and coding agents working on the Questkeep plugin RecompLauncher (`recomplauncher`).

## Commands

| Task | Command |
|---|---|
| Format check / clippy / tests | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` |
| Build `provider.wasm` (needs `rustup target add wasm32-wasip2`) | `pnpm build`, `./build.sh` or `./build.ps1` |
| Script tests (release tooling, zip, manifest rules) | `pnpm test` |
| Pack `dist/recomplauncher-<version>.zip` (checks `plugin.json`, prints sha256 and size) | `node scripts/pack.mjs` |
| Add a changeset (every user-visible PR) | `pnpm changeset add <major\|minor\|patch> "summary"` |
| Version, pending changesets, next version | `pnpm changeset status` |

CI (`.github/workflows/ci.yml`) and the release build run on `ubuntu-latest`.
Locally on Windows run cargo from PowerShell or cmd, not Git Bash (its `link` shadows MSVC's
`link.exe`); `build.ps1` is the Windows convenience script next to `build.sh`.
Never invoke `python` in scripts: on stock Windows it is a Microsoft Store stub that hangs.

## Layout

- `src/lib.rs`: the `Provider` (finding RecompLauncher through the SDK: `known_folder`, the "Apps"
  list; caching `library.json` and the catalog until they change; every store method).
- `src/detect.rs`: where RecompLauncher's program and data folder are on Windows, Linux and macOS
  (portable install, AppImage, Flatpak); pure logic over the paths the SDK gives, tested natively
  against temp folders.
- `src/library.rs` (`library.json`), `src/catalog.rs` (`cache/pc-catalog.json`,
  `cache/play-scores.json`), `src/extras.rs` (achievements, releases as news): parsing, no SDK
  calls besides model types.
- `src/recomp.rs`: games, play actions, details, images and categories from the parsed files.
- `tests/fixtures/data`: a made-up RecompLauncher data folder. Never copy a real `library.json`
  into it (it holds the user's paths); never read `shared-keys/` of a real data folder.
- `plugin.json`: manifest and permissions (`filesystem: "read"`, `registry: "read"`, `http: ["recompstore.com"]` (image host only), `launcher.uriSchemes: ["recomplauncher"]`,
  `launcher.processNames` for "Close after playing"). `scripts/manifest.mjs` checks it with the
  plugin host's rules. `icon.svg` (RecompLauncher's app icon) and `store-icon.svg` (its mark in
  `currentColor`, compiled in as `icon_svg()`), GPL-3.0, see `THIRD_PARTY_NOTICES.md`.
- `Cargo.toml`: the SDK is a git dependency pinned to the Questkeep release tag `v0.8.0`. `registry/meta.json` and `registry/min-app` (0.8.0): the registry listing
  and the lowest Questkeep version that runs the plugin. `scripts/`: `pack.mjs`, `manifest.mjs`,
  `zip.mjs`, `release/`. `docs/RELEASING.md` describes the release.

## Conventions

- **Ids never change.** The store id is `recomplauncher`; a game's id is RecompLauncher's catalog
  id, or `<recomp>--<game>` for a game of a recomp that carries several. Questkeep stores games by
  them, and `--play` and `recomplauncher://game/<id>` take them as they are.
- **Do not invent facts about RecompLauncher.** Its source is at
  <https://github.com/elripalda/RecompLauncher> (GPL-3.0): read it, cite it in the README's "How
  it works", and re-implement, never copy. Choose the conservative behavior when the source doesn't say, and say
  so there.
- Paths reported to Questkeep are below `/host` (through `host_path`), never with a `..` part (it
  is not translated). Paths read from RecompLauncher's files go through `host_path`.
- Every file is read leniently: a field of an unexpected type counts as missing, a broken record
  is skipped with `log::warn`; one odd entry never fails the sync.
- **No web requests by the plugin.** Everything comes from RecompLauncher's own files; image URLs are
  downloaded by Questkeep, only from hosts in `permissions.http`. Keep that list to the image hosts the
  catalog uses (`recompstore.com`; checked against a real catalog: cover, hero, icon, logo and `project_*`
  art are all there). Every URI scheme an action opens goes into `launcher.uriSchemes`.
- No `unwrap()`/`expect()` outside tests.
- **Toolchain pins:** `mise.toml` pins exact versions; `.github/workflows/update-toolchain.yml` (calls
  `questkeep/workflows`) lists every pinned tool in its `tools` input with a version label. **When you
  add or remove a tool in `mise.toml`, update that list in the same change.**
- Conventional Commits. Every user-visible change adds a changeset; docs/CI-only changes do not.
- Agents testing on the maintainer's PC must not open windows or take focus: never start a game or
  RecompLauncher. Check the plugin by loading `provider.wasm` in Questkeep's plugin host
  (`questkeep-plugins`' `PluginManager::install` on this folder) instead.
- Never commit `provider.wasm`, `dist/` or `target/`: they are build output.

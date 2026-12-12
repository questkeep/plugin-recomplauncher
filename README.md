# RecompLauncher plugin for Questkeep

A [Questkeep](https://github.com/questkeep/questkeep) store plugin for
[RecompLauncher](https://recomplauncher.com), the launcher for PC recomps and ports. The recomps you
installed with RecompLauncher become games in Questkeep, with their art, details, news,
achievements and play time, and they start through RecompLauncher, so its settings, Easy Setup and
cloud saves still apply. It is written in Rust, compiled to WebAssembly (`wasm32-wasip2`) and runs in
Questkeep's plugin sandbox.

## Requirements

- RecompLauncher on Windows, Linux or macOS (checked on Windows with RecompLauncher 0.90 beta 69).
- Questkeep 0.8.0 or newer (plugin API version 1 with the add-game sections, the launcher
  permission and command-line tracking).

The plugin asks for read-only access to your files and the Windows registry
(`permissions.filesystem` and `permissions.registry`), which Questkeep shows when you install it.
It uses them only to find RecompLauncher and to read its data folder; it makes **no web requests**
itself (`http` lists only `recompstore.com`, where the catalog's art is, which Questkeep loads) and writes
nothing. It may close RecompLauncher after a game
(`permissions.launcher.processNames`), only when you turn that on, and starts games through its
`recomplauncher://` link (`permissions.launcher.uriSchemes`).

## Install

- **From the plugin browser** (once the plugin is listed in the registry): Questkeep, Settings,
  Plugins, Browse plugins…, search for "RecompLauncher", Install.
- **From a zip:** download `recomplauncher-<version>.zip` from the
  [releases](https://github.com/questkeep/plugin-recomplauncher/releases), then Settings, Plugins,
  "Install from file…".

Then sync your library. There is nothing to set up: the plugin finds RecompLauncher by itself.

## What you get

| In Questkeep | From RecompLauncher |
|---|---|
| **Games** | Every installed recomp. A recomp that carries several games (Athelas: The Fellowship of the Ring, The Two Towers, ...) is one game per game, as in RecompLauncher. Games you kept in RecompLauncher's library without installing them (Add to Library, Save) are listed as not installed. |
| **Names** | The game the recomp is of ("The Legend of Zelda: Link's Awakening"), as RecompLauncher names the shortcuts it adds to Steam. Turn on **Name games after the recomp** to get RecompLauncher's own names ("LAS Recomp"). |
| **Play** | Starts the game through RecompLauncher (`recomplauncher --play <id>`, what its own Steam and Start menu shortcuts run). Questkeep counts the time while anything runs in or from the game's folder. |
| **Play time, last played** | RecompLauncher's own numbers; Questkeep keeps the larger and later of its own and these. |
| **Install, Uninstall, Show in RecompLauncher** | Open the game's page in RecompLauncher (`recomplauncher://game/<id>`), where Install and the Manage menu are. RecompLauncher has no command that installs or uninstalls by itself. |
| **Launch profiles** (extra arguments) | Start the game's own program with the arguments, without RecompLauncher (it cannot pass extra arguments). Only for recomps whose program RecompLauncher recorded; its settings and cloud saves are then not applied. |
| **Details** | From RecompLauncher's catalog: the recomp's summary and the game's description, release date, developers, publishers, genres, series, modes, features, tags (with the original console), the systems it runs on, the IGDB rating, the players' "how did it run" score, links to RecompLauncher's page, the source code and IGDB. |
| **Cover, background, icon** | Pictures you set in RecompLauncher first, then the catalog's art (cover, hero, icon); icons also from the release's `icon.png`. |
| **News** | The project's latest releases, as RecompLauncher last fetched them. |
| **Achievements** | RecompLauncher's achievements, where your account has them (RecompLauncher fetches the lists only for accounts its website lets use achievements). |
| **Categories** | Your RecompLauncher **Favorites**; with **Categories for the original consoles** also one per console ("Nintendo 64", "Xbox 360"). |
| **Open launcher, Close after playing** | Opens RecompLauncher from the title bar's rocket menu. "Close RecompLauncher after playing" (in the store's row in Settings) quits it with `recomplauncher --quit`. |
| **Add game menu** | **Add, Recomp from RecompLauncher** opens RecompLauncher; Questkeep picks up the recomp you install there. **Buy from, RecompLauncher** opens recomplauncher.com. |

Both options are in Settings, Stores and accounts, RecompLauncher.

Not offered: signing in to a RecompLauncher account (its sign-in is a device code confirmed on the
website, which Questkeep's sign-in window cannot do, and RecompLauncher keeps the play time locally
anyway), and how many people play right now (RecompLauncher has no such number).

### Finding RecompLauncher

- **Windows:** the program from RecompLauncher's entry in the "Apps" list, else
  `%LOCALAPPDATA%\RecompLauncher\recomplauncher.exe`. The data folder is
  `%APPDATA%\com.recomplauncher.app`, or `data` next to the program for a portable install (a
  `portable` or `portable.txt` file next to it).
- **Linux:** `recomplauncher` in `/usr/bin`, `/usr/local/bin`, `/opt/recomplauncher`, `/bin` or
  `~/.local/bin`, or a `RecompLauncher*.AppImage` in `~/Applications` or your home folder, with
  `~/.local/share/com.recomplauncher.app`; else the Flatpak
  (`flatpak run com.recomplauncher.RecompLauncher`) with
  `~/.var/app/com.recomplauncher.RecompLauncher/data/com.recomplauncher.app`.
- **macOS:** `RecompLauncher.app` in `/Applications` or `~/Applications`, with
  `~/Library/Application Support/com.recomplauncher.app`.

Without the program (an AppImage elsewhere, say) the games are still listed while the data folder
exists, and start through their own program where RecompLauncher recorded it.

## How it works

What the plugin does, and what it is based on. Facts are from RecompLauncher's source code at
[elripalda/RecompLauncher](https://github.com/elripalda/RecompLauncher) (GPL-3.0, `main`, version
0.90.0-beta.70) unless noted; no code of it is used.

**Established from the source**

- RecompLauncher keeps its library in `library.json` in its data folder (`src-tauri/src/library.rs`).
  `installed` has one record per recomp, keyed by its catalog id, with `name`, `game`, `repo`,
  `path` (the install folder), `exe` (the program, relative to `path` or absolute, often `null`:
  RecompLauncher then picks it from a profile), `played_secs` and `last_played` (unix seconds), the
  player's own pictures (`cover_file`, `hero_file`, `icon_file` in `<data>/covers`) and, for a
  recomp that carries several games, `games` with each game's play time. The full id of such a game
  is `<recomp>--<game>` (`games.rs`). `settings.ui.saved` holds the games kept in the library
  without installing them and `settings.ui.favs` the Favorites (`ui/app.js`).
- `recomplauncher --play <id>` (`lib.rs`, `wait_for_play`) runs the game: a hidden RecompLauncher
  applies the game's settings, Easy Setup, cloud saves and launch options and starts the program
  as its child, with the program's folder as working folder; a running RecompLauncher is handed the
  request instead. The process Questkeep starts stays until the game ends. `--play` never installs
  anything; a game that isn't set up shows RecompLauncher's window with a message. `--quit` makes
  a running RecompLauncher exit (its installer and uninstaller use it).
- `recomplauncher://game/<id>` opens the game's page and nothing else (`lib.rs`, `link_game`: only
  this form, ids of letters, digits and dashes). There is no command or link that installs or
  uninstalls a game.
- The catalog is `cache/pc-catalog.json`, RecompLauncher's copy of
  `https://recomplauncher.com/pc-catalog.json`; entries only newer launchers use are in `apps_min`
  and merged into `apps` with the existing ids winning (`catalog.rs`, `take_newer`), `replaced` maps
  old ids to new ones. Releases are cached in `cache/releases/<owner>__<repo>.json` in GitHub's
  release shape, the players' scores in `cache/play-scores.json`.
- Achievements: the lists are `achievements/lists/<game>.json` (a developer's in `dev-lists`), the
  unlocks `achievements/store.json` with unix times (`ach.rs`). RecompLauncher fetches them only
  for accounts the website marks as testers.

**What the plugin does with it**

- One game per installed recomp (per game for a recomp the catalog lists with two or more games),
  with the id RecompLauncher uses, so `--play` and the page link take it as it is. Records without
  an install folder are skipped with a warning in Questkeep's log. Saved games the catalog doesn't
  know are left out (they would have no name).
- The play action runs RecompLauncher with `--play <id>` and tracks every process that runs in or
  from the game's folder (`TrackingMode::CommandLine`: the program, a setup step, or Proton on
  Linux); for a program RecompLauncher was told to start from elsewhere (an absolute `exe`), that
  program's folder.
- A few catalog entries carry the details of an unrelated game (an unlucky match on IGDB). Details
  whose name shares no word with the game's are left out; on today's catalog that is 5 of 2068,
  among them Fatal Racing's details under its US title "Whiplash".
- The catalog is read once and again only when the file changes.

**What could not be verified**

- No game was started from Questkeep while building this. The play action, tracking and `--quit`
  follow the source; the plugin was checked by loading the built `provider.wasm` in Questkeep's
  plugin host against a real RecompLauncher install with six recomps on Windows.
- Achievements: the account used had none, so only the made-up fixtures show the reading of
  `store.json` and the lists. Whether a game of a multi-game recomp has its achievements under its
  own id is not known; the plugin asks with the id Questkeep has.
- Linux and macOS paths come from RecompLauncher's documentation and packaging (the Flatpak data
  folder is inferred from its `docs/FLATPAK.md`); they were not tried.

## Development

Needs Rust with the target `wasm32-wasip2` and Node 26 for the scripts; `mise install` sets both up
(see [Setting up as a contributor](#setting-up-as-a-contributor) at the end).

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                      # parsing logic against tests/fixtures (made-up data)
pnpm test                       # release script and packaging tests
pnpm build                   # or ./build.sh, ./build.ps1: provider.wasm next to plugin.json
node scripts/pack.mjs           # dist/recomplauncher-<version>.zip, prints sha256 and size
```

To try it in Questkeep: Settings, Plugins, **Install from folder…**, choose this folder (after
building) and turn on **Reload on change**.

### The SDK

`Cargo.toml` pins the SDK to the Questkeep commit whose plugin API the plugin uses (newer than
0.7.0). Move it to the `v0.8.0` tag once that release exists. To build against your own checkout,
add (to `Cargo.toml`, or a `.cargo/config.toml` that stays uncommitted):

```toml
[patch."https://github.com/questkeep/questkeep"]
questkeep-plugin-sdk = { path = "../questkeep/crates/questkeep-plugin-sdk" }
```

### Layout

| Path | What |
|---|---|
| `src/lib.rs` | the `Provider`: finding RecompLauncher through the SDK, caching the files, every store method |
| `src/detect.rs` | where RecompLauncher's program and data folder are, per platform (tested against temp folders) |
| `src/library.rs` | reading `library.json` |
| `src/catalog.rs` | reading the catalog and the players' scores |
| `src/extras.rs` | achievements and news |
| `src/recomp.rs` | games, actions, details, images and categories from all of the above |
| `tests/fixtures/data` | a made-up RecompLauncher data folder the tests read |
| `scripts/` | `pack.mjs` (zip), `manifest.mjs` (the host's `plugin.json` rules), `release/` (changesets) |

## Releasing

Every user-visible change adds a changeset (`pnpm changeset add minor "summary"`). A manual
GitHub Actions run turns them into a version, a tagged commit and a GitHub release with the zip,
and prints the registry entry to paste. See [docs/RELEASING.md](docs/RELEASING.md).

## License

MIT, see [LICENSE](LICENSE).

## Credits

The icon is the RecompLauncher logo from <https://github.com/elripalda/RecompLauncher> (GPL-3.0),
used to identify the program this plugin works with; see `THIRD_PARTY_NOTICES.md`. This plugin is
not affiliated with RecompLauncher or its authors.

## Setting up as a contributor

1. **Install [mise](https://mise.jdx.dev)**, which installs the right toolchain:

   Linux and macOS:

   ```bash
   curl https://mise.run | sh
   ```

   macOS with Homebrew: `brew install mise`

   Windows:

   ```powershell
   winget install jdx.mise
   ```

   Then [activate mise in your shell](https://mise.jdx.dev/getting-started.html#activate-mise) and
   open a new terminal.

2. **Run `mise install`** in the repository folder.

3. **Windows only: install the Visual Studio Build Tools** with the C++ workload (needed to
   compile Rust code; mise cannot install it). In an administrator terminal:

   ```powershell
   winget install --id Microsoft.VisualStudio.2022.BuildTools --exact --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```

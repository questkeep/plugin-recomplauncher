//! What Questkeep gets: games, their actions, details, images and categories, from
//! [`crate::library`] and [`crate::catalog`]. No SDK calls besides the model types, so it is tested
//! natively; paths of the PC go through `visible` (the SDK's `host_path` in the plugin).
//!
//! - **Games:** one per installed recomp, keyed by its catalog id. A recomp that carries several
//!   games (the catalog lists two or more under `games`) is one game per game instead, keyed
//!   `<recomp>--<game>` like in RecompLauncher, which shows each as its own tile.
//! - **Names:** the game the recomp is of (`Pokémon Legends: Z-A`), as RecompLauncher names
//!   shortcuts it adds to Steam; with the `recompNames` option RecompLauncher's own name of the
//!   recomp (`ZA Recomp`).
//! - **Playing:** through RecompLauncher (`recomplauncher --play <id>`, what its own Steam and
//!   Start menu shortcuts run): it applies the player's settings, Easy Setup, cloud saves and
//!   launch options, and starts the right program even when `library.json` names none. The game
//!   runs from its install folder, so Questkeep tracks every process that runs in or from that
//!   folder (`TrackingMode::CommandLine`), which also covers Proton on Linux.

use std::collections::{BTreeMap, HashMap};

use questkeep_plugin_sdk::ImageCandidate;
use questkeep_plugin_sdk::model::{
    GameLink, GameMetadata, ImportedGame, PlayAction, Score, TrackingMode,
};

use crate::catalog::{About, App, Art, Catalog, SubGame};
use crate::detect::Command;
use crate::library::{self, Installed, Library};

/// RecompLauncher's page for a game: opens the game in RecompLauncher (`lib.rs`, `link_game`:
/// only `recomplauncher://game/<id>` with letters, digits and dashes; nothing is installed or
/// started from a link).
pub fn page_uri(id: &str) -> Option<String> {
    (!id.is_empty() && id.len() <= 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .then(|| format!("recomplauncher://game/{id}"))
}

/// The game's page on RecompLauncher's website.
pub fn web_page(id: &str) -> Option<String> {
    page_uri(id).map(|_| format!("https://recomplauncher.com/game/{id}"))
}

/// The store's options (`config` keys).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Name games after the recomp instead of the game it is a recomp of.
    pub recomp_names: bool,
    /// A category per original console.
    pub console_categories: bool,
}

impl Options {
    pub const RECOMP_NAMES: &'static str = "recompNames";
    pub const CONSOLE_CATEGORIES: &'static str = "consoleCategories";

    pub fn from_config(config: &serde_json::Value) -> Self {
        Self {
            recomp_names: config[Self::RECOMP_NAMES] == true,
            console_categories: config[Self::CONSOLE_CATEGORIES] == true,
        }
    }
}

/// Everything known about RecompLauncher on this PC. Paths as the plugin sees them.
pub struct Recomp<'a> {
    pub library: &'a Library,
    pub catalog: &'a Catalog,
    /// RecompLauncher's data folder.
    pub data_dir: &'a str,
    pub command: Option<&'a Command>,
    pub options: Options,
    /// A path of the PC as the plugin sees it (`host_path`).
    pub visible: fn(&str) -> Option<String>,
}

/// One of the games Questkeep gets, with what it is made from.
#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    /// The installed recomp's id, or the catalog's (`<recomp>` of `<recomp>--<game>`).
    pub recomp_id: &'a str,
    pub installed: Option<&'a Installed>,
    pub app: Option<&'a App>,
    pub sub: Option<&'a SubGame>,
}

impl<'a> Entry<'a> {
    fn about(&self) -> Option<&'a About> {
        self.sub.map(|s| &s.about).or(self.app.map(|a| &a.about))
    }

    fn art(&self) -> impl Iterator<Item = &'a Art> {
        self.sub
            .map(|s| &s.art)
            .into_iter()
            .chain(self.app.map(|a| &a.art))
    }
}

/// The game's program: `exe` below the install folder, or an absolute `exe` (a program the
/// player picked elsewhere) through `visible`. Never with a `..` part.
fn program_path(dir: &str, exe: &str, visible: fn(&str) -> Option<String>) -> Option<String> {
    let absolute = exe.starts_with(['/', '\\']) || exe.as_bytes().get(1) == Some(&b':');
    if absolute {
        return visible(exe).filter(|p| !p.split('/').any(|part| part == ".."));
    }
    join(dir, exe)
}

/// The program below an install folder, as a path with `/` (no `..` parts).
fn join(dir: &str, rel: &str) -> Option<String> {
    let rel = rel.replace('\\', "/");
    let parts: Vec<&str> = rel
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.is_empty() || parts.contains(&"..") || rel.contains(':') {
        return None;
    }
    Some(format!("{}/{}", dir.trim_end_matches('/'), parts.join("/")))
}

fn split_list(text: Option<&String>) -> Vec<String> {
    text.map(|t| {
        t.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

fn system_name(system: &str) -> Option<&'static str> {
    match system {
        "windows" => Some("Windows"),
        "linux" => Some("Linux"),
        "macos" => Some("macOS"),
        "android" => Some("Android"),
        _ => None,
    }
}

impl<'a> Recomp<'a> {
    /// The catalog entry of a library id (also under the id RecompLauncher renamed it to).
    fn app(&self, id: &str) -> Option<&'a App> {
        self.catalog.get(id).or_else(|| {
            self.library
                .aliases
                .get(id)
                .and_then(|new| self.catalog.get(new))
        })
    }

    /// The games of the catalog entry, when the recomp shows as several.
    fn sub_games(app: Option<&'a App>) -> &'a [SubGame] {
        match app {
            Some(app) if app.games.len() >= 2 => &app.games,
            _ => &[],
        }
    }

    /// Every game Questkeep gets for the installed recomps.
    pub fn installed_entries(&self) -> Vec<(String, Entry<'a>)> {
        let mut out = Vec::new();
        for rec in &self.library.installed {
            let app = self.app(&rec.id);
            let entry = |sub| Entry {
                recomp_id: rec.id.as_str(),
                installed: Some(rec),
                app,
                sub,
            };
            let subs = Self::sub_games(app);
            if subs.is_empty() {
                out.push((rec.id.clone(), entry(None)));
            }
            for sub in subs.iter().filter(|s| !s.id.is_empty()) {
                out.push((library::game_id(&rec.id, &sub.id), entry(Some(sub))));
            }
        }
        out
    }

    /// The entry for a game id Questkeep hands back (installed or only in the catalog).
    pub fn entry<'b>(&self, id: &'b str) -> Option<Entry<'b>>
    where
        'a: 'b,
    {
        if let Some(rec) = self.library.get(id) {
            let app = self.app(id);
            return Some(Entry {
                recomp_id: &rec.id,
                installed: Some(rec),
                app,
                sub: None,
            });
        }
        if let Some(app) = self.app(id) {
            return Some(Entry {
                recomp_id: id,
                installed: None,
                app: Some(app),
                sub: None,
            });
        }
        let (recomp, game) = id.split_once("--")?;
        let installed = self.library.get(recomp);
        let app = self.app(recomp);
        let sub = app.and_then(|a| a.sub_game(game))?;
        Some(Entry {
            recomp_id: installed.map_or(recomp, |r| r.id.as_str()),
            installed,
            app,
            sub: Some(sub),
        })
    }

    /// The game's name.
    pub fn name(&self, id: &str, e: &Entry<'_>) -> String {
        if let Some(sub) = e.sub
            && let Some(name) = sub.name.clone().or_else(|| sub.about.name.clone())
        {
            return name;
        }
        let recomp_name = e
            .installed
            .map(|r| r.name.clone())
            .or_else(|| e.app.and_then(|a| a.name.clone()));
        let game_name = e
            .installed
            .and_then(|r| r.game.clone())
            .or_else(|| e.app.and_then(|a| a.game.clone()))
            .or_else(|| e.app.and_then(|a| a.about.name.clone()));
        let (first, second) = if self.options.recomp_names {
            (recomp_name, game_name)
        } else {
            (game_name, recomp_name)
        };
        first.or(second).unwrap_or_else(|| id.to_string())
    }

    /// The install folder as the plugin sees it.
    fn install_dir(&self, rec: &Installed) -> Option<String> {
        (self.visible)(&rec.path)
    }

    /// The game's own program (`exe` in `library.json`), for a recomp that is one game.
    fn own_program(&self, e: &Entry<'_>) -> Option<String> {
        let rec = e.installed?;
        if e.sub.is_some() {
            return None;
        }
        program_path(&self.install_dir(rec)?, rec.exe.as_deref()?, self.visible)
    }

    /// The folder the game runs in: the install folder, or the folder of a program the player
    /// picked outside it (RecompLauncher starts that one, e.g. Triforce's own copy of the game).
    fn tracking_dir(&self, rec: &Installed) -> Option<String> {
        let dir = self.install_dir(rec)?;
        let outside = rec
            .exe
            .as_deref()
            .and_then(|exe| program_path(&dir, exe, self.visible))
            .filter(|exe| !exe.starts_with(&format!("{}/", dir.trim_end_matches('/'))))
            .and_then(|exe| exe.rsplit_once('/').map(|(d, _)| d.to_string()));
        Some(outside.unwrap_or(dir))
    }

    fn track(action: PlayAction, dir: Option<String>) -> PlayAction {
        PlayAction {
            tracking: TrackingMode::CommandLine,
            tracking_path: dir,
            ..action
        }
    }

    /// How the game starts: through RecompLauncher, else (without the program) its own program
    /// when `library.json` names it.
    pub fn play_action(&self, id: &str, e: &Entry<'_>) -> Option<PlayAction> {
        let rec = e.installed?;
        if let Some(command) = self.command
            && page_uri(id).is_some()
        {
            return Some(Self::track(
                PlayAction {
                    args: Some(command.args(&["--play", id])),
                    working_dir: command.dir(),
                    ..PlayAction::file(&command.program)
                },
                self.tracking_dir(rec),
            ));
        }
        self.launch_with_args(e, None)
    }

    /// The game's own program with `args`, bypassing RecompLauncher (which has no way to pass
    /// extra arguments with `--play`). Only for a recomp that names its program.
    pub fn launch_with_args(&self, e: &Entry<'_>, args: Option<&str>) -> Option<PlayAction> {
        let exe = self.own_program(e)?;
        let working_dir = exe.rsplit_once('/').map(|(d, _)| d.to_string());
        Some(Self::track(
            PlayAction {
                args: args
                    .map(str::trim)
                    .filter(|a| !a.is_empty())
                    .map(str::to_string),
                working_dir,
                ..PlayAction::file(exe)
            },
            e.installed.and_then(|rec| self.tracking_dir(rec)),
        ))
    }

    fn imported(&self, id: String, e: &Entry<'_>) -> ImportedGame {
        let mut game = ImportedGame::installed(id.clone(), self.name(&id, e));
        if let Some(rec) = e.installed {
            let (secs, last) = match e.sub {
                Some(sub) => rec
                    .games
                    .get(&sub.id)
                    .map_or((0, None), |g| (g.played_secs, g.last_played)),
                None => (rec.played_secs, rec.last_played),
            };
            game.install_dir = self.install_dir(rec);
            game.play_action = self.play_action(&id, e);
            game.playtime_seconds = (secs > 0).then_some(secs);
            game.last_played = last.and_then(|t| chrono::DateTime::from_timestamp(t, 0));
        } else {
            game.installed = false;
        }
        game
    }

    /// The installed games.
    pub fn installed_games(&self) -> Vec<ImportedGame> {
        self.installed_entries()
            .into_iter()
            .map(|(id, e)| self.imported(id, &e))
            .collect()
    }

    /// The installed games and the ones the player saved to the library without installing
    /// (`installed: false`). Saved ids the catalog doesn't know are left out (they have no name).
    pub fn owned_games(&self) -> Vec<ImportedGame> {
        let mut games = self.installed_games();
        for id in &self.library.saved {
            let Some(app) = self.app(id) else { continue };
            let subs = Self::sub_games(Some(app));
            if subs.is_empty() {
                let e = Entry {
                    recomp_id: id,
                    installed: None,
                    app: Some(app),
                    sub: None,
                };
                games.push(self.imported(id.clone(), &e));
            } else {
                for sub in subs.iter().filter(|s| !s.id.is_empty()) {
                    let gid = library::game_id(id, &sub.id);
                    let e = Entry {
                        recomp_id: id,
                        installed: None,
                        app: Some(app),
                        sub: Some(sub),
                    };
                    games.push(self.imported(gid, &e));
                }
            }
        }
        games
    }

    /// The game's page in RecompLauncher (installing, uninstalling and its settings are there).
    pub fn page_action(&self, e: &Entry<'_>) -> Option<PlayAction> {
        self.command?;
        page_uri(e.recomp_id).map(PlayAction::uri)
    }

    /// Details from the catalog.
    pub fn metadata(&self, e: &Entry<'_>, play_score: Option<u8>) -> Option<GameMetadata> {
        let app = e.app?;
        let about = e.about().cloned().unwrap_or_default();
        let blurb = app.blurb.clone().or_else(|| app.description.clone());
        let description = match (about.summary.clone(), blurb) {
            (Some(summary), Some(blurb)) if summary != blurb => {
                Some(format!("{blurb}\n\n{summary}"))
            }
            (summary, blurb) => summary.or(blurb),
        };
        let mut tags = app.tags.clone();
        if let Some(console) = app
            .origin
            .as_deref()
            .and_then(|o| self.catalog.origin_name(o))
        {
            tags.push(console.to_string());
        }
        let source = about.source.clone().unwrap_or_else(|| {
            if about.url.as_deref().is_some_and(|u| u.contains("igdb.com")) {
                "IGDB".into()
            } else {
                "Critics".into()
            }
        });
        let mut links = Vec::new();
        if let Some(url) = web_page(e.recomp_id) {
            links.push(GameLink::new("RecompLauncher", url));
        }
        if let Some(url) = app
            .repo
            .as_deref()
            .or(e.installed.and_then(|r| r.repo.as_deref()))
            .and_then(crate::extras::project_url)
        {
            links.push(GameLink::new("Source code", url));
        }
        if let Some(url) = about.url.clone().filter(|u| u.starts_with("https://")) {
            links.push(GameLink::new(source.clone(), url));
        }
        Some(GameMetadata {
            description,
            release_date: about.released.clone(),
            developers: split_list(about.developer.as_ref()),
            publishers: split_list(about.publisher.as_ref()),
            genres: about.genres.clone(),
            tags,
            features: app.features.clone(),
            series: about.series.clone().into_iter().collect(),
            platforms: app
                .systems
                .iter()
                .filter_map(|s| system_name(s))
                .map(str::to_string)
                .collect(),
            game_modes: about.modes.clone(),
            critic_score: about.rating.map(|value| Score { value, source }),
            community_score: play_score.map(|value| Score {
                value,
                source: "RecompLauncher players".into(),
            }),
            links,
            ..GameMetadata::default()
        })
    }

    /// One of the player's own pictures (`<data>/covers/<file>`).
    fn own_picture(&self, file: Option<&String>) -> Option<ImageCandidate> {
        let file = file?;
        let name = file.replace('\\', "/");
        let name = name.rsplit('/').next()?;
        (!name.is_empty() && name != "..")
            .then(|| ImageCandidate::File(format!("{}/covers/{name}", self.data_dir)))
    }

    pub fn covers(&self, e: &Entry<'_>) -> Vec<ImageCandidate> {
        let own = e
            .installed
            .filter(|_| e.sub.is_none())
            .and_then(|r| self.own_picture(r.cover_file.as_ref()));
        own.into_iter()
            .chain(
                e.art()
                    .filter_map(|a| a.cover())
                    .map(|u| ImageCandidate::Url(u.into())),
            )
            .collect()
    }

    pub fn backgrounds(&self, e: &Entry<'_>) -> Vec<ImageCandidate> {
        let own = e
            .installed
            .filter(|_| e.sub.is_none())
            .and_then(|r| self.own_picture(r.hero_file.as_ref()));
        own.into_iter()
            .chain(
                e.art()
                    .filter_map(|a| a.hero())
                    .map(|u| ImageCandidate::Url(u.into())),
            )
            .collect()
    }

    pub fn icons(&self, e: &Entry<'_>) -> Vec<ImageCandidate> {
        let single = e.sub.is_none();
        let own = e
            .installed
            .filter(|_| single)
            .and_then(|r| self.own_picture(r.icon_file.as_ref()));
        let mut out: Vec<ImageCandidate> = own.into_iter().collect();
        out.extend(
            e.art()
                .filter_map(|a| a.icon())
                .map(|u| ImageCandidate::Url(u.into())),
        );
        if let Some(rec) = e.installed.filter(|_| single) {
            // The icon RecompLauncher made for the game's shortcuts, and the release's own.
            out.push(ImageCandidate::File(format!(
                "{}/covers/{}-icon-list.png",
                self.data_dir,
                library::folder_name(&rec.id)
            )));
            if let Some(dir) = self.install_dir(rec) {
                out.push(ImageCandidate::File(format!("{dir}/icon.png")));
            }
        }
        out
    }

    /// Favorites, and with the option the original console, per game id.
    pub fn categories(&self) -> HashMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (id, e) in self.installed_entries() {
            let mut names = Vec::new();
            if self.library.favorites.iter().any(|f| f == e.recomp_id) {
                names.push("Favorites".to_string());
            }
            if self.options.console_categories
                && let Some(console) = e
                    .app
                    .and_then(|a| a.origin.as_deref())
                    .and_then(|o| self.catalog.origin_name(o))
            {
                names.push(console.to_string());
            }
            if !names.is_empty() {
                out.insert(id, names);
            }
        }
        out.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog, library};

    const DATA: &str = "/data-dir";

    fn visible(native: &str) -> Option<String> {
        questkeep_plugin_sdk::host_path(native)
    }

    fn fixtures() -> (Library, Catalog) {
        (
            library::parse(include_str!("../tests/fixtures/data/library.json")).unwrap(),
            catalog::parse(include_str!("../tests/fixtures/data/cache/pc-catalog.json")).unwrap(),
        )
    }

    fn command() -> Command {
        Command {
            program: "/host/c/RL/recomplauncher.exe".into(),
            prefix: Vec::new(),
        }
    }

    fn recomp<'a>(
        lib: &'a Library,
        cat: &'a Catalog,
        command: Option<&'a Command>,
        options: Options,
    ) -> Recomp<'a> {
        Recomp {
            library: lib,
            catalog: cat,
            data_dir: DATA,
            command,
            options,
            visible,
        }
    }

    #[test]
    fn installed_games_play_through_recomplauncher() {
        let (lib, cat) = fixtures();
        let cmd = command();
        let r = recomp(&lib, &cat, Some(&cmd), Options::default());
        let games = r.installed_games();
        let ids: Vec<&str> = games.iter().map(|g| g.source_game_id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "athelas--fotr",
                "athelas--ttt",
                "boot-only",
                "dev-build",
                "starfall-recomp"
            ]
        );
        let starfall = games
            .iter()
            .find(|g| g.source_game_id == "starfall-recomp")
            .unwrap();
        assert_eq!(starfall.name, "Starfall 64", "the game, not the recomp");
        assert!(starfall.installed);
        assert_eq!(
            starfall.install_dir.as_deref(),
            Some("/host/d/Recomp Library/starfall-recomp")
        );
        assert_eq!(starfall.playtime_seconds, Some(4200));
        assert_eq!(starfall.last_played.unwrap().timestamp(), 1_795_000_000);
        let action = starfall.play_action.as_ref().unwrap();
        assert_eq!(action.target, "/host/c/RL/recomplauncher.exe");
        assert_eq!(action.args.as_deref(), Some("--play starfall-recomp"));
        assert_eq!(action.working_dir.as_deref(), Some("/host/c/RL"));
        assert_eq!(action.tracking, TrackingMode::CommandLine);
        assert_eq!(
            action.tracking_path.as_deref(),
            Some("/host/d/Recomp Library/starfall-recomp")
        );

        let fotr = games
            .iter()
            .find(|g| g.source_game_id == "athelas--fotr")
            .unwrap();
        assert_eq!(fotr.name, "The Fellowship");
        assert_eq!(fotr.playtime_seconds, Some(600));
        assert_eq!(
            fotr.play_action.as_ref().unwrap().args.as_deref(),
            Some("--play athelas--fotr")
        );
        let ttt = games
            .iter()
            .find(|g| g.source_game_id == "athelas--ttt")
            .unwrap();
        assert_eq!((ttt.playtime_seconds, ttt.last_played), (None, None));

        let dev = games
            .iter()
            .find(|g| g.source_game_id == "dev-build")
            .unwrap();
        assert_eq!(
            dev.name, "My Dev Build",
            "not in the catalog: the library's name"
        );
        // Its program was picked outside the install folder: that is where it runs.
        assert_eq!(
            dev.play_action.as_ref().unwrap().tracking_path.as_deref(),
            Some("/host/e/dev/my-recomp/out")
        );
    }

    #[test]
    fn recomp_names_option() {
        let (lib, cat) = fixtures();
        let r = recomp(
            &lib,
            &cat,
            None,
            Options {
                recomp_names: true,
                ..Options::default()
            },
        );
        let games = r.installed_games();
        let starfall = games
            .iter()
            .find(|g| g.source_game_id == "starfall-recomp")
            .unwrap();
        assert_eq!(starfall.name, "Starfall Recomp");
        let fotr = games
            .iter()
            .find(|g| g.source_game_id == "athelas--fotr")
            .unwrap();
        assert_eq!(
            fotr.name, "The Fellowship",
            "games of a recomp keep their names"
        );
        let boot = games
            .iter()
            .find(|g| g.source_game_id == "boot-only")
            .unwrap();
        assert_eq!(boot.name, "Boot Only Recomp");
        let r = recomp(&lib, &cat, None, Options::default());
        let boot = r
            .installed_games()
            .into_iter()
            .find(|g| g.source_game_id == "boot-only")
            .unwrap();
        assert_eq!(
            boot.name, "Boot Game",
            "the catalog's game when the library has none"
        );
    }

    #[test]
    fn without_the_program_games_start_by_their_own_program() {
        let (lib, cat) = fixtures();
        let r = recomp(&lib, &cat, None, Options::default());
        let games = r.installed_games();
        let starfall = games
            .iter()
            .find(|g| g.source_game_id == "starfall-recomp")
            .unwrap();
        let action = starfall.play_action.as_ref().unwrap();
        assert_eq!(
            action.target,
            "/host/d/Recomp Library/starfall-recomp/bin/starfall.exe"
        );
        assert_eq!(
            action.working_dir.as_deref(),
            Some("/host/d/Recomp Library/starfall-recomp/bin")
        );
        assert_eq!(action.args, None);
        let boot = games
            .iter()
            .find(|g| g.source_game_id == "boot-only")
            .unwrap();
        assert!(boot.play_action.is_none(), "no program named");
        assert!(boot.installed);
        let fotr = games
            .iter()
            .find(|g| g.source_game_id == "athelas--fotr")
            .unwrap();
        assert!(fotr.play_action.is_none());

        let e = r.entry("starfall-recomp").unwrap();
        let with_args = r.launch_with_args(&e, Some(" --fullscreen ")).unwrap();
        assert_eq!(with_args.args.as_deref(), Some("--fullscreen"));
        assert!(
            r.launch_with_args(&r.entry("boot-only").unwrap(), Some("-x"))
                .is_none()
        );
        assert!(r.page_action(&e).is_none(), "no RecompLauncher to open");
    }

    #[test]
    fn saved_games_are_owned_but_not_installed() {
        let (lib, cat) = fixtures();
        let cmd = command();
        let r = recomp(&lib, &cat, Some(&cmd), Options::default());
        let owned = r.owned_games();
        let moonlit = owned
            .iter()
            .find(|g| g.source_game_id == "moonlit-port")
            .unwrap();
        assert!(!moonlit.installed);
        assert_eq!(moonlit.name, "Moonlit");
        assert!(moonlit.play_action.is_none() && moonlit.install_dir.is_none());
        assert_eq!(owned.len(), r.installed_games().len() + 1);
        let e = r.entry("moonlit-port").unwrap();
        assert_eq!(
            r.page_action(&e).unwrap().target,
            "recomplauncher://game/moonlit-port"
        );
        let e = r.entry("athelas--ttt").unwrap();
        assert_eq!(
            r.page_action(&e).unwrap().target,
            "recomplauncher://game/athelas"
        );
        assert!(r.entry("nope").is_none());
        assert!(r.entry("athelas--nope").is_none());
    }

    #[test]
    fn metadata_from_the_catalog() {
        let (lib, cat) = fixtures();
        let r = recomp(&lib, &cat, None, Options::default());
        let m = r
            .metadata(&r.entry("starfall-recomp").unwrap(), Some(91))
            .unwrap();
        assert_eq!(
            m.description.as_deref(),
            Some("Starfall 64 as a native PC game.\n\nA space shooter from 1997.")
        );
        assert_eq!(m.release_date.as_deref(), Some("1997-04-27"));
        assert_eq!(m.developers, ["Nova Works", "Second Studio"]);
        assert_eq!(m.publishers, ["Nova Works"]);
        assert_eq!(m.genres, ["Shooter", "Adventure"]);
        assert_eq!(m.series, ["Starfall"]);
        assert_eq!(m.game_modes, ["Single player"]);
        assert_eq!(m.platforms, ["Windows", "Linux"]);
        assert_eq!(m.tags, ["High FPS", "Nintendo 64"]);
        assert_eq!(m.features, ["Widescreen"]);
        assert_eq!(
            m.critic_score,
            Some(Score {
                value: 87,
                source: "IGDB".into()
            })
        );
        assert_eq!(m.community_score.unwrap().value, 91);
        let links: Vec<(&str, &str)> = m
            .links
            .iter()
            .map(|l| (l.name.as_str(), l.url.as_str()))
            .collect();
        assert_eq!(
            links,
            [
                (
                    "RecompLauncher",
                    "https://recomplauncher.com/game/starfall-recomp"
                ),
                (
                    "Source code",
                    "https://github.com/starfall-dev/StarfallRecomp"
                ),
                ("IGDB", "https://www.igdb.com/games/starfall-64")
            ]
        );
        let fotr = r
            .metadata(&r.entry("athelas--fotr").unwrap(), None)
            .unwrap();
        assert_eq!(fotr.release_date.as_deref(), Some("2002-09-26"));
        assert!(r.metadata(&r.entry("dev-build").unwrap(), None).is_none());
    }

    #[test]
    fn images_own_pictures_first() {
        let (lib, cat) = fixtures();
        let r = recomp(&lib, &cat, None, Options::default());
        let e = r.entry("starfall-recomp").unwrap();
        assert_eq!(
            r.covers(&e),
            [
                ImageCandidate::File("/data-dir/covers/starfall-recomp-cover.png".into()),
                ImageCandidate::Url(
                    "https://recompstore.com/media/starfall-project-cover.jpg".into()
                )
            ]
        );
        assert_eq!(
            r.backgrounds(&e),
            [ImageCandidate::Url(
                "https://recompstore.com/media/starfall-hero.jpg".into()
            )]
        );
        assert_eq!(
            r.icons(&e),
            [
                ImageCandidate::Url("https://recompstore.com/media/starfall-icon.png".into()),
                ImageCandidate::File("/data-dir/covers/starfall-recomp-icon-list.png".into()),
                ImageCandidate::File("/host/d/Recomp Library/starfall-recomp/icon.png".into())
            ]
        );
        let fotr = r.entry("athelas--fotr").unwrap();
        assert_eq!(
            r.covers(&fotr),
            [
                ImageCandidate::Url("https://recompstore.com/media/fotr-cover.jpg".into()),
                ImageCandidate::Url("https://recompstore.com/media/athelas-cover.jpg".into())
            ],
            "the game's own, then the recomp's"
        );
    }

    #[test]
    fn categories_favorites_and_consoles() {
        let (lib, cat) = fixtures();
        let r = recomp(&lib, &cat, None, Options::default());
        let c = r.categories();
        assert_eq!(c.len(), 1);
        assert_eq!(c["starfall-recomp"], ["Favorites"]);
        let r = recomp(
            &lib,
            &cat,
            None,
            Options {
                console_categories: true,
                ..Options::default()
            },
        );
        let c = r.categories();
        assert_eq!(c["starfall-recomp"], ["Favorites", "Nintendo 64"]);
        assert_eq!(c["athelas--fotr"], ["Xbox"]);
        assert!(!c.contains_key("dev-build"));
    }

    #[test]
    fn links_and_paths() {
        assert_eq!(
            page_uri("a-b1").as_deref(),
            Some("recomplauncher://game/a-b1")
        );
        assert_eq!(page_uri("a b"), None);
        assert_eq!(page_uri(""), None);
        assert_eq!(page_uri(&"a".repeat(81)), None);
        assert_eq!(join("/d", "a\\b.exe").as_deref(), Some("/d/a/b.exe"));
        assert_eq!(join("/d/", "./a.exe").as_deref(), Some("/d/a.exe"));
        assert_eq!(join("/d", "../a.exe"), None);
        assert_eq!(join("/d", "C:\\a.exe"), None);
        assert_eq!(join("/d", ""), None);
        assert_eq!(
            program_path("/d", r"F:\Other\Game\x.exe", visible).as_deref(),
            Some("/host/f/Other/Game/x.exe")
        );
        assert_eq!(program_path("/d", r"F:\a\..\x.exe", visible), None);
        assert_eq!(
            program_path("/d", "x.exe", visible).as_deref(),
            Some("/d/x.exe")
        );
    }
}

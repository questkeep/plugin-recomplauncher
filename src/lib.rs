//! Questkeep store plugin for RecompLauncher (<https://recomplauncher.com>): the PC recomps and
//! ports installed with it are games, started through RecompLauncher.
//!
//! Everything comes from files RecompLauncher keeps in its data folder, so the plugin needs no web
//! access: `library.json` (the installed recomps, play time, the player's saved games and
//! favorites), `cache/pc-catalog.json` (names, art and details), `cache/releases/` (news) and
//! `achievements/` (achievements). The modules that read them have no SDK calls and are tested
//! natively against `tests/fixtures/data`; this file wires them to the SDK:
//!
//! - [`detect`] finds RecompLauncher's program and data folder (`permissions.filesystem` and
//!   `permissions.registry`). Paths reported to Questkeep are below `/host`, which Questkeep
//!   translates to the real paths of this PC.
//! - [`library`], [`catalog`] and [`extras`] read the files; [`recomp`] turns them into games,
//!   actions, details, images and categories.
//!
//! RecompLauncher is in `permissions.launcher.processNames`, so Questkeep can close it after a game
//! (`recomplauncher --quit`, the command its installer uses).
#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod catalog;
pub mod detect;
pub mod extras;
pub mod library;
pub mod recomp;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::SystemTime;

use questkeep_plugin_sdk::model::{
    Achievements, AddGameOption, GameMetadata, GameNews, ImportedGame, LauncherClose,
    LauncherProcess, PlayAction,
};
use questkeep_plugin_sdk::settings::{StoreOption, StoreSettings};
use questkeep_plugin_sdk::{
    HOST_ROOT, ImageCandidate, Platform, Provider, ProviderError, export_provider, host_path,
    known_folder, log, platform, registry,
};

use catalog::Catalog;
use detect::Found;
use library::Library;
use recomp::{Options, Recomp};

/// The store id, also the plugin's id (`plugin.json`). Never changes: games are stored with it.
pub const ID: &str = "recomplauncher";
const NAME: &str = "RecompLauncher";
/// The store's logo: a monochrome SVG drawn with `currentColor` (see THIRD_PARTY_NOTICES.md).
const ICON: &str = include_str!("../store-icon.svg");
/// RecompLauncher's website, where the recomps are listed.
const WEBSITE: &str = "https://recomplauncher.com";
/// How many releases are shown as news.
const NEWS_ITEMS: usize = 5;

/// Looks for RecompLauncher in the usual places for this platform.
fn find() -> Found {
    if platform() == Platform::Windows {
        let programs = match registry::uninstall_entries() {
            Ok(entries) => detect::program_candidates(&entries)
                .iter()
                .filter_map(|p| host_path(p))
                .collect(),
            Err(err) => {
                log::warn(format!("could not read the Apps list: {err}"));
                Vec::new()
            }
        };
        detect::windows(
            &programs,
            known_folder("local-app-data").as_deref(),
            known_folder("app-data").as_deref(),
        )
    } else {
        detect::unix(
            HOST_ROOT,
            known_folder("home").as_deref(),
            known_folder("data").as_deref(),
            platform() == Platform::MacOs,
        )
    }
}

/// A file read once and kept until it changes on disk.
struct Cached<T> {
    path: String,
    stamp: (Option<SystemTime>, u64),
    value: Rc<T>,
}

/// The parsed file at `path`, from `cell` while it is unchanged. `Ok(None)` when it is missing.
fn load<T>(
    cell: &RefCell<Option<Cached<T>>>,
    path: &str,
    parse: impl FnOnce(&str) -> Result<T, String>,
) -> Result<Option<Rc<T>>, ProviderError> {
    let Ok(meta) = std::fs::metadata(path) else {
        *cell.borrow_mut() = None;
        return Ok(None);
    };
    let stamp = (meta.modified().ok(), meta.len());
    if let Some(cached) = cell.borrow().as_ref()
        && cached.path == path
        && cached.stamp.0.is_some()
        && cached.stamp == stamp
    {
        return Ok(Some(cached.value.clone()));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| ProviderError::Io(format!("could not read {path}: {e}")))?;
    let value = Rc::new(parse(&text).map_err(ProviderError::Parse)?);
    *cell.borrow_mut() = Some(Cached {
        path: path.to_string(),
        stamp,
        value: value.clone(),
    });
    Ok(Some(value))
}

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

#[derive(Default)]
struct RecompLauncher {
    /// RecompLauncher, found once: `configure`, which Questkeep calls before every scan, looks
    /// again.
    found: RefCell<Option<Found>>,
    options: RefCell<Options>,
    library: RefCell<Option<Cached<Library>>>,
    catalog: RefCell<Option<Cached<Catalog>>>,
}

impl RecompLauncher {
    fn found(&self) -> Found {
        self.found.borrow_mut().get_or_insert_with(find).clone()
    }

    fn data_dir(&self) -> Result<String, ProviderError> {
        self.found()
            .data_dir
            .ok_or_else(|| ProviderError::NotFound("RecompLauncher was not found".into()))
    }

    fn library(&self, data_dir: &str) -> Result<Rc<Library>, ProviderError> {
        let lib = load(&self.library, &format!("{data_dir}/library.json"), |text| {
            let lib = library::parse(text)?;
            for (id, why) in &lib.skipped {
                log::warn(format!("skipped the RecompLauncher game {id}: {why}"));
            }
            Ok(lib)
        })?;
        // RecompLauncher writes library.json once something is in it.
        Ok(lib.unwrap_or_default())
    }

    fn catalog(&self, data_dir: &str) -> Rc<Catalog> {
        let path = format!("{data_dir}/cache/pc-catalog.json");
        match load(&self.catalog, &path, catalog::parse) {
            Ok(Some(catalog)) => catalog,
            Ok(None) => Rc::default(),
            Err(err) => {
                log::warn(format!("could not read RecompLauncher's catalog: {err}"));
                Rc::default()
            }
        }
    }

    /// Runs `f` with everything known about RecompLauncher.
    fn with<R>(&self, f: impl FnOnce(&Recomp<'_>) -> R) -> Result<R, ProviderError> {
        let found = self.found();
        let data_dir = self.data_dir()?;
        let library = self.library(&data_dir)?;
        let catalog = self.catalog(&data_dir);
        let recomp = Recomp {
            library: &library,
            catalog: &catalog,
            data_dir: &data_dir,
            command: found.command.as_ref(),
            options: *self.options.borrow(),
            visible: host_path,
        };
        Ok(f(&recomp))
    }

    /// Like [`with`](Self::with) for the methods that answer nothing when RecompLauncher is
    /// missing.
    fn quietly<R: Default>(&self, f: impl FnOnce(&Recomp<'_>) -> R) -> R {
        self.with(f).unwrap_or_default()
    }

    fn page_action(&self, id: &str) -> Option<PlayAction> {
        self.quietly(|r| r.entry(id).and_then(|e| r.page_action(&e)))
    }
}

impl Provider for RecompLauncher {
    fn id(&self) -> String {
        ID.into()
    }

    fn name(&self) -> String {
        NAME.into()
    }

    fn icon_svg(&self) -> String {
        ICON.into()
    }

    /// Looks for RecompLauncher again (it may have been installed or moved since the last sync).
    fn configure(&self, config: &serde_json::Value) {
        *self.found.borrow_mut() = None;
        *self.options.borrow_mut() = Options::from_config(config);
    }

    fn settings(&self) -> StoreSettings {
        StoreSettings {
            options: vec![
                StoreOption {
                    key: Options::RECOMP_NAMES.into(),
                    label: "Name games after the recomp".into(),
                    hint: "Show RecompLauncher's name of each recomp (\"Zelda 64: Recompiled\") \
                           instead of the game it is a recomp of (\"The Legend of Zelda: \
                           Majora's Mask\")."
                        .into(),
                },
                StoreOption {
                    key: Options::CONSOLE_CATEGORIES.into(),
                    label: "Categories for the original consoles".into(),
                    hint: "Put each game in a category named after the console it came from \
                           (\"Nintendo 64\", \"Xbox 360\")."
                        .into(),
                },
            ],
            credentials: None,
            notice: None,
        }
    }

    /// The store counts as installed while RecompLauncher's data folder exists: its games are
    /// listed even when the program itself isn't found (Linux installs in unusual places).
    fn is_installed(&self) -> bool {
        self.found().data_dir.is_some()
    }

    fn can_scan(&self) -> bool {
        self.found().data_dir.is_some()
    }

    fn scan_installed(&self) -> Result<Vec<ImportedGame>, ProviderError> {
        let games = self.with(|r| r.installed_games())?;
        log::info(format!("found {} RecompLauncher games", games.len()));
        Ok(games)
    }

    fn can_scan_owned(&self) -> bool {
        true
    }

    /// The installed games and those the player keeps in RecompLauncher's library without
    /// installing them (Add to Library, Save).
    fn scan_owned(&self, _config: &serde_json::Value) -> Result<Vec<ImportedGame>, ProviderError> {
        self.with(|r| r.owned_games())
    }

    fn scan_categories(
        &self,
        _config: &serde_json::Value,
    ) -> Result<Option<HashMap<String, Vec<String>>>, ProviderError> {
        self.with(|r| Some(r.categories()))
    }

    /// Opens the game's page in RecompLauncher, where Install is.
    fn install_action(&self, source_game_id: &str) -> Option<PlayAction> {
        self.page_action(source_game_id)
    }

    fn can_uninstall(&self) -> bool {
        self.found().command.is_some()
    }

    /// Opens the game's page in RecompLauncher, whose Manage menu uninstalls it (it has no command
    /// for that).
    fn uninstall_action(&self, source_game_id: &str) -> Option<PlayAction> {
        self.page_action(source_game_id)
    }

    fn has_launcher_pages(&self) -> bool {
        self.found().command.is_some()
    }

    fn launcher_page(&self, source_game_id: &str) -> Option<PlayAction> {
        self.page_action(source_game_id)
    }

    fn launch_with_args(&self, source_game_id: &str, args: &str) -> Option<PlayAction> {
        self.quietly(|r| {
            r.entry(source_game_id)
                .and_then(|e| r.launch_with_args(&e, Some(args)))
        })
    }

    fn metadata(&self, source_game_id: &str) -> Result<Option<GameMetadata>, ProviderError> {
        let data_dir = self.data_dir()?;
        let scores = read(&format!("{data_dir}/cache/play-scores.json"));
        self.with(|r| {
            let e = r.entry(source_game_id)?;
            let score = scores
                .as_deref()
                .and_then(|s| catalog::play_score(s, e.recomp_id));
            r.metadata(&e, score)
        })
    }

    /// The project's latest releases.
    fn news(&self, source_game_id: &str) -> Result<Option<GameNews>, ProviderError> {
        let data_dir = self.data_dir()?;
        let repo = self.with(|r| {
            let e = r.entry(source_game_id)?;
            e.app
                .and_then(|a| a.repo.clone())
                .or_else(|| e.installed.and_then(|i| i.repo.clone()))
        })?;
        let Some(repo) = repo else { return Ok(None) };
        let Some(file) = extras::releases_file_name(&repo) else {
            return Ok(None);
        };
        Ok(read(&format!("{data_dir}/cache/releases/{file}"))
            .and_then(|text| extras::news(&repo, &text, NEWS_ITEMS)))
    }

    fn achievements(
        &self,
        _config: &serde_json::Value,
        source_game_id: &str,
    ) -> Result<Option<Achievements>, ProviderError> {
        let dir = format!("{}/achievements", self.data_dir()?);
        let list = extras::list_file_name(source_game_id).and_then(|name| {
            read(&format!("{dir}/dev-lists/{name}"))
                .or_else(|| read(&format!("{dir}/lists/{name}")))
        });
        Ok(extras::achievements(
            source_game_id,
            list.as_deref(),
            read(&format!("{dir}/store.json")).as_deref(),
            read(&format!("{dir}/games.json")).as_deref(),
        ))
    }

    fn cover_candidates(&self, source_game_id: &str) -> Vec<ImageCandidate> {
        self.quietly(|r| {
            r.entry(source_game_id)
                .map(|e| r.covers(&e))
                .unwrap_or_default()
        })
    }

    fn background_candidates(&self, source_game_id: &str) -> Vec<ImageCandidate> {
        self.quietly(|r| {
            r.entry(source_game_id)
                .map(|e| r.backgrounds(&e))
                .unwrap_or_default()
        })
    }

    fn icon_candidates(&self, source_game_id: &str) -> Vec<ImageCandidate> {
        self.quietly(|r| {
            r.entry(source_game_id)
                .map(|e| r.icons(&e))
                .unwrap_or_default()
        })
    }

    /// Opens RecompLauncher.
    fn launcher(&self) -> Option<PlayAction> {
        let command = self.found().command?;
        let args = command.args(&[]);
        Some(PlayAction {
            args: (!args.is_empty()).then_some(args),
            working_dir: command.dir(),
            ..PlayAction::file(&command.program)
        })
    }

    /// RecompLauncher quits cleanly with `--quit` (what its installer and uninstaller run).
    fn launcher_process(&self) -> Option<LauncherProcess> {
        let command = self.found().command?;
        Some(LauncherProcess {
            process_names: vec![command.process_name()],
            close: LauncherClose::Command(PlayAction {
                args: Some(command.args(&["--quit"])),
                working_dir: command.dir(),
                ..PlayAction::file(&command.program)
            }),
        })
    }

    /// "Recomp from RecompLauncher" opens RecompLauncher (recomps are installed from its Discover
    /// page; Questkeep then imports the new one), and "Buy from RecompLauncher" its website.
    fn add_game_options(&self) -> Vec<AddGameOption> {
        let mut options = Vec::new();
        if self.found().command.is_some() {
            options.push(
                AddGameOption::new("install", "Recomp from RecompLauncher").opening_launcher(""),
            );
        }
        options.push(AddGameOption::buy("website", NAME).opening_browser(WEBSITE));
        options
    }
}

export_provider!(RecompLauncher);

#[cfg(test)]
mod tests {
    use questkeep_plugin_sdk::model::{AddGameSection, AddGameTarget};

    use super::*;

    #[test]
    fn describes_itself() {
        let store = RecompLauncher::default();
        assert_eq!(store.id(), "recomplauncher");
        assert_eq!(store.name(), "RecompLauncher");
        assert!(store.icon_svg().starts_with("<svg"));
        assert!(store.icon_svg().contains("currentColor"));
        assert!(!store.has_account());
        assert!(store.can_scan_owned());
        let keys: Vec<String> = store
            .settings()
            .options
            .into_iter()
            .map(|o| o.key)
            .collect();
        assert_eq!(keys, ["recompNames", "consoleCategories"]);
    }

    #[test]
    fn natively_recomplauncher_is_not_found() {
        // Native tests see no known folders.
        let store = RecompLauncher::default();
        assert!(!store.can_scan() && !store.is_installed());
        assert!(matches!(
            store.scan_installed(),
            Err(ProviderError::NotFound(_))
        ));
        assert!(store.launcher().is_none() && store.launcher_process().is_none());
        assert!(store.cover_candidates("x").is_empty());
        assert!(store.install_action("x").is_none());
        // Only the website, which works without RecompLauncher.
        let options = store.add_game_options();
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].section, AddGameSection::Buy);
        assert_eq!(
            options[0].opens,
            AddGameTarget::Browser {
                url: "https://recomplauncher.com".into()
            }
        );
        store.configure(&serde_json::json!({ "recompNames": true }));
        assert!(store.found.borrow().is_none());
        assert!(store.options.borrow().recomp_names);
    }

    #[test]
    fn files_are_cached_until_they_change() {
        let dir = std::env::temp_dir().join(format!("recomplauncher-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.json").to_string_lossy().into_owned();
        let cell = RefCell::new(None);
        assert!(load(&cell, &path, |t| Ok(t.len())).unwrap().is_none());
        std::fs::write(&path, "abc").unwrap();
        assert_eq!(*load(&cell, &path, |t| Ok(t.len())).unwrap().unwrap(), 3);
        // Unchanged: the parser isn't asked again.
        assert_eq!(
            *load(&cell, &path, |_| Err::<usize, _>("not again".into()))
                .unwrap()
                .unwrap(),
            3
        );
        std::fs::write(&path, "abcdef").unwrap();
        assert_eq!(*load(&cell, &path, |t| Ok(t.len())).unwrap().unwrap(), 6);
        assert!(matches!(
            load(&RefCell::new(None), &path, |_| Err::<usize, _>(
                "bad".into()
            )),
            Err(ProviderError::Parse(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

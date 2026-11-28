//! RecompLauncher's `library.json`: the installed recomps and the player's lists. No SDK calls
//! here, so it is tested natively.
//!
//! The file lives in RecompLauncher's data folder (see [`crate::detect`]). What is read, from
//! RecompLauncher's `src-tauri/src/library.rs` and `ui/app.js`:
//!
//! - `installed`: one record per installed recomp, keyed by its catalog id: `name`, `game` (the game
//!   it is a recomp of, when known), `repo`, `version`, `path` (the install folder), `exe` (the
//!   program below `path`, often `null`: RecompLauncher then picks it from a profile),
//!   `played_secs` and `last_played` (unix seconds), `local` (a developer's own build), the
//!   player's own pictures (`cover_file`, `hero_file`, `icon_file`, in `<data>/covers`) and, for a
//!   recomp that carries several games, `games` with each game's own play time.
//! - `settings.ui.saved`: catalog ids the player keeps in the library without installing them
//!   (Add to Library / Save), with the time they were saved. `settings.ui.favs`: Favorites.
//!
//! Everything is read leniently: a field of an unexpected type counts as missing, and a broken
//! record is skipped (logged by the caller) instead of failing the whole file.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

/// One installed recomp.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    /// RecompLauncher's name for it, e.g. `LAS Recomp`.
    pub name: String,
    /// The game it is a recomp of, when the record says.
    pub game: Option<String>,
    pub repo: Option<String>,
    pub version: Option<String>,
    /// The install folder, as RecompLauncher wrote it (a path of the PC).
    pub path: String,
    /// The program, relative to `path` (with `/` or `\`), when known.
    pub exe: Option<String>,
    pub played_secs: u64,
    /// Unix seconds; `None` when never played.
    pub last_played: Option<i64>,
    pub local: bool,
    pub cover_file: Option<String>,
    pub hero_file: Option<String>,
    pub icon_file: Option<String>,
    /// For a recomp that carries several games: game id -> its play time.
    pub games: BTreeMap<String, GamePlay>,
}

/// Play time of one game of a multi-game recomp.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GamePlay {
    pub played_secs: u64,
    pub last_played: Option<i64>,
}

/// What the plugin uses of `library.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library {
    /// Sorted by id.
    pub installed: Vec<Installed>,
    /// Catalog ids kept in the library without being installed (installed ones left out).
    pub saved: Vec<String>,
    /// Favorites (installed ids).
    pub favorites: Vec<String>,
    /// Old catalog id -> new one (`project_aliases`).
    pub aliases: BTreeMap<String, String>,
    /// Records that could not be read: (id, why).
    pub skipped: Vec<(String, String)>,
}

impl Library {
    pub fn get(&self, id: &str) -> Option<&Installed> {
        self.installed.iter().find(|g| g.id == id)
    }
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    installed: BTreeMap<String, Value>,
    #[serde(default)]
    settings: Value,
    #[serde(default)]
    project_aliases: BTreeMap<String, Value>,
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn number(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// Unix seconds, `None` for zero or missing.
fn time(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(Value::as_i64).filter(|t| *t > 0)
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn record(key: &str, v: &Value) -> Result<Installed, String> {
    if !v.is_object() {
        return Err("the record is not an object".into());
    }
    let id = text(v, "id").unwrap_or_else(|| key.to_string());
    let path = text(v, "path").ok_or("it has no install folder")?;
    let games = v
        .get("games")
        .and_then(Value::as_object)
        .map(|games| {
            games
                .iter()
                .map(|(game, g)| {
                    (
                        game.clone(),
                        GamePlay {
                            played_secs: number(g, "played_secs"),
                            last_played: time(g, "last_played"),
                        },
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Installed {
        name: text(v, "name").unwrap_or_else(|| id.clone()),
        id,
        game: text(v, "game"),
        repo: text(v, "repo"),
        version: text(v, "version"),
        path,
        exe: text(v, "exe"),
        played_secs: number(v, "played_secs"),
        last_played: time(v, "last_played"),
        local: v.get("local").and_then(Value::as_bool).unwrap_or(false),
        cover_file: text(v, "cover_file"),
        hero_file: text(v, "hero_file"),
        icon_file: text(v, "icon_file"),
        games,
    })
}

/// Reads `library.json`.
pub fn parse(json: &str) -> Result<Library, String> {
    let raw: Raw =
        serde_json::from_str(json).map_err(|e| format!("library.json is not valid: {e}"))?;
    let mut library = Library::default();
    for (key, value) in &raw.installed {
        match record(key, value) {
            Ok(game) => library.installed.push(game),
            Err(why) => library.skipped.push((key.clone(), why)),
        }
    }
    library.installed.sort_by(|a, b| a.id.cmp(&b.id));
    let ui = &raw.settings["ui"];
    if let Some(saved) = ui["saved"].as_object() {
        library.saved = saved
            .keys()
            .filter(|id| library.get(id).is_none())
            .cloned()
            .collect();
    }
    library.favorites = strings(&ui["favs"]);
    library.aliases = raw
        .project_aliases
        .iter()
        .filter_map(|(old, new)| Some((old.clone(), new.as_str()?.to_string())))
        .collect();
    Ok(library)
}

/// The id of one game of a multi-game recomp, as RecompLauncher writes it (`recomp--game`).
pub fn game_id(recomp: &str, game: &str) -> String {
    format!("{recomp}--{game}")
}

/// Splits `recomp--game` into its parts, when `id` is such an id and the recomp is installed.
pub fn split_game_id<'a>(library: &Library, id: &'a str) -> Option<(&'a str, &'a str)> {
    if library.get(id).is_some() {
        return None;
    }
    let (recomp, game) = id.split_once("--")?;
    (library.get(recomp).is_some() && !game.is_empty()).then_some((recomp, game))
}

/// The name RecompLauncher gives a game's file in `playing/` and similar folders.
pub fn folder_name(id: &str) -> String {
    let s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if s.is_empty() || s.chars().all(|c| c == '-') {
        "game".into()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARY: &str = include_str!("../tests/fixtures/data/library.json");

    #[test]
    fn reads_installed_recomps_and_lists() {
        let lib = parse(LIBRARY).unwrap();
        let ids: Vec<&str> = lib.installed.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(
            ids,
            ["athelas", "boot-only", "dev-build", "starfall-recomp"]
        );
        let starfall = lib.get("starfall-recomp").unwrap();
        assert_eq!(starfall.name, "Starfall Recomp");
        assert_eq!(starfall.game.as_deref(), Some("Starfall 64"));
        assert_eq!(starfall.path, r"D:\Recomp Library\starfall-recomp");
        assert_eq!(starfall.exe.as_deref(), Some("bin/starfall.exe"));
        assert_eq!(starfall.played_secs, 4200);
        assert_eq!(starfall.last_played, Some(1_795_000_000));
        assert_eq!(
            starfall.cover_file.as_deref(),
            Some("starfall-recomp-cover.png")
        );
        let boot = lib.get("boot-only").unwrap();
        assert_eq!(boot.exe, None, "null");
        assert_eq!(boot.last_played, None, "0 is never");
        assert!(lib.get("dev-build").unwrap().local);
        let athelas = lib.get("athelas").unwrap();
        assert_eq!(athelas.games["fotr"].played_secs, 600);
        assert_eq!(athelas.games["fotr"].last_played, Some(1_795_100_000));
        assert_eq!(
            lib.skipped,
            [(
                "no-path".to_string(),
                "it has no install folder".to_string()
            )]
        );
        assert_eq!(
            lib.saved,
            ["moonlit-port"],
            "installed saved ones are left out"
        );
        assert_eq!(lib.favorites, ["starfall-recomp"]);
        assert_eq!(lib.aliases["old-starfall"], "starfall-recomp");
    }

    #[test]
    fn broken_files_and_odd_values() {
        assert!(parse("{").is_err());
        let lib =
            parse(r#"{"installed":{"a":{"path":"C:\\a","played_secs":"x","exe":""}}}"#).unwrap();
        let a = lib.get("a").unwrap();
        assert_eq!(
            (a.played_secs, a.exe.as_deref(), a.name.as_str()),
            (0, None, "a")
        );
        assert!(parse("{}").unwrap().installed.is_empty());
    }

    #[test]
    fn multi_game_ids() {
        let lib = parse(LIBRARY).unwrap();
        assert_eq!(game_id("athelas", "fotr"), "athelas--fotr");
        assert_eq!(
            split_game_id(&lib, "athelas--fotr"),
            Some(("athelas", "fotr"))
        );
        assert_eq!(split_game_id(&lib, "athelas"), None);
        assert_eq!(split_game_id(&lib, "nope--fotr"), None);
        assert_eq!(split_game_id(&lib, "athelas--"), None);
    }

    #[test]
    fn folder_names_like_recomplauncher() {
        assert_eq!(folder_name("zelda64recomp"), "zelda64recomp");
        assert_eq!(folder_name("../x"), "---x");
        assert_eq!(folder_name("."), "game");
    }
}

//! RecompLauncher's catalog: `cache/pc-catalog.json` in its data folder, the copy of
//! `https://recomplauncher.com/pc-catalog.json` it keeps (and refreshes every few hours). It holds
//! what the plugin shows about a recomp: names, the game it is a recomp of, art, the description
//! and the game's details. No SDK calls here, so it is tested natively.
//!
//! From RecompLauncher's `catalog.rs` and `ui/app.js`: `apps` are the recomps. `apps_min` holds
//! groups of entries only newer launchers use (`{min, apps}`); RecompLauncher merges them into
//! `apps` with the existing ids winning, and so does the plugin. `replaced` maps a listing's old
//! id to its new one, `origins` names the consoles (`n64` is `Nintendo 64`). A recomp that carries
//! several games lists them in `games` (each with its own `id`, `name`, `about` and art); their ids
//! in the library are `<recomp>--<game>`. The project's own pictures (`project_cover`, ...) win over
//! the game's, like in RecompLauncher.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The game details RecompLauncher shows (from LaunchBox or IGDB).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct About {
    #[serde(deserialize_with = "lenient_string")]
    pub name: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub summary: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub released: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub developer: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub publisher: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub series: Option<String>,
    #[serde(deserialize_with = "lenient_strings")]
    pub genres: Vec<String>,
    #[serde(deserialize_with = "lenient_strings")]
    pub modes: Vec<String>,
    /// Where the game came out (the original platforms).
    #[serde(deserialize_with = "lenient_strings")]
    pub platforms: Vec<String>,
    /// 0-100, the source's rating.
    #[serde(deserialize_with = "lenient_u8")]
    pub rating: Option<u8>,
    /// The game's page at the source (IGDB).
    #[serde(deserialize_with = "lenient_string")]
    pub url: Option<String>,
    /// Who the details are from, when the catalog says.
    #[serde(deserialize_with = "lenient_string")]
    pub source: Option<String>,
}

/// Art of a recomp or of one of its games (URLs).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Art {
    #[serde(deserialize_with = "lenient_string")]
    pub cover: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub hero: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub logo: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub icon: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub project_cover: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub project_hero: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub project_logo: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub project_icon: Option<String>,
}

impl Art {
    pub fn cover(&self) -> Option<&str> {
        self.project_cover.as_deref().or(self.cover.as_deref())
    }
    pub fn hero(&self) -> Option<&str> {
        self.project_hero.as_deref().or(self.hero.as_deref())
    }
    pub fn icon(&self) -> Option<&str> {
        self.project_icon.as_deref().or(self.icon.as_deref())
    }
}

/// One game of a recomp that carries several.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SubGame {
    pub id: String,
    #[serde(deserialize_with = "lenient_string")]
    pub name: Option<String>,
    pub about: About,
    #[serde(flatten)]
    pub art: Art,
}

/// One recomp of the catalog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct App {
    pub id: String,
    /// The recomp's name, e.g. `Zelda 64: Recompiled`.
    #[serde(deserialize_with = "lenient_string")]
    pub name: Option<String>,
    /// The game it is a recomp of.
    #[serde(deserialize_with = "lenient_string")]
    pub game: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub repo: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub blurb: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub description: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub author: Option<String>,
    #[serde(deserialize_with = "lenient_strings")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "lenient_strings")]
    pub features: Vec<String>,
    /// The systems the recomp runs on: `windows`, `linux`, `macos`.
    #[serde(deserialize_with = "lenient_strings")]
    pub systems: Vec<String>,
    /// The console the game came from (`n64`, `x360`, ...).
    #[serde(deserialize_with = "lenient_string")]
    pub origin: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub license: Option<String>,
    pub about: About,
    #[serde(flatten)]
    pub art: Art,
    pub games: Vec<SubGame>,
}

impl App {
    pub fn sub_game(&self, id: &str) -> Option<&SubGame> {
        self.games.iter().find(|g| g.id == id)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct Origin {
    id: String,
    name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct MinGroup {
    apps: Vec<Lenient<App>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Raw {
    apps: Vec<Lenient<App>>,
    apps_min: Vec<Lenient<MinGroup>>,
    replaced: BTreeMap<String, String>,
    origins: Vec<Lenient<Origin>>,
}

/// The catalog, by id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    apps: BTreeMap<String, App>,
    replaced: BTreeMap<String, String>,
    origins: BTreeMap<String, String>,
}

impl Catalog {
    /// The recomp `id`, also under the id that replaced it.
    pub fn get(&self, id: &str) -> Option<&App> {
        self.apps
            .get(id)
            .or_else(|| self.apps.get(self.replaced.get(id)?))
    }

    /// The console's name for an origin id (`n64` -> `Nintendo 64`).
    pub fn origin_name(&self, origin: &str) -> Option<&str> {
        self.origins.get(origin).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.apps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }
}

/// Reads `pc-catalog.json`. Entries that don't have the expected shape are skipped.
pub fn parse(json: &str) -> Result<Catalog, String> {
    let raw: Raw =
        serde_json::from_str(json).map_err(|e| format!("the catalog is not valid: {e}"))?;
    let mut apps = BTreeMap::new();
    let newer = raw
        .apps_min
        .into_iter()
        .filter_map(|g| g.0)
        .flat_map(|g| g.apps);
    for mut app in raw.apps.into_iter().chain(newer).filter_map(|a| a.0) {
        // Some entries carry the details of another game (an unlucky IGDB match): leave them out.
        if let Some(game) = app.game.clone().or_else(|| app.name.clone()) {
            drop_unrelated(&mut app.about, &game);
        }
        for sub in &mut app.games {
            if let Some(name) = sub.name.clone() {
                drop_unrelated(&mut sub.about, &name);
            }
        }
        if !app.id.is_empty() {
            apps.entry(app.id.clone()).or_insert(app);
        }
    }
    Ok(Catalog {
        apps,
        replaced: raw.replaced,
        origins: raw
            .origins
            .into_iter()
            .filter_map(|o| o.0)
            .map(|o| (o.id, o.name))
            .collect(),
    })
}

/// The words of a title that tell it apart, lower case, common accents folded.
fn title_words(title: &str) -> Vec<String> {
    const SMALL: [&str; 9] = ["the", "of", "a", "an", "and", "to", "in", "on", "for"];
    let folded: String = title
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    folded
        .split_whitespace()
        .filter(|w| !SMALL.contains(w))
        .map(str::to_string)
        .collect()
}

/// Forgets `about` when it names a game that shares no word with `game`.
fn drop_unrelated(about: &mut About, game: &str) {
    let Some(name) = about.name.as_deref() else {
        return;
    };
    let ours = title_words(game);
    let theirs = title_words(name);
    if !ours.is_empty() && !theirs.is_empty() && !theirs.iter().any(|w| ours.contains(w)) {
        *about = About::default();
    }
}

/// What RecompLauncher's players reported about how well a recomp runs
/// (`cache/play-scores.json`, `pc.<id>.score`, 0-100).
pub fn play_score(json: &str, id: &str) -> Option<u8> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let score = v["pc"][id]["score"].as_u64()?;
    u8::try_from(score).ok().filter(|s| *s <= 100)
}

/// A value that is `None` when it doesn't have the expected shape, instead of failing the whole
/// file.
#[derive(Debug, Clone, Default)]
struct Lenient<T>(Option<T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Lenient<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(d)?;
        Ok(Lenient(T::deserialize(value).ok()))
    }
}

fn lenient_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string))
}

fn lenient_strings<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default())
}

fn lenient_u8<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value
        .as_f64()
        .filter(|n| (0.0..=100.0).contains(n))
        .map(|n| n.round() as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = include_str!("../tests/fixtures/data/cache/pc-catalog.json");

    #[test]
    fn reads_apps_newer_apps_and_replacements() {
        let c = parse(CATALOG).unwrap();
        let starfall = c.get("starfall-recomp").unwrap();
        assert_eq!(starfall.name.as_deref(), Some("Starfall Recompiled"));
        assert_eq!(starfall.game.as_deref(), Some("Starfall 64"));
        assert_eq!(starfall.about.rating, Some(87));
        assert_eq!(starfall.about.genres, ["Shooter", "Adventure"]);
        assert_eq!(
            starfall.art.cover(),
            Some("https://recompstore.com/media/starfall-project-cover.jpg"),
            "the project's picture wins"
        );
        assert_eq!(
            starfall.art.hero(),
            Some("https://recompstore.com/media/starfall-hero.jpg")
        );
        assert_eq!(c.get("old-starfall").unwrap().id, "starfall-recomp");
        assert_eq!(c.origin_name("n64"), Some("Nintendo 64"));
        // From apps_min; the copy in apps wins for ids in both.
        assert_eq!(
            c.get("moonlit-port").unwrap().name.as_deref(),
            Some("Moonlit Port")
        );
        assert_eq!(
            c.get("boot-only").unwrap().name.as_deref(),
            Some("Boot Only")
        );
        let athelas = c.get("athelas").unwrap();
        let fotr = athelas.sub_game("fotr").unwrap();
        assert_eq!(fotr.name.as_deref(), Some("The Fellowship"));
        assert_eq!(
            fotr.art.cover(),
            Some("https://recompstore.com/media/fotr-cover.jpg")
        );
        assert!(c.get("not-an-object").is_none());
        assert!(c.get("nope").is_none());
    }

    #[test]
    fn odd_values_are_skipped() {
        let c =
            parse(r#"{"apps":[1,{"id":"a","name":5,"tags":"x","about":{"rating":120}}]}"#).unwrap();
        let a = c.get("a").unwrap();
        assert_eq!(
            (a.name.as_deref(), a.tags.len(), a.about.rating),
            (None, 0, None)
        );
        assert_eq!(c.len(), 1);
        assert!(parse("\"x\"").is_err());
    }

    #[test]
    fn details_of_another_game_are_dropped() {
        let c = parse(CATALOG).unwrap();
        let wrong = c.get("wrong-details").unwrap();
        assert_eq!(wrong.about, About::default());
        assert_eq!(
            wrong.game.as_deref(),
            Some("Legend of Zelda Ocarina of time")
        );
        assert_eq!(
            title_words("Pokémon: Black / White"),
            ["pokemon", "black", "white"]
        );
        let mut about = About {
            name: Some("Pokémon Black Version".into()),
            ..About::default()
        };
        drop_unrelated(&mut about, "Pokemon Black / Pokemon White");
        assert!(about.name.is_some(), "kept");
    }

    #[test]
    fn play_scores() {
        let scores = r#"{"pc":{"a":{"score":91},"b":{"score":300},"c":{}}}"#;
        assert_eq!(play_score(scores, "a"), Some(91));
        assert_eq!(play_score(scores, "b"), None);
        assert_eq!(play_score(scores, "c"), None);
        assert_eq!(play_score("nope", "a"), None);
    }
}

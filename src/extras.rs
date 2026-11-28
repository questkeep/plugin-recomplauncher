//! What RecompLauncher keeps about a recomp besides the library: its achievements and the
//! releases of its project (shown as news). Both are files RecompLauncher already wrote, so the
//! plugin needs no web access. No SDK calls here, so it is tested natively.
//!
//! - **Achievements** (RecompLauncher's `ach.rs`): the definitions of a game are
//!   `achievements/lists/<game>.json` (a developer's override in `achievements/dev-lists/`),
//!   `{achievements: [{id, title, description, bonus, ...}]}`; the player's unlocks are
//!   `achievements/store.json`, `{unlocks: [{game, id, at, ...}]}` with `at` in unix seconds.
//!   `achievements/games.json` lists the games that have achievements with their count, used when
//!   no list was kept yet. RecompLauncher fetches the lists only for accounts the website lets use
//!   achievements, so for most players these files don't exist and nothing is reported.
//! - **News**: `cache/releases/<owner>__<repo>.json`, the project's releases in GitHub's shape
//!   (`name`, `tag_name`, `html_url`, `published_at`, `body`), newest first.

use std::collections::BTreeMap;

use questkeep_plugin_sdk::model::{Achievement, Achievements, GameNews, NewsItem};
use serde_json::Value;

/// The file name RecompLauncher gives a game's achievement list (`ach.rs`: only letters, digits
/// and `-_.`).
pub fn list_file_name(game: &str) -> Option<String> {
    let safe: String = game
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .collect();
    (!safe.is_empty() && safe.chars().any(|c| c != '.')).then(|| format!("{safe}.json"))
}

/// The file name of a project's cached releases (`catalog.rs`: `:` becomes `_`, `/` becomes
/// `__`). `None` for anything that could leave the folder.
pub fn releases_file_name(repo: &str) -> Option<String> {
    let name = repo.replace(':', "_").replace('/', "__");
    (!name.is_empty() && !name.contains("..") && !name.contains('\\'))
        .then(|| format!("{name}.json"))
}

/// The project's release page, for a GitHub project (`owner/name`).
pub fn releases_url(repo: &str) -> Option<String> {
    github_repo(repo).map(|r| format!("https://github.com/{r}/releases"))
}

/// The project's page, for a GitHub project (`owner/name`).
pub fn project_url(repo: &str) -> Option<String> {
    github_repo(repo).map(|r| format!("https://github.com/{r}"))
}

fn github_repo(repo: &str) -> Option<&str> {
    let mut parts = repo.split('/');
    let ok = |p: Option<&str>| {
        p.is_some_and(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
    };
    (ok(parts.next()) && ok(parts.next()) && parts.next().is_none()).then_some(repo)
}

fn num(v: &Value, key: &str) -> Option<u64> {
    v.get(key).and_then(|n| {
        n.as_u64()
            .or_else(|| n.as_str().and_then(|s| s.parse().ok()))
    })
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// The player's achievements in `game`. `list`: the game's list file, `store`: `store.json`,
/// `games`: `games.json` (each may be missing). `None` when nothing says the game has any.
pub fn achievements(
    game: &str,
    list: Option<&str>,
    store: Option<&str>,
    games: Option<&str>,
) -> Option<Achievements> {
    let parse = |s: Option<&str>| s.and_then(|s| serde_json::from_str::<Value>(s).ok());
    let list = parse(list);
    let store = parse(store);
    let defs: Vec<Value> = list
        .as_ref()
        .and_then(|l| l["achievements"].as_array().cloned())
        .unwrap_or_default();
    let by_id: BTreeMap<u64, &Value> = defs
        .iter()
        .filter_map(|d| Some((num(d, "id")?, d)))
        .collect();
    // The earliest unlock of each achievement.
    let mut unlocked: BTreeMap<u64, Option<i64>> = BTreeMap::new();
    for u in store
        .as_ref()
        .and_then(|s| s["unlocks"].as_array())
        .into_iter()
        .flatten()
    {
        if u["game"].as_str() != Some(game) {
            continue;
        }
        let Some(id) = num(u, "id") else { continue };
        let at = num(u, "at")
            .and_then(|t| i64::try_from(t).ok())
            .filter(|t| *t > 0);
        let entry = unlocked.entry(id).or_insert(at);
        if let (Some(old), Some(new)) = (*entry, at) {
            *entry = Some(old.min(new));
        }
    }
    let total = if defs.is_empty() {
        parse(games)
            .and_then(|g| {
                g.as_array()?
                    .iter()
                    .find(|e| e["id"].as_str() == Some(game))
                    .and_then(|e| num(e, "achievements"))
            })
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    } else {
        u32::try_from(defs.len()).unwrap_or(u32::MAX)
    };
    if total == 0 && unlocked.is_empty() {
        return None;
    }
    let mut list: Vec<Achievement> = unlocked
        .into_iter()
        .map(|(id, at)| {
            let def = by_id.get(&id);
            Achievement {
                name: def
                    .and_then(|d| text(d, "title"))
                    .unwrap_or_else(|| format!("Achievement {id}")),
                description: def.and_then(|d| text(d, "description")),
                icon: None,
                unlocked_at: at,
                percent: None,
            }
        })
        .collect();
    // Most recent first; unknown times last.
    list.sort_by_key(|a| std::cmp::Reverse(a.unlocked_at));
    Some(Achievements {
        total: total.max(u32::try_from(list.len()).unwrap_or(u32::MAX)),
        unlocked: list,
    })
}

/// Markdown to a short plain-text snippet.
fn snippet(markdown: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for line in markdown.lines() {
        let line = line
            .trim()
            .trim_start_matches(['#', '>', '-', '*', ' '])
            .replace("**", "")
            .replace('`', "");
        if line.is_empty() || line.starts_with("[!") || line.starts_with("![") {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(line.trim());
        if out.chars().count() > max_chars {
            break;
        }
    }
    if out.chars().count() > max_chars {
        let cut: String = out.chars().take(max_chars).collect();
        let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
        format!("{}…", cut.trim_end_matches([',', '.', ';', ':']))
    } else {
        out
    }
}

/// The newest releases of the project as news. `releases`: the cached release list.
pub fn news(repo: &str, releases: &str, max: usize) -> Option<GameNews> {
    let list: Vec<Value> = serde_json::from_str(releases).ok()?;
    let source = format!("{repo} releases");
    let mut items: Vec<NewsItem> = list
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false))
        .filter_map(|r| {
            let url = text(r, "html_url").filter(|u| u.starts_with("https://"))?;
            let tag = text(r, "tag_name");
            let title = text(r, "name").or(tag)?;
            let date = text(r, "published_at")
                .and_then(|d| chrono::DateTime::parse_from_rfc3339(&d).ok())
                .map(|d| d.timestamp());
            Some(NewsItem {
                title,
                url,
                date,
                source: source.clone(),
                snippet: snippet(r["body"].as_str().unwrap_or(""), 300),
                image: None,
            })
        })
        .collect();
    // Newest first: the list is in the order the releases were created, and test builds get
    // published later. Undated ones last.
    items.sort_by_key(|i| std::cmp::Reverse(i.date));
    items.truncate(max);
    (!items.is_empty()).then(|| GameNews {
        items,
        all_url: releases_url(repo),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &str = "tests/fixtures/data";

    fn read(rel: &str) -> Option<String> {
        std::fs::read_to_string(format!("{DATA}/{rel}")).ok()
    }

    #[test]
    fn file_names_stay_in_their_folder() {
        assert_eq!(
            list_file_name("starfall-recomp").as_deref(),
            Some("starfall-recomp.json")
        );
        assert_eq!(list_file_name("../x").as_deref(), Some("..x.json"));
        assert_eq!(list_file_name(".."), None);
        assert_eq!(list_file_name("/"), None);
        assert_eq!(
            releases_file_name("owner/name").as_deref(),
            Some("owner__name.json")
        );
        assert_eq!(
            releases_file_name("forgejo:git.example.dev/a/b").as_deref(),
            Some("forgejo_git.example.dev__a__b.json")
        );
        assert_eq!(releases_file_name("../../x"), None);
        assert_eq!(releases_file_name(""), None);
        assert_eq!(
            releases_url("owner/name").as_deref(),
            Some("https://github.com/owner/name/releases")
        );
        assert_eq!(releases_url("gitlab:group/sub/name"), None);
        assert_eq!(project_url("../x"), None);
    }

    #[test]
    fn achievements_from_the_list_and_the_unlocks() {
        let a = achievements(
            "starfall-recomp",
            read("achievements/lists/starfall-recomp.json").as_deref(),
            read("achievements/store.json").as_deref(),
            read("achievements/games.json").as_deref(),
        )
        .unwrap();
        assert_eq!(a.total, 3);
        let names: Vec<&str> = a.unlocked.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(names, ["Barrel Roll", "Lift Off"], "most recent first");
        assert_eq!(
            a.unlocked[1].unlocked_at,
            Some(1_795_000_100),
            "the earliest unlock"
        );
        assert_eq!(
            a.unlocked[1].description.as_deref(),
            Some("Clear the first level.")
        );
    }

    #[test]
    fn achievements_without_a_list() {
        // games.json gives the count; an unlock without a definition gets a plain name.
        let a = achievements(
            "boot-only",
            None,
            read("achievements/store.json").as_deref(),
            read("achievements/games.json").as_deref(),
        )
        .unwrap();
        assert_eq!(a.total, 12);
        assert_eq!(a.unlocked[0].name, "Achievement 7");
        assert!(achievements("dev-build", None, None, None).is_none());
        assert!(
            achievements(
                "dev-build",
                None,
                read("achievements/store.json").as_deref(),
                read("achievements/games.json").as_deref()
            )
            .is_none()
        );
    }

    #[test]
    fn releases_become_news() {
        let releases = read("cache/releases/starfall-dev__StarfallRecomp.json").unwrap();
        let news = news("starfall-dev/StarfallRecomp", &releases, 5).unwrap();
        assert_eq!(
            news.items.len(),
            2,
            "drafts and entries without a page are left out"
        );
        let first = &news.items[0];
        assert_eq!(first.title, "Starfall Recompiled 1.2.0");
        assert_eq!(first.date, Some(1_795_000_000));
        assert_eq!(first.source, "starfall-dev/StarfallRecomp releases");
        assert_eq!(
            first.snippet,
            "What's new Widescreen menus. Fixed a crash on boot."
        );
        assert_eq!(news.items[1].title, "v1.1.0", "the tag without a name");
        assert_eq!(
            news.all_url.as_deref(),
            Some("https://github.com/starfall-dev/StarfallRecomp/releases")
        );
        assert!(super::news("a/b", "[]", 5).is_none());
        assert!(super::news("a/b", "{", 5).is_none());
    }

    #[test]
    fn snippets_are_cut_at_a_word() {
        let long = "word ".repeat(100);
        let s = snippet(&long, 20);
        assert!(s.ends_with('…') && s.chars().count() <= 21, "{s}");
        assert_eq!(
            snippet("> [!NOTE]\n> Beta.\n![img](x)\n**Bold**", 50),
            "Beta. Bold"
        );
    }
}

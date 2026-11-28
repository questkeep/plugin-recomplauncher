//! Finding RecompLauncher: its program and its data folder, per platform. No SDK calls here: the
//! caller hands in the "Apps" list entries and the known folders (paths as the plugin sees them),
//! so this is tested natively against temporary folders.
//!
//! - **Windows:** the program from RecompLauncher's entry in the "Apps" list (key or name
//!   `RecompLauncher`; its install location, else its icon), else the per-user default
//!   `%LOCALAPPDATA%\RecompLauncher\recomplauncher.exe` (both seen on a PC with 0.90 beta 69). The
//!   data folder is `%APPDATA%\com.recomplauncher.app`, or `data` next to the program when a
//!   `portable` or `portable.txt` file is there (RecompLauncher's `lib.rs`, `data_dir_early`).
//! - **Linux:** a `recomplauncher` program in the usual program folders (the .deb and the Arch
//!   package install `/usr/bin/recomplauncher`) or a `RecompLauncher*.AppImage` in `~/Applications`
//!   or the home folder, with `~/.local/share/com.recomplauncher.app`; else the Flatpak
//!   (`flatpak run com.recomplauncher.RecompLauncher`) with its data folder below `~/.var/app`.
//! - **macOS:** `RecompLauncher.app` in `/Applications` or `~/Applications`, with
//!   `~/Library/Application Support/com.recomplauncher.app`.
//!
//! Without the program the games are still listed when the data folder exists (they start
//! through their own program when `library.json` names it).

use std::path::Path;

use questkeep_plugin_sdk::registry::UninstallEntry;

/// The program on Windows.
pub const WINDOWS_EXE: &str = "recomplauncher.exe";
/// The program elsewhere.
pub const UNIX_EXE: &str = "recomplauncher";
/// RecompLauncher's data folder name (its Tauri identifier).
pub const DATA_DIR: &str = "com.recomplauncher.app";
pub const FLATPAK_ID: &str = "com.recomplauncher.RecompLauncher";
/// Program folders tried instead of `PATH` (below the file system root as the plugin sees it).
pub const UNIX_BIN_DIRS: [&str; 4] = ["/usr/bin", "/usr/local/bin", "/opt/recomplauncher", "/bin"];
pub const MACOS_APP: &str = "Applications/RecompLauncher.app/Contents/MacOS/recomplauncher";

/// How RecompLauncher is started: `program` with `prefix` before the arguments (`flatpak run
/// <id>`). Paths as the plugin sees them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Command {
    pub program: String,
    pub prefix: Vec<String>,
}

impl Command {
    /// The command line arguments: the prefix, then `args`.
    pub fn args(&self, args: &[&str]) -> String {
        self.prefix
            .iter()
            .map(String::as_str)
            .chain(args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The program's folder, for a program given by its path.
    pub fn dir(&self) -> Option<String> {
        self.program
            .rsplit_once('/')
            .map(|(dir, _)| dir.to_string())
            .filter(|d| !d.is_empty())
    }

    /// The executable's file name, as the process is called.
    pub fn process_name(&self) -> String {
        if self.prefix.is_empty() {
            let name = self
                .program
                .rsplit('/')
                .next()
                .unwrap_or(&self.program)
                .to_string();
            // An AppImage runs the program inside it.
            if name.to_ascii_lowercase().ends_with(".appimage") {
                return UNIX_EXE.into();
            }
            name
        } else {
            UNIX_EXE.into()
        }
    }
}

/// What was found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// RecompLauncher's data folder (with `library.json`), when it exists.
    pub data_dir: Option<String>,
    pub command: Option<Command>,
}

fn is_file(path: &String) -> bool {
    Path::new(path).is_file()
}

fn is_dir(path: &String) -> bool {
    Path::new(path).is_dir()
}

/// A path value from the registry: quotes and an icon index (`,0`) removed.
fn clean(value: &str) -> &str {
    let value = value.trim();
    let value = match value.rsplit_once(',') {
        Some((path, index)) if index.trim().parse::<i32>().is_ok() => path.trim(),
        _ => value,
    };
    value.trim_matches('"').trim()
}

/// Where RecompLauncher's "Apps" entry says the program is (paths of this PC, best first).
pub fn program_candidates(entries: &[UninstallEntry]) -> Vec<String> {
    let Some(entry) = entries.iter().find(|e| {
        e.key.eq_ignore_ascii_case("RecompLauncher")
            || e.display_name
                .as_deref()
                .is_some_and(|n| n.trim().eq_ignore_ascii_case("RecompLauncher"))
    }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(dir) = entry.install_location.as_deref().map(clean)
        && !dir.is_empty()
    {
        {
            out.push(format!(
                "{}\\{WINDOWS_EXE}",
                dir.trim_end_matches(['\\', '/'])
            ));
        }
    }
    if let Some(icon) = entry.display_icon.as_deref().map(clean)
        && icon.to_ascii_lowercase().ends_with(WINDOWS_EXE)
    {
        out.push(icon.to_string());
    }
    out
}

/// The data folder of a portable install next to `program_dir`.
fn portable_data(program_dir: &str) -> Option<String> {
    let dir = Path::new(program_dir);
    (dir.join("portable").is_file() || dir.join("portable.txt").is_file())
        .then(|| format!("{program_dir}/data"))
}

/// Windows. `programs`: the "Apps" entry's candidates as the plugin sees them.
pub fn windows(programs: &[String], local_app_data: Option<&str>, app_data: Option<&str>) -> Found {
    let program = programs
        .iter()
        .cloned()
        .chain(local_app_data.map(|d| format!("{d}/RecompLauncher/{WINDOWS_EXE}")))
        .find(is_file);
    let command = program.map(|program| Command {
        program,
        prefix: Vec::new(),
    });
    let data_dir = command
        .as_ref()
        .and_then(Command::dir)
        .and_then(|dir| portable_data(&dir))
        .or_else(|| app_data.map(|d| format!("{d}/{DATA_DIR}")));
    Found {
        data_dir: data_dir.filter(is_dir),
        command,
    }
}

/// An AppImage of RecompLauncher in `dir` (`RecompLauncher*.AppImage`, any case).
fn appimage_in(dir: &str) -> Option<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            lower.starts_with("recomplauncher") && lower.ends_with(".appimage")
        })
        .map(|name| format!("{dir}/{name}"))
        .filter(is_file)
        .collect();
    // The newest version's name sorts last.
    found.sort();
    found.pop()
}

/// Linux and macOS. `root` is the file system root as the plugin sees it (`/host`), `home` and
/// `data` the known folders (the user's data folder: `~/.local/share`, `~/Library/Application
/// Support`).
pub fn unix(root: &str, home: Option<&str>, data: Option<&str>, macos: bool) -> Found {
    let native = data.map(|d| format!("{d}/{DATA_DIR}"));
    let mut programs: Vec<String> = Vec::new();
    if macos {
        programs.push(format!("{root}/{MACOS_APP}"));
        if let Some(home) = home {
            programs.push(format!("{home}/{MACOS_APP}"));
        }
    } else {
        programs.extend(
            UNIX_BIN_DIRS
                .iter()
                .map(|dir| format!("{root}{dir}/{UNIX_EXE}")),
        );
        if let Some(home) = home {
            programs.push(format!("{home}/.local/bin/{UNIX_EXE}"));
            programs.extend(appimage_in(&format!("{home}/Applications")));
            programs.extend(appimage_in(home));
        }
    }
    if let Some(program) = programs.into_iter().find(is_file) {
        return Found {
            data_dir: native.filter(is_dir),
            command: Some(Command {
                program,
                prefix: Vec::new(),
            }),
        };
    }
    let flatpak = home
        .filter(|_| !macos)
        .map(|h| format!("{h}/.var/app/{FLATPAK_ID}/data/{DATA_DIR}"))
        .filter(is_dir);
    if let Some(dir) = flatpak {
        return Found {
            data_dir: Some(dir),
            command: Some(Command {
                program: "flatpak".into(),
                prefix: vec!["run".into(), FLATPAK_ID.into()],
            }),
        };
    }
    Found {
        data_dir: native.filter(is_dir),
        command: None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    struct Temp(String);

    impl Temp {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "recomplauncher-detect-{}-{name}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir.to_string_lossy().replace('\\', "/"))
        }

        fn file(&self, rel: &str) -> String {
            let path = format!("{}/{rel}", self.0);
            fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
            path
        }

        fn dir(&self, rel: &str) -> String {
            let path = format!("{}/{rel}", self.0);
            fs::create_dir_all(&path).unwrap();
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_apps_entry_names_the_program() {
        // As seen on a PC: quoted install location and icon.
        let entry = UninstallEntry {
            key: "RecompLauncher".into(),
            display_name: Some("RecompLauncher".into()),
            publisher: Some("Ripalda".into()),
            install_location: Some(r#""C:\Users\me\AppData\Local\RecompLauncher""#.into()),
            display_icon: Some(
                r#""C:\Users\me\AppData\Local\RecompLauncher\recomplauncher.exe",0"#.into(),
            ),
            ..UninstallEntry::default()
        };
        let other = UninstallEntry {
            key: "Other".into(),
            install_location: Some("C:\\Other".into()),
            ..UninstallEntry::default()
        };
        assert_eq!(
            program_candidates(&[other, entry]),
            [
                r"C:\Users\me\AppData\Local\RecompLauncher\recomplauncher.exe",
                r"C:\Users\me\AppData\Local\RecompLauncher\recomplauncher.exe"
            ]
        );
        assert!(program_candidates(&[]).is_empty());
        assert_eq!(clean(r#""C:\a b\x.exe", 0"#), r"C:\a b\x.exe");
        assert_eq!(clean("C:\\a,b"), "C:\\a,b");
    }

    #[test]
    fn windows_installed_and_portable() {
        let t = Temp::new("win");
        let local = t.dir("Local");
        let exe = t.file("Local/RecompLauncher/recomplauncher.exe");
        let roaming = t.dir("Roaming");
        let data = t.dir("Roaming/com.recomplauncher.app");
        let found = windows(
            &[format!("{}/missing.exe", t.0)],
            Some(&local),
            Some(&roaming),
        );
        assert_eq!(found.data_dir.as_deref(), Some(data.as_str()));
        assert_eq!(found.command.as_ref().unwrap().program, exe);
        assert_eq!(found.command.unwrap().process_name(), "recomplauncher.exe");

        let p = Temp::new("portable");
        let exe = p.file("RL/recomplauncher.exe");
        p.file("RL/portable.txt");
        let data = p.dir("RL/data");
        let found = windows(std::slice::from_ref(&exe), None, Some(&roaming));
        assert_eq!(found.data_dir.as_deref(), Some(data.as_str()));
        assert_eq!(found.command.unwrap().program, exe);

        let found = windows(&[], None, Some(&roaming));
        assert!(
            found.command.is_none() && found.data_dir.is_some(),
            "data only"
        );
        assert_eq!(windows(&[], None, None), Found::default());
    }

    #[test]
    fn linux_program_appimage_flatpak_or_data_only() {
        let t = Temp::new("linux");
        let home = t.dir("home/me");
        let data = t.dir("home/me/.local/share");
        let native = t.dir("home/me/.local/share/com.recomplauncher.app");
        let flatpak =
            t.dir("home/me/.var/app/com.recomplauncher.RecompLauncher/data/com.recomplauncher.app");

        let found = unix(&t.0, Some(&home), Some(&data), false);
        assert_eq!(found.data_dir.as_deref(), Some(flatpak.as_str()));
        let command = found.command.unwrap();
        assert_eq!(command.program, "flatpak");
        assert_eq!(
            command.args(&["--play", "x"]),
            "run com.recomplauncher.RecompLauncher --play x"
        );
        assert_eq!(command.dir(), None);
        assert_eq!(command.process_name(), "recomplauncher");

        let appimage = t.file("home/me/Applications/RecompLauncher_0.90.0_amd64.AppImage");
        let found = unix(&t.0, Some(&home), Some(&data), false);
        assert_eq!(found.data_dir.as_deref(), Some(native.as_str()));
        let command = found.command.unwrap();
        assert_eq!(command.program, appimage);
        assert_eq!(command.process_name(), "recomplauncher");

        let program = t.file("usr/bin/recomplauncher");
        let found = unix(&t.0, Some(&home), Some(&data), false);
        assert_eq!(
            found.command.unwrap().program,
            program,
            "a system program wins"
        );

        let t2 = Temp::new("data-only");
        let data2 = t2.dir("share");
        t2.dir("share/com.recomplauncher.app");
        let found = unix(&t2.0, None, Some(&data2), false);
        assert!(found.data_dir.is_some() && found.command.is_none());
    }

    #[test]
    fn macos_app_bundle() {
        let t = Temp::new("mac");
        let app = t.file("Applications/RecompLauncher.app/Contents/MacOS/recomplauncher");
        let found = unix(&t.0, None, None, true);
        assert_eq!(found.command.unwrap().program, app);
        assert!(unix(&t.0, None, None, false).command.is_none());
    }
}

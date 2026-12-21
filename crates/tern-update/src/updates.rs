//! Finding updates, without root: pacman's through `checkupdates` (pacman-contrib, which syncs
//! a copy of the package databases of its own), Flatpak's through `flatpak remote-ls --updates`,
//! and Tern's own by fetching its git checkout and comparing it with the commit `tern update`
//! last built (it notes it in ~/.local/share/tern/installed).
//! The last check is kept in ~/.cache/tern/updates.json for the app and the notifier to share;
//! how often to check and whether to notify, in ~/.config/tern/updates.toml.

use serde::{Deserialize, Serialize};

/// A system package with a newer version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    pub name: String,
    pub from: String,
    pub to: String,
}

/// A Flatpak app or runtime with an update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flatpak {
    /// Its name ("Zen Browser"), or its id when it has none.
    pub name: String,
    pub id: String,
    pub version: String,
    pub size: String,
}

/// A change to Tern: one commit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    /// Short.
    pub hash: String,
    /// Seconds since 1970.
    pub when: i64,
    #[serde(default)]
    pub author: String,
    pub subject: String,
    /// The rest of its message.
    pub body: String,
}

/// Tern, built from its checkout.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tern {
    pub repo: String,
    /// The commit installed, and the latest on GitHub (short).
    pub installed: String,
    pub latest: String,
    /// Their versions (Cargo.toml's [workspace.package]), from v0.1.0 on; None before then.
    #[serde(default)]
    pub installed_version: Option<String>,
    #[serde(default)]
    pub latest_version: Option<String>,
    /// What's new since the installed one, newest first.
    pub commits: Vec<Commit>,
    /// The installer changed too (system files and packages `tern pull` doesn't do).
    pub installer_changed: bool,
    /// Why `tern pull` can't move the checkout on by itself (changes or commits of your own).
    pub blocked: Option<String>,
    /// The checkout already has the latest: it only needs building (`tern update`).
    pub pulled: bool,
    /// The changes on GitHub, when the checkout came from there.
    pub compare_url: Option<String>,
}

impl Tern {
    pub fn has_update(&self) -> bool {
        !self.commits.is_empty()
    }

    /// The installed build and the latest, as people know them: "v0.1.4", or the commit for
    /// one from before Tern had versions.
    pub fn installed_name(&self) -> String {
        self.installed_version.as_ref().map_or_else(|| self.installed.clone(), |v| format!("v{v}"))
    }

    pub fn latest_name(&self) -> String {
        self.latest_version.as_ref().map_or_else(|| self.latest.clone(), |v| format!("v{v}"))
    }

    /// The command that updates it.
    pub fn command(&self) -> String {
        format!("{}/bin/tern {}", self.repo, if self.pulled { "update" } else { "pull" })
    }
}

/// One check's result: `None` for a source that couldn't be checked (its error), so a failed
/// check isn't taken for "up to date".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    /// Seconds since 1970.
    pub checked: i64,
    pub packages: Vec<Package>,
    pub flatpaks: Vec<Flatpak>,
    /// Why pacman's or Flatpak's check failed, if it did.
    #[serde(default)]
    pub pacman_error: Option<String>,
    #[serde(default)]
    pub flatpak_error: Option<String>,
    /// Whether this system has them at all.
    #[serde(default)]
    pub has_pacman: bool,
    #[serde(default)]
    pub has_flatpak: bool,
    /// Tern, when it's installed from a checkout, and why its check failed if it did.
    #[serde(default)]
    pub tern: Option<Tern>,
    #[serde(default)]
    pub tern_error: Option<String>,
    /// The updates last notified about, so the same ones aren't notified twice.
    #[serde(default)]
    pub notified: Vec<String>,
}

impl Found {
    pub fn count(&self) -> usize {
        self.packages.len() + self.flatpaks.len() + self.tern_update().is_some() as usize
    }

    /// Tern, when there's a newer one.
    pub fn tern_update(&self) -> Option<&Tern> {
        self.tern.as_ref().filter(|t| t.has_update())
    }

    /// Each update by name and new version: what's new since the last notification.
    pub fn keys(&self) -> Vec<String> {
        self.packages
            .iter()
            .map(|p| format!("{}={}", p.name, p.to))
            .chain(self.flatpaks.iter().map(|f| format!("{}={}", f.id, f.version)))
            .chain(self.tern_update().map(|t| format!("tern={}", t.latest)))
            .collect()
    }

    /// Packages whose update only takes full effect after a restart.
    pub fn needs_restart(&self) -> Vec<&str> {
        self.packages.iter().map(|p| p.name.as_str()).filter(|n| restart_package(n)).collect()
    }

    pub fn load() -> Found {
        std::fs::read_to_string(cache_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let p = cache_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(t) = serde_json::to_string_pretty(self) {
            // write then rename, so a reader never sees half a file
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, t).is_ok() {
                let _ = std::fs::rename(tmp, p);
            }
        }
    }
}

/// The kernel, its firmware and drivers, the init system and the C library: running ones stay
/// the old version until a restart.
pub fn restart_package(name: &str) -> bool {
    let kernel = name == "linux" || (name.starts_with("linux-") && !name.starts_with("linux-firmware") && !name.ends_with("-headers") && !name.ends_with("-docs") && !name.starts_with("linux-api"));
    kernel
        || name.starts_with("linux-firmware")
        || name.starts_with("nvidia")
        || matches!(name, "systemd" | "systemd-libs" | "glibc" | "mesa" | "amd-ucode" | "intel-ucode" | "dbus" | "dbus-broker")
}

pub fn cache_path() -> std::path::PathBuf {
    tern_common::cache_dir().join("updates.json")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Notify when there are new updates.
    pub notify: bool,
    /// Hours between checks; 0 for none (only in the app).
    pub every_hours: u32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { notify: true, every_hours: 6 }
    }
}

impl Settings {
    pub fn path() -> std::path::PathBuf {
        tern_common::config_dir().join("updates.toml")
    }
    pub fn load() -> Settings {
        std::fs::read_to_string(Settings::path()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(t) = toml::to_string_pretty(self) {
            let _ = std::fs::create_dir_all(tern_common::config_dir());
            let _ = std::fs::write(Settings::path(), format!("# Tern's software updates (tern-update).\n{t}"));
        }
    }
}

pub fn has(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// Check both (blocking, and slow: checkupdates downloads the package lists). Keeps what was
/// last notified about.
pub fn check() -> Found {
    let tern = std::thread::spawn(check_tern);
    let has_pacman = has("pacman");
    let has_flatpak = has("flatpak");
    let (packages, pacman_error) = if !has_pacman {
        (vec![], None)
    } else if !has("checkupdates") {
        (vec![], Some("Checking needs checkupdates: sudo pacman -S pacman-contrib".to_string()))
    } else {
        match std::process::Command::new("checkupdates").env("LC_ALL", "C").output() {
            // 0: some, 2: none
            Ok(o) if o.status.code() == Some(0) || o.status.code() == Some(2) => (parse_checkupdates(&String::from_utf8_lossy(&o.stdout)), None),
            Ok(o) => (vec![], Some(last_line(&o.stderr, "checkupdates failed (no network?)"))),
            Err(e) => (vec![], Some(e.to_string())),
        }
    };
    let (flatpaks, flatpak_error) = if !has_flatpak {
        (vec![], None)
    } else {
        match std::process::Command::new("flatpak").args(["remote-ls", "--updates", "--columns=name,application,version,download-size"]).env("LC_ALL", "C").output() {
            Ok(o) if o.status.success() => (parse_flatpak(&String::from_utf8_lossy(&o.stdout)), None),
            Ok(o) => (vec![], Some(last_line(&o.stderr, "flatpak couldn't check (no network?)"))),
            Err(e) => (vec![], Some(e.to_string())),
        }
    };
    Found {
        checked: chrono::Utc::now().timestamp(),
        packages,
        flatpaks,
        pacman_error,
        flatpak_error,
        has_pacman,
        has_flatpak,
        notified: Found::load().notified,
        ..match tern.join() {
            Ok(Ok(t)) => Found { tern: t, ..Default::default() },
            Ok(Err(e)) => Found { tern_error: Some(e), ..Default::default() },
            Err(_) => Found::default(),
        }
    }
}

/// Where `tern update` notes the commit it built, and the checkout.
pub fn installed_path() -> std::path::PathBuf {
    std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| tern_common::home().join(".local/share")).join("tern/installed")
}

/// git in the checkout: its output, or None when it fails.
fn git(repo: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git").arg("-C").arg(repo).args(args).env("LC_ALL", "C").env("GIT_TERMINAL_PROMPT", "0").stdin(std::process::Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// What's new in Tern since the installed build. Ok(None) when it isn't installed from a git
/// checkout (nothing to check).
pub fn check_tern() -> Result<Option<Tern>, String> {
    let stamp = std::fs::read_to_string(installed_path()).unwrap_or_default();
    let mut lines = stamp.lines();
    let (stamped, stamped_repo) = (lines.next().unwrap_or_default().trim().to_string(), lines.next().unwrap_or_default().trim().to_string());
    // the checkout: as noted, else the one ~/.local/bin/tern is from
    let linked = std::fs::canonicalize(tern_common::home().join(".local/bin/tern")).ok().and_then(|p| Some(p.parent()?.parent()?.display().to_string()));
    let Some(repo) = [Some(stamped_repo), linked].into_iter().flatten().find(|r| !r.is_empty() && std::path::Path::new(r).join(".git").exists()) else { return Ok(None) };
    if !has("git") {
        return Err("Checking Tern needs git".into());
    }
    let Some(upstream) = git(&repo, &["rev-parse", "-q", "--verify", "@{upstream}"]) else {
        return Err(format!("{repo} doesn't follow a branch on GitHub, so there's nothing to compare with"));
    };
    // only the remote's branches move: the code you have stays as it is
    if git(&repo, &["fetch", "-q", "--no-tags"]).is_none() {
        return Err("Couldn't reach GitHub to check for a newer Tern (no network?)".into());
    }
    let upstream = git(&repo, &["rev-parse", "@{upstream}"]).unwrap_or(upstream);
    // installed: as noted, if the checkout has it; else what's checked out (installs before
    // the note, and ones built by hand)
    let installed = if !stamped.is_empty() && git(&repo, &["cat-file", "-e", &format!("{stamped}^{{commit}}")]).is_some() {
        stamped
    } else {
        git(&repo, &["rev-parse", "HEAD"]).ok_or_else(|| format!("{repo} has no commits"))?
    };
    let range = format!("{installed}..{upstream}");
    let log = git(&repo, &["log", "--format=%h%x1f%ct%x1f%an%x1f%s%x1f%b%x1e", &range]).unwrap_or_default();
    let commits = parse_log(&log);
    let installer_changed = !commits.is_empty() && git(&repo, &["diff", "--quiet", &installed, &upstream, "--", "install.sh"]).is_none();
    let head = git(&repo, &["rev-parse", "HEAD"]).unwrap_or_default();
    let pulled = git(&repo, &["merge-base", "--is-ancestor", &upstream, &head]).is_some();
    let blocked = if pulled {
        None
    } else if git(&repo, &["symbolic-ref", "-q", "HEAD"]).is_none() {
        Some(format!("{repo} isn't on a branch, so it can't move on to the latest by itself: check out main there"))
    } else if !git(&repo, &["status", "--porcelain", "--untracked-files=no"]).unwrap_or_default().is_empty() {
        Some(format!("{repo} has changes of your own that aren't committed: commit or stash them there, then update"))
    } else if git(&repo, &["merge-base", "--is-ancestor", &head, &upstream]).is_none() {
        Some(format!("{repo} has commits of your own that aren't on GitHub: merge or rebase them there, then update"))
    } else {
        None
    };
    let short = |h: &str| h.chars().take(7).collect::<String>();
    let compare_url = git(&repo, &["remote", "get-url", "origin"]).and_then(|u| github_url(&u)).map(|base| format!("{base}/compare/{}...{}", short(&installed), short(&upstream)));
    let version = |rev: &str| git(&repo, &["show", &format!("{rev}:Cargo.toml")]).and_then(|t| workspace_version(&t));
    Ok(Some(Tern {
        installed_version: version(&installed),
        latest_version: version(&upstream),
        repo,
        installed: short(&installed),
        latest: short(&upstream),
        commits,
        installer_changed,
        blocked,
        pulled,
        compare_url,
    }))
}

/// The version in a Cargo.toml's [workspace.package], if it has one.
pub fn workspace_version(toml: &str) -> Option<String> {
    let mut inside = false;
    for l in toml.lines().map(str::trim) {
        if l.starts_with('[') {
            inside = l == "[workspace.package]";
        } else if inside && let Some(v) = l.strip_prefix("version").map(str::trim_start).and_then(|r| r.strip_prefix('=')) {
            return Some(v.trim().trim_matches('"').to_string()).filter(|v| !v.is_empty());
        }
    }
    None
}

/// `git log --format=%h%x1f%ct%x1f%an%x1f%s%x1f%b%x1e` into commits.
pub fn parse_log(t: &str) -> Vec<Commit> {
    t.split('\x1e')
        .filter_map(|c| {
            let f: Vec<&str> = c.trim_start_matches('\n').splitn(5, '\x1f').collect();
            (f.len() >= 4 && !f[0].is_empty()).then(|| Commit {
                hash: f[0].to_string(),
                when: f[1].parse().unwrap_or(0),
                author: f[2].to_string(),
                subject: f[3].to_string(),
                body: f.get(4).map(|b| without_trailers(b)).unwrap_or_default(),
            })
        })
        .collect()
}

/// A commit message's body without git's trailers at the end (Co-Authored-By, Signed-off-by).
fn without_trailers(body: &str) -> String {
    let mut lines: Vec<&str> = body.trim().lines().collect();
    let trailer = |l: &str| ["co-authored-by:", "signed-off-by:", "reviewed-by:", "acked-by:"].iter().any(|t| l.trim().to_lowercase().starts_with(t));
    while lines.last().is_some_and(|l| trailer(l) || l.trim().is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

/// A GitHub remote as the web page for it.
pub fn github_url(remote: &str) -> Option<String> {
    let r = remote.trim().trim_end_matches('/').trim_end_matches(".git");
    let path = r.strip_prefix("https://github.com/").or_else(|| r.strip_prefix("git@github.com:")).or_else(|| r.strip_prefix("ssh://git@github.com/"))?;
    Some(format!("https://github.com/{path}"))
}

fn last_line(b: &[u8], fallback: &str) -> String {
    String::from_utf8_lossy(b).lines().rev().map(str::trim).find(|l| !l.is_empty()).map(|l| l.trim_start_matches("==> ERROR: ").to_string()).unwrap_or_else(|| fallback.to_string())
}

/// `checkupdates`: "name 1.0-1 -> 1.1-1".
pub fn parse_checkupdates(t: &str) -> Vec<Package> {
    t.lines()
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            (w.len() >= 4 && w[2] == "->").then(|| Package { name: w[0].into(), from: w[1].into(), to: w[3].into() })
        })
        .collect()
}

/// `flatpak remote-ls --updates`: name, id, version and download size, tab separated.
pub fn parse_flatpak(t: &str) -> Vec<Flatpak> {
    let mut list: Vec<Flatpak> = vec![];
    for l in t.lines() {
        let c: Vec<&str> = l.split('\t').map(str::trim).collect();
        if c.len() < 2 || c[1].is_empty() || list.iter().any(|f| f.id == c[1]) {
            continue;
        }
        let name = if c[0].is_empty() { c[1] } else { c[0] };
        list.push(Flatpak { name: name.into(), id: c[1].into(), version: c.get(2).copied().unwrap_or_default().into(), size: c.get(3).copied().unwrap_or_default().into() });
    }
    list
}

/// "5 minutes ago", for when it last checked.
pub fn ago(when: i64) -> String {
    if when == 0 {
        return "Not checked yet".into();
    }
    let s = (chrono::Utc::now().timestamp() - when).max(0);
    match s {
        0..60 => "Checked just now".into(),
        60..3600 => format!("Checked {} minute{} ago", s / 60, if s / 60 == 1 { "" } else { "s" }),
        3600..86400 => format!("Checked {} hour{} ago", s / 3600, if s / 3600 == 1 { "" } else { "s" }),
        _ => format!("Checked {} day{} ago", s / 86400, if s / 86400 == 1 { "" } else { "s" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_checkupdates() {
        let p = parse_checkupdates("ada 4.0.0-1 -> 4.1.1-1\nalsa-card-profiles 1:1.6.11-2 -> 1:1.6.12-1\nnonsense\n");
        assert_eq!(p.len(), 2);
        assert_eq!(p[1], Package { name: "alsa-card-profiles".into(), from: "1:1.6.11-2".into(), to: "1:1.6.12-1".into() });
    }

    #[test]
    fn reads_flatpak() {
        let f = parse_flatpak("Zen Browser\tapp.zen_browser.zen\t1.25.1b\t170.6 MB\n\tcom.example.NoName\t2.0\t1.0 MB\n");
        assert_eq!(f[0].name, "Zen Browser");
        assert_eq!(f[1].name, "com.example.NoName");
        assert_eq!(f[0].size, "170.6 MB");
    }

    #[test]
    fn reads_git_log() {
        let c = parse_log("416d70b\x1f1766000000\x1fAda\x1fDouble tap Super\x1fAnd make it bind.\n\nMore.\n\x1e\n66eed6e\x1f1765990000\x1fAda\x1fMore scenes\x1f\x1e\n");
        assert_eq!(c.len(), 2);
        assert_eq!(c[0], Commit { hash: "416d70b".into(), when: 1766000000, author: "Ada".into(), subject: "Double tap Super".into(), body: "And make it bind.\n\nMore.".into() });
        assert_eq!(c[1].body, "");
        let signed = parse_log("abc\x1f1\x1fAda\x1fFix\x1fWhy.\n\nCo-Authored-By: X <x@y>\nSigned-off-by: Ada\n\x1e");
        assert_eq!(signed[0].body, "Why.");
    }

    #[test]
    fn github_pages() {
        for r in ["https://github.com/alastairtech/tern.git", "git@github.com:alastairtech/tern.git", "https://github.com/alastairtech/tern/"] {
            assert_eq!(github_url(r).as_deref(), Some("https://github.com/alastairtech/tern"), "{r}");
        }
        assert_eq!(github_url("https://gitlab.com/x/y.git"), None);
    }

    #[test]
    fn tern_counts_as_one_update() {
        let t = Tern { latest: "abc1234".into(), commits: vec![Commit::default(), Commit::default()], ..Default::default() };
        assert_eq!(t.latest_name(), "abc1234");
        assert_eq!(Tern { latest_version: Some("0.1.4".into()), ..t.clone() }.latest_name(), "v0.1.4");
        let f = Found { tern: Some(t), ..Default::default() };
        assert_eq!(f.count(), 1);
        assert_eq!(f.keys(), ["tern=abc1234"]);
        assert_eq!(Found { tern: Some(Tern::default()), ..Default::default() }.count(), 0);
    }

    #[test]
    fn which_need_a_restart() {
        for n in ["linux", "linux-zen", "linux-lts", "linux-firmware-intel", "nvidia-utils", "systemd", "glibc", "mesa"] {
            assert!(restart_package(n), "{n}");
        }
        for n in ["linux-zen-headers", "linux-api-headers", "firefox", "lib32-glibc", "vim"] {
            assert!(!restart_package(n), "{n}");
        }
    }

    #[test]
    fn reads_the_workspace_version() {
        let toml = "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"0.1.3\"\n";
        assert_eq!(workspace_version(toml).as_deref(), Some("0.1.3"));
        // a crate's own version isn't Tern's
        assert_eq!(workspace_version("[package]\nversion = \"0.1.0\"\n"), None);
    }
}

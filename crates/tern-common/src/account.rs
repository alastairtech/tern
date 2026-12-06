//! Accounts: the people who can log in (from /etc/passwd and the administrator group), their
//! photos (AccountsService's icons, or `~/.face`), their fingerprints (fprintd) and Tern's own
//! account settings in `~/.config/tern/account.toml`.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The lock screen also unlocks with an enrolled fingerprint.
    pub fingerprint_unlock: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { fingerprint_unlock: true }
    }
}

pub fn path() -> PathBuf {
    crate::config_dir().join("account.toml")
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(path()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::create_dir_all(crate::config_dir())?;
        std::fs::write(path(), format!("# Tern Settings' Users page.\n{text}"))
    }
}

/// A person who can log in.
#[derive(Debug, Clone, PartialEq)]
pub struct User {
    pub name: String,
    pub uid: u32,
    /// From the GECOS field (before the first comma); may be empty.
    pub full_name: String,
    pub home: PathBuf,
    pub admin: bool,
}

impl User {
    /// The full name, else the login name.
    pub fn display(&self) -> &str {
        if self.full_name.is_empty() { &self.name } else { &self.full_name }
    }

    /// One or two letters for a photo-less avatar.
    pub fn initials(&self) -> String {
        let s: String = self.display().split_whitespace().filter_map(|w| w.chars().next()).take(2).collect();
        s.to_uppercase()
    }

    /// Their photo, if one can be read: AccountsService's, else `~/.face`.
    pub fn avatar(&self) -> Option<PathBuf> {
        let accounts = Path::new("/var/lib/AccountsService/icons").join(&self.name);
        [accounts, self.home.join(".face")].into_iter().find(|p| std::fs::File::open(p).is_ok())
    }
}

/// The group whose members are administrators (may use sudo): `wheel`, or `sudo` on Debian.
pub fn admin_group() -> &'static str {
    let groups = std::fs::read_to_string("/etc/group").unwrap_or_default();
    if groups.lines().any(|l| l.starts_with("wheel:")) { "wheel" } else { "sudo" }
}

/// People, not system accounts: UIDs 1000–59999 with a login shell.
pub fn users() -> Vec<User> {
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let groups = std::fs::read_to_string("/etc/group").unwrap_or_default();
    let admins: Vec<String> = groups
        .lines()
        .find(|l| l.starts_with(&format!("{}:", admin_group())))
        .and_then(|l| l.rsplit(':').next())
        .map(|m| m.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect())
        .unwrap_or_default();
    parse_passwd(&passwd, &admins)
}

pub fn parse_passwd(passwd: &str, admins: &[String]) -> Vec<User> {
    let mut out: Vec<User> = passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            if f.len() < 7 {
                return None;
            }
            let uid: u32 = f[2].parse().ok()?;
            let shell = f[6];
            if !(1000..60000).contains(&uid) || shell.ends_with("nologin") || shell.ends_with("/false") {
                return None;
            }
            Some(User {
                name: f[0].to_string(),
                uid,
                full_name: f[4].split(',').next().unwrap_or("").to_string(),
                home: PathBuf::from(f[5]),
                admin: admins.iter().any(|a| a == f[0]),
            })
        })
        .collect();
    out.sort_by_key(|u| u.uid);
    out
}

/// Whoever is running this.
pub fn me() -> Option<User> {
    let name = std::env::var("USER").ok()?;
    users().into_iter().find(|u| u.name == name)
}

/// A valid new login name: lower case, starts with a letter or `_`, up to 32.
pub fn valid_name(name: &str) -> bool {
    let mut c = name.chars();
    matches!(c.next(), Some('a'..='z' | '_')) && name.len() <= 32 && c.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-'))
}

/// The fingers fprintd knows (its names, as `fprintd-enroll -f` takes them).
pub const FINGERS: [&str; 10] = [
    "right-index-finger",
    "left-index-finger",
    "right-thumb",
    "left-thumb",
    "right-middle-finger",
    "left-middle-finger",
    "right-ring-finger",
    "left-ring-finger",
    "right-little-finger",
    "left-little-finger",
];

/// "right-index-finger" → "Right index finger".
pub fn finger_name(f: &str) -> String {
    let s = f.replace('-', " ");
    let mut c = s.chars();
    c.next().map(|x| x.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The fingerprint reader and what is enrolled on it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fingerprints {
    /// The reader's name; `None` when there is no reader (or no fprintd).
    pub reader: Option<String>,
    pub enrolled: Vec<String>,
}

/// Ask fprintd (blocking; starts it if needed).
pub fn fingerprints(user: &str) -> Fingerprints {
    match Command::new("fprintd-list").arg(user).output() {
        Ok(o) => parse_fprintd_list(&String::from_utf8_lossy(&o.stdout)),
        Err(_) => Fingerprints::default(),
    }
}

pub fn parse_fprintd_list(out: &str) -> Fingerprints {
    let mut f = Fingerprints::default();
    for l in out.lines() {
        let l = l.trim();
        // "Fingerprints for user sam on Example Sensor (press):"
        if let Some(rest) = l.strip_prefix("Fingerprints for user ") {
            f.reader = rest.split_once(" on ").map(|(_, r)| r.trim_end_matches(':').to_string());
        } else if l.starts_with("User ") && l.contains("has no fingers enrolled for ") {
            // "User x has no fingers enrolled for Example Sensor."
            f.reader = l.split_once("enrolled for ").map(|(_, r)| r.trim_end_matches('.').to_string());
        } else if let Some(rest) = l.strip_prefix("- #") {
            if let Some((_, name)) = rest.split_once(": ") {
                f.enrolled.push(name.to_string());
            }
        }
    }
    f
}

/// Make a square photo (up to 256 px) from any image, for AccountsService and `~/.face`.
pub fn square_photo(src: &Path, dest: &Path) -> Result<(), String> {
    let img = image::ImageReader::open(src).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?;
    let side = img.width().min(img.height());
    let img = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    let img = if side > 256 { img.resize_exact(256, 256, image::imageops::FilterType::Lanczos3) } else { img };
    img.to_rgb8().save_with_format(dest, image::ImageFormat::Png).map_err(|e| e.to_string())
}

/// Call a method on our own AccountsService user (allowed without a password for your own
/// name and photo).
fn accounts_call(uid: u32, method: &str, arg: &str) -> Result<(), String> {
    let path = format!("/org/freedesktop/Accounts/User{uid}");
    let o = Command::new("busctl")
        .args(["call", "org.freedesktop.Accounts", &path, "org.freedesktop.Accounts.User", method, "s", arg])
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

/// Set your photo from an image file: `~/.face` and AccountsService (which login screens use).
/// `None` removes it.
pub fn set_my_photo(me: &User, src: Option<&Path>) -> Result<(), String> {
    let face = me.home.join(".face");
    match src {
        Some(src) => {
            square_photo(src, &face)?;
            accounts_call(me.uid, "SetIconFile", &face.to_string_lossy()).map_err(|e| format!("Saved as ~/.face, but AccountsService said: {e}"))
        }
        None => {
            let _ = std::fs::remove_file(&face);
            accounts_call(me.uid, "SetIconFile", "")
        }
    }
}

/// Set your full name (AccountsService, which writes /etc/passwd).
pub fn set_my_name(me: &User, name: &str) -> Result<(), String> {
    accounts_call(me.uid, "SetRealName", name.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_users_and_fingers() {
        let passwd = "root:x:0:0::/root:/usr/bin/bash\nnobody:x:65534:65534:Kernel Overflow User:/:/usr/bin/nologin\nsam:x:1000:1000:Sam Rivers,,,:/home/sam:/usr/bin/bash\nguest:x:1001:1001::/home/guest:/bin/bash\nsvc:x:1002:1002::/:/usr/bin/nologin\n";
        let u = parse_passwd(passwd, &["sam".into()]);
        assert_eq!(u.len(), 2);
        assert_eq!(u[0].full_name, "Sam Rivers");
        assert!(u[0].admin && !u[1].admin);
        assert_eq!(u[0].initials(), "SR");
        assert_eq!(u[1].display(), "guest");
        assert!(valid_name("guest2") && !valid_name("Guest") && !valid_name("2x") && !valid_name("a b"));
        let f = parse_fprintd_list(
            "found 1 devices\nDevice at /net/reactivated/Fprint/Device/0\nUsing device /net/reactivated/Fprint/Device/0\nFingerprints for user sam on Example Sensor (press):\n - #0: right-index-finger\n",
        );
        assert_eq!(f.reader.as_deref(), Some("Example Sensor (press)"));
        assert_eq!(f.enrolled, ["right-index-finger"]);
        let none = parse_fprintd_list("found 1 devices\nUser guest has no fingers enrolled for Example Sensor.\n");
        assert_eq!(none.reader.as_deref(), Some("Example Sensor"));
        assert!(none.enrolled.is_empty());
        assert_eq!(finger_name("left-thumb"), "Left thumb");
    }
}

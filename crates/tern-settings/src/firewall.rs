//! The firewall, when one is installed: firewalld (asked over D-Bus by `firewall-cmd`, which asks
//! polkit, so Tern's password prompt appears) or ufw (which only root can run, through pkexec).

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub enum Firewall {
    /// None installed: the command that would install firewalld here, if we know it.
    None(Option<&'static str>),
    Firewalld(Firewalld),
    Ufw(Ufw),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Firewalld {
    pub running: bool,
    pub at_boot: bool,
    /// The default zone, and every zone.
    pub zone: String,
    pub zones: Vec<String>,
    /// What the zone lets in.
    pub services: Vec<String>,
    pub ports: Vec<String>,
    /// Every service firewalld knows by name.
    pub known: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ufw {
    pub active: bool,
    /// "DROP", "REJECT" or "ACCEPT".
    pub incoming: String,
}

/// A command on the PATH (or in the sbin folders, which aren't always on it).
fn which(cmd: &str) -> Option<PathBuf> {
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(':').chain(["/usr/sbin", "/sbin", "/usr/bin"]).map(|d| Path::new(d).join(cmd)).find(|p| p.is_file())
}

fn out(cmd: &Path, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd).args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn words(s: Option<String>) -> Vec<String> {
    s.unwrap_or_default().split_whitespace().map(str::to_string).collect()
}

/// What's installed and how it's set (blocking: firewall-cmd takes a moment).
pub fn read() -> Firewall {
    if let Some(fc) = which("firewall-cmd") {
        // Not `firewall-cmd --state`: it reads a firewalld property, which firewalld guards with
        // its admin permission, so on systems using its "server" policy (Arch does) it asks
        // for a password. Reading must never ask; only changes do.
        let running = Command::new("systemctl").args(["is-active", "--quiet", "firewalld.service"]).status().is_ok_and(|s| s.success());
        let at_boot = Command::new("systemctl").args(["is-enabled", "--quiet", "firewalld.service"]).status().is_ok_and(|s| s.success());
        let mut f = Firewalld { running, at_boot, ..Default::default() };
        if running {
            // These three need only firewalld's "info" permission, which never asks.
            f.zone = out(&fc, &["--get-default-zone"]).unwrap_or_default();
            f.zones = words(out(&fc, &["--get-zones"]));
            f.known = words(out(&fc, &["--get-services"]));
            // What the zone lets in comes from its file rather than firewall-cmd: under the
            // "server" policy reading a zone's services or ports over D-Bus needs an admin
            // password too. Tern makes each change both now and permanent, so the file matches.
            (f.services, f.ports) = zone_allows(&f.zone);
        }
        return Firewall::Firewalld(f);
    }
    if which("ufw").is_some() {
        return Firewall::Ufw(Ufw {
            active: setting(&std::fs::read_to_string("/etc/ufw/ufw.conf").unwrap_or_default(), "ENABLED").is_some_and(|v| v.eq_ignore_ascii_case("yes")),
            incoming: setting(&std::fs::read_to_string("/etc/default/ufw").unwrap_or_default(), "DEFAULT_INPUT_POLICY").unwrap_or_else(|| "DROP".into()),
        });
    }
    Firewall::None(install_command())
}

/// The services and ports a zone lets in, from its file: yours in /etc/firewalld, else firewalld's.
fn zone_allows(zone: &str) -> (Vec<String>, Vec<String>) {
    if zone.is_empty() || zone.contains('/') {
        return Default::default();
    }
    ["/etc/firewalld/zones", "/usr/lib/firewalld/zones"]
        .iter()
        .find_map(|d| std::fs::read_to_string(Path::new(d).join(format!("{zone}.xml"))).ok())
        .map(|xml| parse_zone(&xml))
        .unwrap_or_default()
}

/// `<service name="ssh"/>` and `<port port="8080" protocol="tcp"/>` in a zone file (not those in a
/// `<rule>`, which let them in only from somewhere in particular).
fn parse_zone(xml: &str) -> (Vec<String>, Vec<String>) {
    let attr = |tag: &str, name: &str| -> Option<String> {
        let start = tag.find(&format!("{name}="))? + name.len() + 1;
        let q = tag[start..].chars().next()?;
        let rest = &tag[start + 1..];
        Some(rest[..rest.find(q)?].to_string())
    };
    let (mut services, mut ports) = (Vec::new(), Vec::new());
    let mut in_rule = false;
    for tag in xml.split('<').skip(1).map(|t| t.split('>').next().unwrap_or_default()) {
        if tag == "rule" || tag.starts_with("rule ") {
            in_rule = !tag.ends_with('/');
        } else if tag == "/rule" {
            in_rule = false;
        } else if in_rule {
            continue;
        } else if let Some(t) = tag.strip_prefix("service ") {
            services.extend(attr(t, "name"));
        } else if let Some(t) = tag.strip_prefix("port ") {
            if let (Some(port), Some(proto)) = (attr(t, "port"), attr(t, "protocol")) {
                ports.push(format!("{port}/{proto}"));
            }
        }
    }
    (services, ports)
}

/// `KEY=value` (or `KEY="value"`) in a shell-style settings file.
fn setting(text: &str, key: &str) -> Option<String> {
    text.lines().filter(|l| !l.trim_start().starts_with('#')).find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
    })
}

/// Installing firewalld with this system's package manager, and starting it.
fn install_command() -> Option<&'static str> {
    let pm = [
        ("pacman", "sudo pacman -S --needed firewalld"),
        ("apt-get", "sudo apt-get install firewalld"),
        ("dnf", "sudo dnf install firewalld"),
        ("zypper", "sudo zypper install firewalld"),
    ];
    pm.iter().find(|(c, _)| which(c).is_some()).map(|(_, i)| *i)
}

/// The script that installs firewalld (in a terminal: it needs your password).
pub fn install_script() -> Option<String> {
    install_command().map(|i| format!("{i} && sudo systemctl enable --now firewalld.service && echo && echo 'The firewall is on.'"))
}

/// Run a command; its error output when it fails.
pub async fn run(cmd: Vec<String>) -> Result<(), String> {
    let (prog, args) = cmd.split_first().ok_or("nothing to run")?;
    let o = tokio::process::Command::new(prog).args(args).output().await.map_err(|e| format!("{prog}: {e}"))?;
    if o.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
    // pkexec: 126 is "not authorized" (dismissed), 127 "couldn't ask"
    Err(match o.status.code() {
        Some(126) if prog == "pkexec" => "Cancelled".into(),
        _ if err.contains("NotAuthorized") || err.contains("Not authorized") => "Not allowed: the password prompt was cancelled".into(),
        _ if err.is_empty() => format!("{prog} failed"),
        _ => err.lines().last().unwrap_or_default().to_string(),
    })
}

fn v(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

/// Commands for a change, run one after another.
pub fn firewalld_power(on: bool) -> Vec<Vec<String>> {
    vec![v(&["systemctl", if on { "enable" } else { "disable" }, "--now", "firewalld.service"])]
}

pub fn firewalld_zone(zone: &str) -> Vec<Vec<String>> {
    vec![v(&["firewall-cmd", &format!("--set-default-zone={zone}")])]
}

/// Let a service ("ssh") or a port ("8080/tcp") in, or stop letting it in: now and from now on.
pub fn firewalld_allow(zone: &str, what: &str, allow: bool) -> Vec<Vec<String>> {
    let kind = if what.contains('/') { "port" } else { "service" };
    let flag = format!("--{}-{kind}={what}", if allow { "add" } else { "remove" });
    let z = format!("--zone={zone}");
    vec![v(&["firewall-cmd", &z, &flag]), v(&["firewall-cmd", "--permanent", &z, &flag])]
}

pub fn ufw_power(on: bool) -> Vec<Vec<String>> {
    if on {
        vec![v(&["pkexec", "ufw", "--force", "enable"]), v(&["systemctl", "enable", "ufw.service"])]
    } else {
        vec![v(&["pkexec", "ufw", "disable"])]
    }
}

pub fn ufw_incoming(block: bool) -> Vec<Vec<String>> {
    vec![v(&["pkexec", "ufw", "default", if block { "deny" } else { "allow" }, "incoming"])]
}

pub fn ufw_allow(rule: &str) -> Vec<Vec<String>> {
    let mut c = v(&["pkexec", "ufw", "allow"]);
    c.extend(rule.split_whitespace().map(str::to_string));
    vec![c]
}

pub fn ufw_delete(n: usize) -> Vec<Vec<String>> {
    vec![v(&["pkexec", "ufw", "--force", "delete", &n.to_string()])]
}

/// ufw's rules, numbered as `ufw delete` wants them (needs root, so it asks).
pub async fn ufw_rules() -> Result<Vec<(usize, String)>, String> {
    let o = tokio::process::Command::new("pkexec").args(["ufw", "status", "numbered"]).output().await.map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err("Cancelled".into());
    }
    Ok(parse_numbered(&String::from_utf8_lossy(&o.stdout)))
}

/// `[ 1] 22/tcp   ALLOW IN   Anywhere` → (1, "22/tcp  ALLOW IN  Anywhere").
fn parse_numbered(text: &str) -> Vec<(usize, String)> {
    text.lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix('[')?;
            let (n, rule) = rest.split_once(']')?;
            Some((n.trim().parse().ok()?, rule.split_whitespace().collect::<Vec<_>>().join(" ")))
        })
        .collect()
}

/// A port, port range or service name to let in: `8080`, `8080/tcp`, `6000:6007/udp`, `ssh`.
pub fn valid_rule(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty() && s.len() < 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || "/:-_.".contains(c))
}

/// What a firewalld zone does, in words.
pub fn zone_about(zone: &str) -> &'static str {
    match zone {
        "public" => "Public: only what's listed below gets in (for networks you don't trust)",
        "home" => "Home: other computers on the network are mostly trusted",
        "work" => "Work: other computers on the network are mostly trusted",
        "internal" => "Internal: for networks you control",
        "external" | "dmz" => "For routers and servers",
        "trusted" => "Trusted: everything gets in (no protection)",
        "block" => "Block: nothing gets in; others are told no",
        "drop" => "Drop: nothing gets in, and nothing answers (stealth)",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_file() {
        let xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<zone>\n  <short>Public</short>\n  <description>Only selected <b>incoming</b>.</description>\n  <service name=\"ssh\"/>\n  <service name='dhcpv6-client'/>\n  <port port=\"8080\" protocol=\"tcp\"/>\n  <port protocol=\"udp\" port=\"5000-5010\"/>\n  <rule><source address=\"10.0.0.0/8\"/><service name=\"http\"/><accept/></rule>\n  <forward/>\n</zone>\n";
        let (services, ports) = parse_zone(xml);
        assert_eq!(services, ["ssh", "dhcpv6-client"]);
        assert_eq!(ports, ["8080/tcp", "5000-5010/udp"]);
    }

    #[test]
    fn ufw_text() {
        let s = "Status: active\n\n     To                         Action      From\n     --                         ------      ----\n[ 1] 22/tcp                     ALLOW IN    Anywhere\n[10] 8080 (v6)                  ALLOW IN    Anywhere (v6)\n";
        let r = parse_numbered(s);
        assert_eq!(r, [(1, "22/tcp ALLOW IN Anywhere".to_string()), (10, "8080 (v6) ALLOW IN Anywhere (v6)".to_string())]);
        assert_eq!(setting("# x\nENABLED=yes\n", "ENABLED").as_deref(), Some("yes"));
        assert_eq!(setting("DEFAULT_INPUT_POLICY=\"DROP\"\n", "DEFAULT_INPUT_POLICY").as_deref(), Some("DROP"));
    }

    #[test]
    fn rules_and_commands() {
        assert!(valid_rule("8080/tcp") && valid_rule("ssh") && valid_rule("6000:6007/udp"));
        assert!(!valid_rule("") && !valid_rule("22; rm -rf") && !valid_rule("$(x)"));
        let c = firewalld_allow("public", "8080/tcp", true);
        assert_eq!(c[0], ["firewall-cmd", "--zone=public", "--add-port=8080/tcp"]);
        assert_eq!(c[1][1], "--permanent");
        assert_eq!(firewalld_allow("home", "ssh", false)[0][2], "--remove-service=ssh");
    }
}

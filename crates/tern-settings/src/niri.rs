//! The Tern session's niri config, as Tern Settings changes it.
//!
//! `tern update` writes `~/.config/tern/niri.kdl`: your niri config, then
//! `include optional=true "appearance.kdl"`, `settings.kdl` and `binds.kdl`. Later files win in niri,
//! so the Windows page writes its choices and app rules to `appearance.kdl`, and the Shortcuts page writes
//! `binds.kdl` from Tern's default bindings (`binds.default.kdl`) with your changes applied.
//! Every write is checked with `niri validate` and undone if niri would refuse it.

use std::path::{Path, PathBuf};

pub fn dir() -> PathBuf {
    tern_common::config_dir()
}

/// The config the Tern session runs, or your niri config before `tern update` has made one.
pub fn root() -> PathBuf {
    let tern = dir().join("niri.kdl");
    if tern.exists() {
        tern
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| tern_common::home().join(".config")).join("niri/config.kdl")
    }
}

/// Does the Tern session's niri config include the Windows page's file?
pub fn includes_appearance() -> bool {
    std::fs::read_to_string(dir().join("niri.kdl")).is_ok_and(|t| t.contains("\"appearance.kdl\""))
}

/// Is this the Tern session (niri started by tern.service)?
pub fn in_tern_session() -> bool {
    std::process::Command::new("systemctl").args(["--user", "-q", "is-active", "tern.service"]).status().is_ok_and(|s| s.success())
}

/// Write the files, check the whole config with niri, and put the old files back if niri refuses it.
/// In the Tern session niri is told to reload, so the change shows straight away.
pub fn commit(files: &[(PathBuf, String)]) -> Result<(), String> {
    let old: Vec<Option<String>> = files.iter().map(|(p, _)| std::fs::read_to_string(p).ok()).collect();
    let restore = || {
        for ((p, _), o) in files.iter().zip(&old) {
            let _ = match o {
                Some(t) => std::fs::write(p, t),
                None => std::fs::remove_file(p),
            };
        }
    };
    for (p, text) in files {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(p, text) {
            restore();
            return Err(format!("Couldn't write {}: {e}", p.display()));
        }
    }
    let tern = dir().join("niri.kdl");
    if tern.exists() {
        if let Err(e) = validate(&tern) {
            restore();
            return Err(e);
        }
    }
    if in_tern_session() {
        let _ = std::process::Command::new("niri")
            .args(["msg", "action", "load-config-file"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    Ok(())
}

/// Can this niri bind a key on release (`Mod { release { … } }`)? Needed to bind a tap of Super.
pub fn release_binds() -> bool {
    static ONCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ONCE.get_or_init(|| {
        let p = std::env::temp_dir().join(format!("tern-release-bind-{}.kdl", std::process::id()));
        if std::fs::write(&p, "binds {\n    Mod { release { spawn \"true\"; } }\n}\n").is_err() {
            return false;
        }
        let ok = std::process::Command::new("niri").arg("validate").arg("-c").arg(&p).output().is_ok_and(|o| o.status.success());
        let _ = std::fs::remove_file(&p);
        ok
    })
}

/// `niri validate`, with niri's complaint as the error.
fn validate(path: &Path) -> Result<(), String> {
    let out = match std::process::Command::new("niri").arg("validate").arg("-c").arg(path).output() {
        Ok(o) => o,
        // without niri there is nothing to check against
        Err(_) => return Ok(()),
    };
    if out.status.success() {
        return Ok(());
    }
    let msg = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = msg.lines().map(str::trim).filter(|l| !l.is_empty() && !l.contains(" DEBUG ") && !l.contains(" INFO ")).collect();
    Err(format!("niri refused the change, so it was undone: {}", lines.iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join(" ")))
}

/// A KDL string, quoted.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One KDL node, enough of it to read niri's settings.
#[derive(Debug, Clone, Default)]
pub struct Node {
    pub name: String,
    pub args: Vec<String>,
    pub props: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn prop(&self, k: &str) -> Option<&str> {
        self.props.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
    pub fn arg(&self) -> Option<&str> {
        self.args.first().map(String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    Str(String),
    Open,
    Close,
    End,
    SlashDash,
}

fn tokens(src: &str) -> Vec<Tok> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        match ch {
            '\n' | ';' => {
                out.push(Tok::End);
                i += 1;
            }
            '{' => {
                out.push(Tok::Open);
                i += 1;
            }
            '}' => {
                out.push(Tok::Close);
                i += 1;
            }
            '\\' => {
                // line continuation: skip to the end of the line
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
                i += 1;
            }
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                let mut depth = 0;
                while i < c.len() {
                    if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                        depth += 1;
                        i += 2;
                    } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
            }
            '/' if c.get(i + 1) == Some(&'-') => {
                out.push(Tok::SlashDash);
                i += 2;
            }
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < c.len() && c[i] != '"' {
                    if c[i] == '\\' && i + 1 < c.len() {
                        i += 1;
                        s.push(match c[i] {
                            'n' => '\n',
                            't' => '\t',
                            o => o,
                        });
                    } else {
                        s.push(c[i]);
                    }
                    i += 1;
                }
                i += 1;
                out.push(Tok::Str(s));
            }
            c0 if c0.is_whitespace() => i += 1,
            _ => {
                let start = i;
                while i < c.len() && !c[i].is_whitespace() && !matches!(c[i], '{' | '}' | ';' | '"') {
                    i += 1;
                }
                let w: String = c[start..i].iter().collect();
                // a raw string, r"…" or r#"…"#, alone or after `key=`
                let (head, tail) = match w.rfind('=') {
                    Some(p) => (&w[..=p], &w[p + 1..]),
                    None => ("", w.as_str()),
                };
                if c.get(i) == Some(&'"') && tail.starts_with('r') && tail[1..].chars().all(|x| x == '#') {
                    let close: Vec<char> = std::iter::once('"').chain(std::iter::repeat_n('#', tail.len() - 1)).collect();
                    i += 1;
                    let body = i;
                    while i < c.len() && !c[i..].starts_with(&close) {
                        i += 1;
                    }
                    if !head.is_empty() {
                        out.push(Tok::Word(head.to_string()));
                    }
                    out.push(Tok::Str(c[body..i.min(c.len())].iter().collect()));
                    i += close.len();
                } else {
                    out.push(Tok::Word(w));
                }
            }
        }
    }
    out
}

/// Parse KDL into nodes. Lenient: it only has to read configs niri already accepts.
pub fn parse(src: &str) -> Vec<Node> {
    let toks = tokens(src);
    let mut pos = 0;
    nodes(&toks, &mut pos)
}

fn nodes(t: &[Tok], pos: &mut usize) -> Vec<Node> {
    let mut out = Vec::new();
    let mut drop_next = false;
    while *pos < t.len() {
        match &t[*pos] {
            Tok::End => *pos += 1,
            Tok::Close => {
                *pos += 1;
                return out;
            }
            Tok::SlashDash => {
                drop_next = true;
                *pos += 1;
            }
            Tok::Open => {
                // a block with no node: read and drop it
                *pos += 1;
                nodes(t, pos);
            }
            Tok::Word(_) | Tok::Str(_) => {
                let n = node(t, pos);
                if !std::mem::take(&mut drop_next) {
                    out.push(n);
                }
            }
        }
    }
    out
}

fn node(t: &[Tok], pos: &mut usize) -> Node {
    let mut n = Node::default();
    n.name = match &t[*pos] {
        Tok::Word(w) | Tok::Str(w) => w.clone(),
        _ => String::new(),
    };
    *pos += 1;
    let mut drop_next = false;
    while *pos < t.len() {
        match &t[*pos] {
            Tok::End => {
                *pos += 1;
                break;
            }
            Tok::Close => break,
            Tok::SlashDash => {
                drop_next = true;
                *pos += 1;
            }
            Tok::Open => {
                *pos += 1;
                let kids = nodes(t, pos);
                if !std::mem::take(&mut drop_next) {
                    n.children.extend(kids);
                }
            }
            Tok::Str(s) => {
                if !std::mem::take(&mut drop_next) {
                    n.args.push(s.clone());
                }
                *pos += 1;
            }
            Tok::Word(w) => {
                *pos += 1;
                let keep = !std::mem::take(&mut drop_next);
                if let Some(k) = w.strip_suffix('=') {
                    // key="value"
                    if let Some(Tok::Str(v)) = t.get(*pos) {
                        *pos += 1;
                        if keep {
                            n.props.push((k.to_string(), v.clone()));
                        }
                    }
                } else if let Some((k, v)) = w.split_once('=') {
                    if keep {
                        n.props.push((k.to_string(), v.trim_start_matches('#').to_string()));
                    }
                } else if keep {
                    n.args.push(w.trim_start_matches('#').to_string());
                }
            }
        }
    }
    n
}

/// Every top-level node of a config, with `include`s read in place (as niri does).
pub fn load_tree(path: &Path) -> Vec<Node> {
    load_tree_sourced(path).into_iter().map(|(n, _)| n).collect()
}

/// `load_tree`, with the file each node came from.
pub fn load_tree_sourced(path: &Path) -> Vec<(Node, PathBuf)> {
    let mut out = Vec::new();
    load_into(path, &mut out, 0);
    out
}

fn load_into(path: &Path, out: &mut Vec<(Node, PathBuf)>, depth: u32) {
    if depth > 8 {
        return;
    }
    let Ok(src) = std::fs::read_to_string(path) else { return };
    for n in parse(&src) {
        if n.name == "include" {
            if let Some(p) = n.arg() {
                let p = if let Some(rest) = p.strip_prefix("~/") { tern_common::home().join(rest) } else { PathBuf::from(p) };
                let p = if p.is_absolute() { p } else { path.parent().unwrap_or(Path::new(".")).join(p) };
                load_into(&p, out, depth + 1);
            }
        } else {
            out.push((n, path.to_path_buf()));
        }
    }
}

/// An `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa` colour, as red, green, blue and alpha.
pub fn parse_rgba(s: &str) -> Option<[u8; 4]> {
    let h = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let d = |i: usize, n: usize| u8::from_str_radix(&h[i..i + n], 16).ok();
    match h.len() {
        3 | 4 => {
            let mut v = [0, 0, 0, 255];
            for (k, slot) in v.iter_mut().enumerate().take(h.len()) {
                *slot = d(k, 1)? * 17;
            }
            Some(v)
        }
        6 | 8 => {
            let mut v = [0, 0, 0, 255];
            for (k, slot) in v.iter_mut().enumerate().take(h.len() / 2) {
                *slot = d(k * 2, 2)?;
            }
            Some(v)
        }
        _ => None,
    }
}

/// `#rrggbb`, or `#rrggbbaa` when not opaque.
pub fn hex_rgba(v: [u8; 4]) -> String {
    if v[3] == 255 { format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2]) } else { format!("#{:02x}{:02x}{:02x}{:02x}", v[0], v[1], v[2], v[3]) }
}

/// Regenerate the Tern session's niri files from Tern Settings' saved choices
/// (`tern-settings --apply-niri`, run by `tern update`). Not validated: `tern update` checks the result.
pub fn apply_saved() -> Result<(), String> {
    let mut files = Vec::new();
    let look = crate::look::Look::saved();
    let rules = crate::rules::load();
    if look.is_some() || !rules.is_empty() || !crate::look::kdl_path().exists() {
        files.push((crate::look::kdl_path(), crate::look::appearance_kdl(look.as_ref(), &rules)));
    }
    let o = crate::keys::Overrides::load();
    files.push((crate::keys::kdl_path(), crate::keys::binds_kdl(&o)));
    for (p, t) in files {
        std::fs::write(&p, t).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_niri_kdl() {
        let n = parse(
            "layout {\n  gaps 4\n  border { width 2; active-color \"#8bd0ef\"; }\n  /-focus-ring { off; }\n  shadow {\n    offset x=0 y=5 // down\n  }\n}\ninclude optional=true \"a.kdl\"\n/* gone */ binds { Mod+T hotkey-overlay-title=\"Term\" { spawn \"foot\"; } }\n",
        );
        assert_eq!(n.len(), 3);
        assert_eq!(n[0].children.len(), 3);
        assert_eq!(n[0].children[0].arg(), Some("4"));
        assert_eq!(n[0].children[1].children[1].arg(), Some("#8bd0ef"));
        assert_eq!(n[0].children[2].children[0].prop("y"), Some("5"));
        assert_eq!(n[1].prop("optional"), Some("true"));
        assert_eq!(n[1].arg(), Some("a.kdl"));
        assert_eq!(n[2].children[0].prop("hotkey-overlay-title"), Some("Term"));
        assert_eq!(n[2].children[0].children[0].args, ["foot"]);
    }

    #[test]
    fn raw_strings() {
        let n = parse("window-rule {\n  match app-id=r#\"^org\\.wez\"x$\"# title=r\"a\\b\"\n  opacity 0.9\n}\n");
        let m = &n[0].children[0];
        assert_eq!(m.prop("app-id"), Some(r#"^org\.wez"x$"#));
        assert_eq!(m.prop("title"), Some(r"a\b"));
        assert_eq!(n[0].children[1].arg(), Some("0.9"));
    }

    #[test]
    fn colours() {
        assert_eq!(parse_rgba("#0007"), Some([0, 0, 0, 0x77]));
        assert_eq!(parse_rgba("#8bd0ef"), Some([0x8b, 0xd0, 0xef, 255]));
        assert_eq!(parse_rgba("#00000070"), Some([0, 0, 0, 0x70]));
        assert_eq!(parse_rgba("transparent"), None);
        assert_eq!(hex_rgba([0, 0, 0, 0x70]), "#00000070");
        assert_eq!(hex_rgba([1, 2, 3, 255]), "#010203");
        assert_eq!(quote("a\"b\\c"), r#""a\"b\\c""#);
    }
}

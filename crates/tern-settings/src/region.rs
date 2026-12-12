//! The Language & region page: the language apps use, and the formats for dates, times,
//! numbers, money and measurement. Yours are kept in ~/.config/locale.conf (no password needed;
//! tern-session reads it when you log in); the system's, for the login screen and new users, are
//! set with `localectl`. A language must be generated before it can be used: adding one turns it
//! on in /etc/locale.gen and runs `locale-gen` (through pkexec).

use iced::widget::{column, row, text, text_input};
use iced::{Alignment, Length, Task};

use crate::Message;
use crate::ui::{self, El};

/// The variables Formats sets (as GNOME does); Language sets LANG.
const FORMAT_VARS: [&str; 8] = ["LC_NUMERIC", "LC_TIME", "LC_MONETARY", "LC_PAPER", "LC_MEASUREMENT", "LC_ADDRESS", "LC_TELEPHONE", "LC_NAME"];

/// A locale, by its code ("en_AU.UTF-8") and a name to show ("Australian English (Australia)").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loc {
    pub code: String,
    pub name: String,
}

impl std::fmt::Display for Loc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// How dates and numbers look in a locale.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sample {
    pub date: String,
    pub time: String,
    pub number: String,
    pub currency: String,
    pub metric: bool,
    pub a4: bool,
}

/// What's set, and what can be.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// Generated locales, ready to use.
    pub installed: Vec<Loc>,
    /// Every UTF-8 locale glibc knows, for adding.
    pub supported: Vec<Loc>,
    /// Yours (from ~/.config/locale.conf, else the system's).
    pub lang: String,
    pub formats: String,
    /// Whether ~/.config/locale.conf exists (else you follow the system's).
    pub own: bool,
    /// The system's (/etc/locale.conf).
    pub sys_lang: String,
    pub sys_formats: String,
    /// What this session started with.
    pub running_lang: String,
    pub running_formats: String,
}

pub struct Region {
    now: Option<Snapshot>,
    sample: Option<Sample>,
    search: String,
    busy: Option<String>,
    status: Option<Result<String, String>>,
    /// The log out button pressed once: ask again.
    confirm_logout: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(Box<Snapshot>),
    Sampled(Option<Sample>),
    Language(Loc),
    Formats(Loc),
    Search(String),
    Add(String),
    ForEveryone,
    Done(Result<String, String>),
    Logout,
    Reset,
}

fn m(x: Msg) -> Message {
    Message::Region(x)
}

impl Region {
    pub fn new() -> Region {
        Region { now: None, sample: None, search: String::new(), busy: None, status: None, confirm_logout: false }
    }

    pub fn opened(&mut self) -> Task<Message> {
        self.confirm_logout = false;
        Task::perform(async { tokio::task::spawn_blocking(read).await.unwrap_or_default() }, |s| m(Msg::Loaded(Box::new(s))))
    }

    /// For the drawing: the language's name and today's date in your formats.
    pub fn summary(&self) -> (String, String) {
        let Some(s) = &self.now else { return (String::new(), String::new()) };
        (name_of(&s.installed, &s.lang), self.sample.as_ref().map(|x| x.date.clone()).unwrap_or_default())
    }

    fn sample(&self) -> Task<Message> {
        let Some(s) = &self.now else { return Task::none() };
        let code = s.formats.clone();
        Task::perform(async move { tokio::task::spawn_blocking(move || sample(&code)).await.ok().flatten() }, |x| m(Msg::Sampled(x)))
    }

    pub fn update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Loaded(s) => {
                self.now = Some(*s);
                return self.sample();
            }
            Msg::Sampled(x) => self.sample = x,
            Msg::Language(l) => {
                let Some(s) = &mut self.now else { return Task::none() };
                // formats that followed the language keep following it
                if s.formats == s.lang {
                    s.formats = l.code.clone();
                }
                s.lang = l.code;
                return self.save();
            }
            Msg::Formats(l) => {
                let Some(s) = &mut self.now else { return Task::none() };
                s.formats = l.code;
                return self.save();
            }
            Msg::Search(q) => self.search = q,
            Msg::Add(code) => {
                if !safe(&code) {
                    return Task::none();
                }
                let pat = code.replace('.', "\\.");
                let script = format!(
                    "sed -i -E 's/^#[[:space:]]*({pat} UTF-8)[[:space:]]*$/\\1/' /etc/locale.gen && \
                     (grep -qE '^{pat} UTF-8' /etc/locale.gen || echo '{code} UTF-8' >> /etc/locale.gen) && locale-gen"
                );
                self.search.clear();
                return self.run(&format!("Adding {}", name_of(&self.now.as_ref().map(|s| s.supported.clone()).unwrap_or_default(), &code)), vec!["pkexec".into(), "sh".into(), "-c".into(), script], "Added: you can choose it now");
            }
            Msg::ForEveryone => {
                let Some(s) = &self.now else { return Task::none() };
                let mut cmd = vec!["localectl".to_string(), "set-locale".to_string(), format!("LANG={}", s.lang)];
                if s.formats != s.lang {
                    cmd.extend(FORMAT_VARS.iter().map(|v| format!("{v}={}", s.formats)));
                }
                return self.run("Setting the system's language", cmd, "The login screen and new users will use these");
            }
            Msg::Done(r) => {
                self.busy = None;
                self.status = Some(r);
                return self.opened();
            }
            Msg::Logout => {
                if !self.confirm_logout {
                    self.confirm_logout = true;
                    return Task::none();
                }
                let _ = std::process::Command::new("sh")
                    .args(["-c", "niri msg action quit --skip-confirmation || loginctl terminate-session \"$(loginctl show-user \"$(id -u)\" -p Display --value)\""])
                    .spawn();
            }
            Msg::Reset => {
                let _ = std::fs::remove_file(user_conf());
                self.status = Some(Ok("Back to the system's language and formats".into()));
                return self.opened();
            }
        }
        Task::none()
    }

    /// Write ~/.config/locale.conf: LANG, and the formats when they differ from it.
    fn save(&mut self) -> Task<Message> {
        let Some(s) = &mut self.now else { return Task::none() };
        let mut t = String::from("# Your language and formats, from Tern Settings → Language & region. Read when you log in.\n");
        t += &format!("LANG={}\n", s.lang);
        if s.formats != s.lang {
            for v in FORMAT_VARS {
                t += &format!("{v}={}\n", s.formats);
            }
        }
        let p = user_conf();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        self.status = Some(std::fs::write(&p, t).map(|_| "Saved".to_string()).map_err(|e| format!("Couldn't save {}: {e}", p.display())));
        s.own = true;
        self.sample()
    }

    fn run(&mut self, what: &str, cmd: Vec<String>, said: &str) -> Task<Message> {
        self.busy = Some(format!("{what}…"));
        self.status = None;
        let said = said.to_string();
        Task::perform(async move { crate::firewall::run(cmd).await.map(|_| said) }, |r| m(Msg::Done(r)))
    }

    pub fn view(&self) -> El {
        let Some(s) = &self.now else {
            return text("Reading the languages…").color(ui::dim()).into();
        };
        let busy = self.busy.is_some();
        let find = |code: &str| s.installed.iter().find(|l| l.code == code).cloned();
        let mut page = column![].spacing(12);

        // your language and formats
        let lang_pick = ui::pick(s.installed.clone(), find(&s.lang), |l| m(Msg::Language(l)), 300.0, ui::font());
        let mut format_opts = s.installed.clone();
        let same = Loc { code: s.lang.clone(), name: "Same as language".to_string() };
        format_opts.retain(|l| l.code != s.lang);
        format_opts.insert(0, same.clone());
        let fmt_sel = if s.formats == s.lang { Some(same) } else { find(&s.formats) };
        let fmt_pick = ui::pick(format_opts, fmt_sel, |l| m(Msg::Formats(l)), 300.0, ui::font());
        let mut yours = column![
            ui::row_with("Language", "Menus, messages and spell checking in apps that have it", lang_pick),
            ui::divider(),
            ui::row_with("Formats", "Dates, times, numbers, money, measurement and paper size", fmt_pick),
        ];
        if let Some(x) = &self.sample {
            let line = |k: &str, v: String| -> El {
                row![text(k.to_string()).size(ui::SIZE - 1.0).color(ui::dim()).width(130), text(v).size(ui::SIZE - 1.0).color(ui::text_colour())].spacing(12).into()
            };
            yours = yours.push(ui::divider()).push(
                column![
                    line("Date", x.date.clone()),
                    line("Time", x.time.clone()),
                    line("Numbers", x.number.clone()),
                    line("Money", x.currency.clone()),
                    line("Measurement", if x.metric { "Metric".into() } else { "US (inches, pounds)".into() }),
                    line("Paper", if x.a4 { "A4".into() } else { "Letter".into() }),
                ]
                .spacing(6)
                .padding([10, 0]),
            );
        }
        page = page.push(ui::section("YOURS")).push(ui::card(yours));

        // takes effect at the next login
        let changed = s.lang != s.running_lang || s.formats != s.running_formats;
        if changed {
            let (title, btn) = if self.confirm_logout { ("Log out now? Unsaved work in open apps is lost", "Log out") } else { ("Log out to use these everywhere", "Log out…") };
            page = page.push(ui::card(ui::row_with(title, "Apps that are open keep the language they started with; Tern Settings and new apps pick it up when you log in again", ui::action(btn, Some(m(Msg::Logout))))));
        }

        // the system's
        let sys = if s.sys_formats == s.sys_lang || s.sys_formats.is_empty() {
            name_of(&s.installed, &s.sys_lang)
        } else {
            format!("{}, with {} formats", name_of(&s.installed, &s.sys_lang), name_of(&s.installed, &s.sys_formats))
        };
        let same_as_sys = s.lang == s.sys_lang && (s.formats == s.sys_formats || (s.formats == s.lang && s.sys_formats.is_empty()));
        let mut everyone = column![ui::row_with(
            "For the login screen and new users",
            &if same_as_sys { format!("Now: {sys}, the same as yours") } else { format!("Now: {sys}. Using yours asks for your password") },
            ui::action("Use mine", (!busy && !same_as_sys).then(|| m(Msg::ForEveryone))),
        )];
        if s.own {
            everyone = everyone.push(ui::divider()).push(ui::row_with("Follow the system's", "Forget your own choice and use the system's language and formats", ui::action("Reset", (!busy).then(|| m(Msg::Reset)))));
        }
        page = page.push(ui::section("THIS COMPUTER")).push(ui::card(everyone));

        // more languages
        let q = self.search.trim().to_lowercase();
        let mut add = column![
            text_input("Search languages and countries, like German or Brazil", &self.search).on_input(|v| m(Msg::Search(v))).padding([8, 10]).style(ui::input_style(false)),
        ]
        .spacing(4);
        if !q.is_empty() {
            let hits: Vec<&Loc> = s
                .supported
                .iter()
                .filter(|l| !s.installed.iter().any(|i| i.code == l.code))
                .filter(|l| l.name.to_lowercase().contains(&q) || l.code.to_lowercase().starts_with(&q))
                .take(8)
                .collect();
            if hits.is_empty() {
                add = add.push(text("None found that aren't added already").size(ui::SIZE - 1.0).color(ui::dim()));
            }
            for l in hits {
                add = add.push(
                    row![
                        column![text(l.name.clone()).color(ui::text_colour()), text(l.code.clone()).font(ui::mono()).size(ui::SIZE - 3.0).color(ui::dim())].spacing(1).width(Length::Fill),
                        ui::action("Add", (!busy).then(|| m(Msg::Add(l.code.clone())))),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .padding([6, 0]),
                );
            }
        }
        page = page.push(ui::section("ADD A LANGUAGE")).push(ui::card(column![
            text(format!("{} ready to choose. Adding one asks for your password and takes a few seconds", count(s.installed.len()))).size(ui::SIZE - 2.0).color(ui::dim()),
            add
        ]
        .spacing(8)
        .padding([12, 0])));

        if let Some(b) = &self.busy {
            page = page.push(text(b.clone()).color(ui::dim()));
        } else if let Some(r) = &self.status {
            page = page.push(match r {
                Ok(t) => text(t.clone()).color(ui::dim()),
                Err(e) => text(e.clone()).color(ui::error()),
            });
        }
        page.into()
    }
}

fn count(n: usize) -> String {
    if n == 1 { "1 language".into() } else { format!("{n} languages") }
}

/// Locale codes go into a root shell command: letters, digits, _ . @ - only.
fn safe(code: &str) -> bool {
    !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric() || "_.@-".contains(c))
}

fn user_conf() -> std::path::PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| tern_common::home().join(".config")).join("locale.conf")
}

fn name_of(list: &[Loc], code: &str) -> String {
    list.iter().find(|l| l.code == code).map(|l| l.name.clone()).unwrap_or_else(|| if code.is_empty() { "Not set".into() } else { code.to_string() })
}

/// "en_AU.UTF-8" and "en_AU.utf8" are the same locale; `locale -a` gives the second.
fn normal(code: &str) -> String {
    code.replace(".utf8", ".UTF-8")
}

/// "ca_ES.UTF-8@valencia" → its file in /usr/share/i18n/locales, "ca_ES@valencia".
fn source_name(code: &str) -> String {
    let (base, modifier) = code.split_once('@').map_or((code, None), |(b, m)| (b, Some(m)));
    let base = base.split('.').next().unwrap_or(base);
    match modifier {
        Some(m) => format!("{base}@{m}"),
        None => base.to_string(),
    }
}

/// A readable name from glibc's locale source: "German (Germany)".
fn describe(code: &str) -> String {
    if code == "C.UTF-8" {
        return "Computer default (C.UTF-8)".into();
    }
    let file = std::fs::read_to_string(format!("/usr/share/i18n/locales/{}", source_name(code))).unwrap_or_default();
    let field = |k: &str| {
        file.lines().find_map(|l| {
            let l = l.trim();
            let rest = l.strip_prefix(k)?;
            rest.starts_with(char::is_whitespace).then(|| rest.trim().trim_matches('"').to_string())
        })
    };
    let modifier = code.split_once('@').map(|(_, m)| format!(", {m}")).unwrap_or_default();
    match (field("language"), field("territory")) {
        (Some(l), Some(t)) if !l.is_empty() && !t.is_empty() => format!("{l} ({t}{modifier})"),
        (Some(l), _) if !l.is_empty() => format!("{l}{modifier}"),
        _ => code.to_string(),
    }
}

/// KEY=value lines.
fn parse_conf(t: &str) -> std::collections::HashMap<String, String> {
    t.lines()
        .filter_map(|l| {
            let (k, v) = l.trim().split_once('=')?;
            (!k.starts_with('#')).then(|| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        })
        .collect()
}

/// LANG and the formats (LC_TIME standing for them all).
fn lang_formats(c: &std::collections::HashMap<String, String>) -> (String, String) {
    let lang = c.get("LANG").cloned().unwrap_or_default();
    let formats = c.get("LC_TIME").cloned().unwrap_or_else(|| lang.clone());
    (normal(&lang), normal(&formats))
}

fn read() -> Snapshot {
    let out = std::process::Command::new("locale").arg("-a").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let mut installed: Vec<Loc> = out
        .lines()
        .map(str::trim)
        .filter(|c| c.contains(".utf8") || c.contains(".UTF-8"))
        .map(|c| {
            let code = normal(c);
            Loc { name: describe(&code), code }
        })
        .collect();
    installed.sort_by(|a, b| a.name.cmp(&b.name));
    installed.dedup_by(|a, b| a.code == b.code);
    let supported_txt = std::fs::read_to_string("/usr/share/i18n/SUPPORTED").unwrap_or_default();
    let mut supported: Vec<Loc> = parse_supported(&supported_txt).into_iter().map(|code| Loc { name: describe(&code), code }).collect();
    supported.sort_by(|a, b| a.name.cmp(&b.name));

    let sys = parse_conf(&std::fs::read_to_string("/etc/locale.conf").unwrap_or_default());
    let (sys_lang, sys_formats) = lang_formats(&sys);
    let mine = std::fs::read_to_string(user_conf()).ok();
    let own = mine.is_some();
    let (lang, formats) = match &mine {
        Some(t) => lang_formats(&parse_conf(t)),
        None => (sys_lang.clone(), sys_formats.clone()),
    };
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let running_lang = normal(&env("LANG").unwrap_or_default());
    let running_formats = normal(&env("LC_TIME").unwrap_or_else(|| running_lang.clone()));
    Snapshot { installed, supported, lang, formats, own, sys_lang, sys_formats, running_lang, running_formats }
}

/// UTF-8 lines of /usr/share/i18n/SUPPORTED: "de_DE.UTF-8 UTF-8".
fn parse_supported(t: &str) -> Vec<String> {
    t.lines().filter_map(|l| l.split_once(' ').filter(|(_, cs)| cs.trim() == "UTF-8").map(|(c, _)| c.to_string())).collect()
}

/// Today's date, a time, a number and the currency, as a locale writes them (only for a
/// generated one: glibc can't format with the others).
fn sample(code: &str) -> Option<Sample> {
    const SCRIPT: &str = "date '+%A, %x'; date '+%X'; /usr/bin/printf \"%'.2f\\n\" 1234567.89; locale int_curr_symbol currency_symbol measurement height";
    let o = std::process::Command::new("sh").args(["-c", SCRIPT]).env("LC_ALL", code).output().ok()?;
    if !String::from_utf8_lossy(&o.stderr).is_empty() && String::from_utf8_lossy(&o.stderr).contains("annot set") {
        return None;
    }
    parse_sample(&String::from_utf8_lossy(&o.stdout))
}

fn parse_sample(t: &str) -> Option<Sample> {
    let l: Vec<&str> = t.lines().collect();
    if l.len() < 7 {
        return None;
    }
    let code = l[3].trim();
    let sym = l[4].trim();
    Some(Sample {
        date: l[0].trim().into(),
        time: l[1].trim().into(),
        number: l[2].trim().into(),
        currency: if sym.is_empty() || sym == code { code.into() } else { format!("{code} ({sym})") },
        metric: l[5].trim() != "2",
        a4: l[6].trim() != "279",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_codes() {
        assert_eq!(source_name("ca_ES.UTF-8@valencia"), "ca_ES@valencia");
        assert_eq!(source_name("en_AU.UTF-8"), "en_AU");
        assert_eq!(normal("en_AU.utf8"), "en_AU.UTF-8");
        assert!(safe("sr_RS.UTF-8@latin"));
        assert!(!safe("en_AU.UTF-8'; rm -rf /"));
        assert_eq!(parse_supported("de_DE.UTF-8 UTF-8\nde_DE ISO-8859-1\nca_ES.UTF-8@valencia UTF-8\n"), ["de_DE.UTF-8", "ca_ES.UTF-8@valencia"]);
    }

    #[test]
    fn reads_conf() {
        let c = parse_conf("# x\nLANG=en_AU.UTF-8\nLC_TIME=\"de_DE.UTF-8\"\n");
        assert_eq!(lang_formats(&c), ("en_AU.UTF-8".into(), "de_DE.UTF-8".into()));
        assert_eq!(lang_formats(&parse_conf("LANG=en_US.UTF-8")), ("en_US.UTF-8".into(), "en_US.UTF-8".into()));
    }

    #[test]
    fn reads_sample() {
        let s = parse_sample("Saturday, 12/12/26\n07:45:01 PM\n1,234,567.89\nAUD \n$\n1\n297\n").unwrap();
        assert_eq!(s.currency, "AUD ($)");
        assert!(s.metric && s.a4);
        let us = parse_sample("Saturday, 12/12/2026\n07:45:01 PM\n1,234,567.89\nUSD \n$\n2\n279\n").unwrap();
        assert!(!us.metric && !us.a4);
    }
}

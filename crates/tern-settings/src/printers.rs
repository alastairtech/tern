//! The Printers page: CUPS's printers and print queue, printers found on the network, and
//! setting printing up. Reads go through CUPS's own tools (lpstat, lpoptions) and network
//! printers are found with avahi-browse. Printers are added driverless (IPP Everywhere, which
//! AirPrint printers and most printers from the last ten years speak); ones that need a driver
//! go through CUPS's web page. Changes that need an administrator ask through polkit (pkexec),
//! when CUPS doesn't already allow them.

use iced::widget::{column, row, text, text_input};
use iced::{Alignment, Length, Task};

use crate::Message;
use crate::ui::{self, El};

/// A printer CUPS knows.
#[derive(Debug, Clone, PartialEq)]
pub struct Printer {
    pub name: String,
    pub model: String,
    pub location: String,
    pub state: State,
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Idle,
    /// Printing this job.
    Printing(String),
    /// Paused, with CUPS's reason.
    Stopped(String),
}

impl State {
    pub fn label(&self) -> String {
        match self {
            State::Idle => "Ready".into(),
            State::Printing(_) => "Printing".into(),
            State::Stopped(r) if r.is_empty() => "Paused".into(),
            State::Stopped(r) => format!("Paused: {r}"),
        }
    }
}

/// A job waiting or printing.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// CUPS's id, like `Office-12`.
    pub id: String,
    pub printer: String,
    pub size: String,
    pub when: String,
}

/// What CUPS says now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// CUPS's tools are installed.
    pub installed: bool,
    /// The scheduler answers.
    pub running: bool,
    pub printers: Vec<Printer>,
    pub default: Option<String>,
    pub jobs: Vec<Job>,
    /// avahi-daemon answers, so network printers can be found.
    pub avahi: bool,
}

/// A printer found on the network that prints without a driver.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// Its name on the network, like "Brother HL-L2350DW series".
    pub name: String,
    /// Its make and model, from what it announces.
    pub model: String,
    pub host: String,
    /// The address CUPS reaches it by, which survives its IP address changing.
    pub uri: String,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(Box<Snapshot>),
    Find,
    Found(Vec<Found>),
    SetUp,
    TurnOn,
    MakeDefault(String),
    TestPage(String),
    Resume(String),
    /// Ask before removing; `RemoveSure` does it.
    Remove(String),
    RemoveSure(String),
    Add(Found),
    Address(String),
    AddAddress,
    OpenCups,
    Cancel(String),
    /// A change finished: what to say, then read everything again.
    Done(Result<String, String>),
}

fn m(msg: Msg) -> Message {
    Message::Printers(msg)
}

pub struct Printers {
    now: Option<Snapshot>,
    found: Vec<Found>,
    finding: bool,
    address: String,
    /// A change is running: what it is.
    busy: Option<String>,
    removing: Option<String>,
    status: Option<Result<String, String>>,
}

impl Printers {
    pub fn new() -> Printers {
        Printers { now: None, found: vec![], finding: false, address: String::new(), busy: None, removing: None, status: None }
    }

    /// For the page's drawing: the default printer (or the first) and its state, and jobs waiting.
    pub fn summary(&self) -> (Option<(String, String)>, usize) {
        let Some(s) = &self.now else { return (None, 0) };
        let p = s.default.as_ref().and_then(|d| s.printers.iter().find(|p| &p.name == d)).or(s.printers.first());
        (p.map(|p| (p.name.clone(), p.state.label())), s.jobs.len())
    }

    /// Read CUPS again (on opening the page, and every few seconds while it's open).
    pub fn refresh(&self) -> Task<Message> {
        Task::perform(read(), |s| m(Msg::Loaded(Box::new(s))))
    }

    /// On opening the page: read CUPS and look for network printers.
    pub fn opened(&mut self) -> Task<Message> {
        Task::batch([self.refresh(), self.update(Msg::Find)])
    }

    pub fn update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Loaded(s) => {
                self.now = Some(*s);
                return Task::none();
            }
            Msg::Find => {
                if self.finding {
                    return Task::none();
                }
                self.finding = true;
                return Task::perform(find(), |f| m(Msg::Found(f)));
            }
            Msg::Found(f) => {
                self.finding = false;
                self.found = f;
                return Task::none();
            }
            Msg::SetUp => {
                self.status = Some(match setup_script() {
                    Some(s) => crate::term::run(&s, &[]).map(|_| "Finish in the terminal; this page notices when printing is ready.".into()),
                    None => Err("Install CUPS with your system's package manager, then start cups.socket.".into()),
                });
                return Task::none();
            }
            Msg::TurnOn => return self.run("Turning printing on", vec![v(&["systemctl", "enable", "--now", "cups.socket", "avahi-daemon.service"])], "Printing is on", false),
            Msg::MakeDefault(p) => {
                let said = format!("{p} is your default printer");
                return self.run("Making it the default", vec![v(&["lpoptions", "-d", &p])], &said, false);
            }
            Msg::TestPage(p) => {
                let page = ["/usr/share/cups/data/testprint", "/usr/share/cups/data/default-testpage.pdf"].into_iter().find(|f| std::path::Path::new(f).exists()).unwrap_or("/usr/share/cups/data/testprint");
                let said = format!("Test page sent to {p}");
                return self.run("Sending a test page", vec![v(&["lp", "-d", &p, page])], &said, false);
            }
            Msg::Resume(p) => {
                let said = format!("{p} is printing again");
                return self.run("Resuming", vec![v(&["cupsenable", &p]), v(&["cupsaccept", &p])], &said, true);
            }
            Msg::Remove(p) => self.removing = Some(p),
            Msg::RemoveSure(p) => {
                self.removing = None;
                let said = format!("Removed {p}");
                return self.run("Removing", vec![v(&["lpadmin", "-x", &p])], &said, true);
            }
            Msg::Add(f) => {
                let queue = queue_name(if f.model.is_empty() { &f.name } else { &f.model });
                let said = format!("Added {}", f.name);
                return self.run(&format!("Adding {}", f.name), vec![v(&["lpadmin", "-p", &queue, "-E", "-v", &f.uri, "-m", "everywhere"])], &said, true);
            }
            Msg::Address(t) => self.address = t,
            Msg::AddAddress => {
                let addr = self.address.trim().to_string();
                if addr.is_empty() {
                    return Task::none();
                }
                // an address, or a whole ipp:// one
                let uri = if addr.contains("://") { addr.clone() } else { format!("ipp://{addr}/ipp/print") };
                let said = format!("Added the printer at {addr}");
                self.address.clear();
                return self.run(&format!("Adding the printer at {addr}"), vec![v(&["lpadmin", "-p", &queue_name(&addr), "-E", "-v", &uri, "-m", "everywhere"])], &said, true);
            }
            Msg::OpenCups => {
                let _ = std::process::Command::new("xdg-open").arg("http://localhost:631/admin").spawn();
            }
            Msg::Cancel(id) => {
                let said = format!("Cancelled {id}");
                return self.run("Cancelling", vec![v(&["cancel", &id])], &said, false);
            }
            Msg::Done(r) => {
                self.busy = None;
                // driverless setup failing usually means the printer needs a driver
                self.status = Some(r.map_err(|e| {
                    if e.contains("everywhere") || e.contains("Unable to get printer attributes") || e.contains("IPP Everywhere") {
                        format!("{e}. This printer may need a driver: add it in CUPS's settings (Open CUPS, below)")
                    } else {
                        e
                    }
                }));
                return Task::batch([self.refresh(), self.update(Msg::Find)]);
            }
        }
        Task::none()
    }

    /// Run commands one after another. `admin`: CUPS may refuse them to people outside its
    /// admin groups, so on "forbidden" they run again through pkexec (Tern's password prompt).
    fn run(&mut self, what: &str, cmds: Vec<Vec<String>>, said: &str, admin: bool) -> Task<Message> {
        self.busy = Some(format!("{what}…"));
        self.status = None;
        let said = said.to_string();
        Task::perform(
            async move {
                for c in cmds {
                    match crate::firewall::run(c.clone()).await {
                        Ok(()) => {}
                        Err(e) if admin && refused(&e) => {
                            let mut p = vec!["pkexec".to_string()];
                            p.extend(c);
                            crate::firewall::run(p).await?;
                        }
                        Err(e) => return Err(e),
                    }
                }
                Ok(said)
            },
            |r| m(Msg::Done(r)),
        )
    }

    pub fn view(&self) -> El {
        let Some(s) = &self.now else {
            return text("Asking CUPS about the printers…").color(ui::dim()).into();
        };
        let mut page = column![].spacing(12);
        if !s.installed || !s.running {
            let (title, hint, action, msg) = if !s.installed {
                ("Printing isn't set up", "Installs CUPS, the printing system, with driverless printing and finding printers on the network. Needs your password", "Set up printing", Msg::SetUp)
            } else {
                ("Printing is off", "CUPS is installed but not running. Turning it on asks for your password", "Turn on", Msg::TurnOn)
            };
            page = page.push(ui::section("PRINTING")).push(ui::card(ui::row_with(title, hint, ui::action(action, self.busy.is_none().then(|| m(msg))))));
            return self.with_status(page).into();
        }

        // your printers
        let mut list = column![];
        if s.printers.is_empty() {
            list = list.push(ui::row_with("No printers yet", "Add one below. Network printers that print without a driver also show in apps' print dialogs on their own", text("")));
        }
        for (i, p) in s.printers.iter().enumerate() {
            if i > 0 {
                list = list.push(ui::divider());
            }
            list = list.push(self.printer_row(p, s.default.as_deref() == Some(p.name.as_str())));
        }
        page = page.push(ui::section("PRINTERS")).push(ui::card(list));

        // the queue
        if !s.jobs.is_empty() {
            let mut jobs = column![];
            for (i, j) in s.jobs.iter().enumerate() {
                if i > 0 {
                    jobs = jobs.push(ui::divider());
                }
                let printing = s.printers.iter().any(|p| p.state == State::Printing(j.id.clone()));
                let hint = format!("{}{} · {}", if printing { "Printing now · " } else { "Waiting · " }, j.size, j.when);
                jobs = jobs.push(ui::row_with(&format!("{} on {}", job_number(&j.id), j.printer), &hint, ui::action("Cancel", self.busy.is_none().then(|| m(Msg::Cancel(j.id.clone()))))));
            }
            page = page.push(ui::section("PRINT QUEUE")).push(ui::card(jobs));
        }

        // adding one
        let added: Vec<&str> = s.printers.iter().map(|p| p.uri.as_str()).collect();
        let new: Vec<&Found> = self.found.iter().filter(|f| !added.iter().any(|u| same_device(u, &f.uri))).collect();
        let network_hint = if !s.avahi {
            "Finding printers on the network needs Avahi, which isn't running"
        } else if self.finding {
            "Looking…"
        } else if new.is_empty() {
            "None found that aren't added already. Printers that print without a driver (IPP Everywhere, AirPrint) show here"
        } else {
            "Printers that print without a driver (IPP Everywhere, AirPrint)"
        };
        let network_action = if s.avahi { ui::action("Look again", (!self.finding).then(|| m(Msg::Find))) } else { ui::action("Turn on", self.busy.is_none().then(|| m(Msg::TurnOn))) };
        let mut add = column![ui::row_with("On your network", network_hint, network_action)];
        for f in new {
            let hint = [f.model.as_str(), f.host.as_str()].into_iter().filter(|x| !x.is_empty() && *x != f.name).collect::<Vec<_>>().join(" · ");
            add = add.push(ui::divider()).push(ui::row_with(&f.name, &hint, ui::action("Add", self.busy.is_none().then(|| m(Msg::Add(f.clone()))))));
        }
        let addr_ok = !self.address.trim().is_empty() && self.busy.is_none();
        add = add
            .push(ui::divider())
            .push(ui::row_with(
                "By address",
                "For one that doesn't show above: its IP address or name, like 192.168.1.20",
                row![
                    text_input("192.168.1.20", &self.address)
                        .on_input(|t| m(Msg::Address(t)))
                        .on_submit_maybe(addr_ok.then(|| m(Msg::AddAddress)))
                        .font(ui::mono())
                        .size(ui::SIZE)
                        .width(170)
                        .padding([6, 8])
                        .style(ui::input_style(false)),
                    ui::action("Add", addr_ok.then(|| m(Msg::AddAddress))),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ))
            .push(ui::divider())
            .push(ui::row_with("Printers that need a driver", "Older ones: add them in CUPS's own settings, in your browser", ui::action("Open CUPS", Some(m(Msg::OpenCups)))));
        page = page.push(ui::section("ADD A PRINTER")).push(ui::card(add));
        self.with_status(page).into()
    }

    fn printer_row(&self, p: &Printer, default: bool) -> El {
        let idle = self.busy.is_none();
        let mut words = column![row![text(p.name.clone()).color(ui::text_colour())].spacing(8).align_y(Alignment::Center)].spacing(2).width(Length::Fill);
        if default {
            words = column![row![text(p.name.clone()).color(ui::text_colour()), text("Default").size(ui::SIZE - 2.0).color(ui::accent())].spacing(8).align_y(Alignment::Center)].spacing(2).width(Length::Fill);
        }
        let about = [p.model.as_str(), &p.state.label(), p.location.as_str()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
        let stopped = matches!(p.state, State::Stopped(_));
        words = words.push(text(about).size(ui::SIZE - 2.0).color(if stopped { ui::error() } else { ui::dim() }));
        let mut r = row![words].spacing(8).align_y(Alignment::Center).padding([10, 0]);
        if self.removing.as_deref() == Some(p.name.as_str()) {
            return r.push(text("Remove it?").size(ui::SIZE - 1.0).color(ui::dim())).push(ui::action("Keep", Some(m(Msg::Remove(String::new()))))).push(ui::action("Remove", idle.then(|| m(Msg::RemoveSure(p.name.clone()))))).into();
        }
        if stopped {
            r = r.push(ui::action("Resume", idle.then(|| m(Msg::Resume(p.name.clone())))));
        }
        if !default {
            r = r.push(ui::action("Make default", idle.then(|| m(Msg::MakeDefault(p.name.clone())))));
        }
        r.push(ui::action("Test page", idle.then(|| m(Msg::TestPage(p.name.clone())))))
            .push(ui::action("Remove", idle.then(|| m(Msg::Remove(p.name.clone())))))
            .into()
    }

    fn with_status<'a>(&self, page: iced::widget::Column<'a, Message>) -> iced::widget::Column<'a, Message> {
        if let Some(b) = &self.busy {
            return page.push(text(b.clone()).size(ui::SIZE - 1.0).color(ui::dim()));
        }
        match &self.status {
            Some(Ok(s)) => page.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Err(e)) => page.push(text(e.clone()).color(ui::error())),
            None => page,
        }
    }
}

fn v(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

/// CUPS turned it down for want of rights (lpadmin by someone outside its admin groups).
fn refused(e: &str) -> bool {
    let e = e.to_lowercase();
    e.contains("forbidden") || e.contains("unauthorized") || e.contains("not authorized") || e.contains("authentication")
}

/// "Office-12" → "Job 12".
fn job_number(id: &str) -> String {
    id.rsplit_once('-').map_or_else(|| id.to_string(), |(_, n)| format!("Job {n}"))
}

/// A name CUPS accepts for a printer: letters, digits, - and _, from its model or address.
fn queue_name(from: &str) -> String {
    let mut q: String = from.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    while q.contains("__") {
        q = q.replace("__", "_");
    }
    let q = q.trim_matches('_').chars().take(60).collect::<String>();
    if q.is_empty() { "Printer".into() } else { q }
}

/// Whether two CUPS addresses are the same printer (a dnssd:// one compared by its name).
fn same_device(a: &str, b: &str) -> bool {
    let key = |u: &str| u.split('?').next().unwrap_or(u).trim_end_matches('/').to_lowercase();
    key(a) == key(b)
}

fn has(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// A CUPS tool's output, in English whatever the language (so it can be read). Killed if the
/// window closes first, so a slow CUPS doesn't hold Settings open after it's closed.
async fn out(prog: &str, args: &[&str]) -> Option<String> {
    let o = tokio::process::Command::new(prog).args(args).env("LC_ALL", "C").stdin(std::process::Stdio::null()).kill_on_drop(true).output().await.ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// What CUPS says now.
async fn read() -> Snapshot {
    let avahi = tokio::process::Command::new("systemctl")
        .args(["is-active", "--quiet", "avahi-daemon.service"])
        .kill_on_drop(true)
        .status()
        .await
        .is_ok_and(|s| s.success());
    if !has("lpstat") {
        return Snapshot { avahi, ..Default::default() };
    }
    let running = out("lpstat", &["-r"]).await.is_some_and(|t| t.contains("is running"));
    if !running {
        return Snapshot { installed: true, avahi, ..Default::default() };
    }
    let mut printers = parse_printers(&out("lpstat", &["-p"]).await.unwrap_or_default());
    let uris = parse_uris(&out("lpstat", &["-v"]).await.unwrap_or_default());
    for p in &mut printers {
        p.uri = uris.iter().find(|(n, _)| *n == p.name).map(|(_, u)| u.clone()).unwrap_or_default();
        let opts = parse_options(&out("lpoptions", &["-p", &p.name]).await.unwrap_or_default());
        let get = |k: &str| opts.iter().find(|(o, _)| o == k).map(|(_, v)| v.clone()).unwrap_or_default();
        p.model = get("printer-make-and-model");
        p.location = get("printer-location");
    }
    let default = out("lpstat", &["-d"]).await.and_then(|t| t.split_once("destination:").map(|(_, d)| d.trim().to_string())).filter(|d| !d.is_empty());
    let jobs = parse_jobs(&out("lpstat", &["-o"]).await.unwrap_or_default());
    Snapshot { installed: true, running, printers, default, jobs, avahi }
}

/// `lpstat -p`: "printer Office is idle.  enabled since …", "printer Office now printing
/// Office-12.  enabled since …", or "printer Office disabled since … -" then its reason indented.
fn parse_printers(t: &str) -> Vec<Printer> {
    let mut list: Vec<Printer> = vec![];
    for line in t.lines() {
        if let Some(rest) = line.strip_prefix("printer ") {
            let name = rest.split_whitespace().next().unwrap_or_default().to_string();
            let after = rest[name.len()..].trim_start();
            let state = if let Some(job) = after.strip_prefix("now printing ") {
                State::Printing(job.split(|c: char| c.is_whitespace()).next().unwrap_or_default().trim_end_matches('.').to_string())
            } else if after.starts_with("disabled") {
                State::Stopped(String::new())
            } else {
                State::Idle
            };
            list.push(Printer { name, model: String::new(), location: String::new(), state, uri: String::new() });
        } else if line.starts_with(char::is_whitespace)
            && let Some(p) = list.last_mut()
            && let State::Stopped(r) = &mut p.state
            && r.is_empty()
        {
            let reason = line.trim();
            if reason != "reason unknown" {
                *r = reason.to_string();
            }
        }
    }
    list
}

/// `lpstat -v`: "device for Office: ipp://…".
fn parse_uris(t: &str) -> Vec<(String, String)> {
    t.lines().filter_map(|l| l.strip_prefix("device for ")?.split_once(": ").map(|(n, u)| (n.to_string(), u.trim().to_string()))).collect()
}

/// `lpoptions -p`: `key=value` pairs, values quoted with ' when they have spaces.
fn parse_options(t: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut chars = t.trim().chars().peekable();
    while chars.peek().is_some() {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let key: String = std::iter::from_fn(|| chars.next_if(|c| *c != '=' && !c.is_whitespace())).collect();
        if chars.next_if_eq(&'=').is_none() {
            if !key.is_empty() {
                out.push((key, String::new()));
            }
            continue;
        }
        let mut val = String::new();
        if chars.next_if_eq(&'\'').is_some() {
            for c in chars.by_ref() {
                if c == '\'' {
                    break;
                }
                val.push(c);
            }
        } else {
            while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
                if c == '\\' {
                    if let Some(n) = chars.next() {
                        val.push(n);
                    }
                } else {
                    val.push(c);
                }
            }
        }
        out.push((key, val));
    }
    out
}

/// `lpstat -o`: "Office-12   alastair   1024   Thu 12 Dec 2026 16:00:00".
fn parse_jobs(t: &str) -> Vec<Job> {
    t.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let id = w.next()?.to_string();
            let _user = w.next()?;
            let bytes: u64 = w.next()?.parse().ok()?;
            let when = w.collect::<Vec<_>>().join(" ");
            let printer = id.rsplit_once('-').map(|(p, _)| p.to_string()).unwrap_or_default();
            let size = if bytes >= 1 << 20 { format!("{:.1} MB", bytes as f64 / (1 << 20) as f64) } else { format!("{} KB", (bytes / 1024).max(1)) };
            Some(Job { id, printer, size, when })
        })
        .collect()
}

/// Driverless printers on the network, through avahi-browse (blocking).
async fn find() -> Vec<Found> {
    if !has("avahi-browse") {
        return vec![];
    }
    let mut found = vec![];
    for kind in ["_ipp._tcp", "_ipps._tcp"] {
        if let Some(t) = out("avahi-browse", &["-rtp", kind]).await {
            for f in parse_browse(&t, kind) {
                if !found.iter().any(|x: &Found| x.name == f.name) {
                    found.push(f);
                }
            }
        }
    }
    found
}

/// avahi-browse -rtp's resolved lines: `=;iface;proto;name;type;domain;host;address;port;"txt" …`.
fn parse_browse(t: &str, kind: &str) -> Vec<Found> {
    let mut list: Vec<Found> = vec![];
    for line in t.lines().filter(|l| l.starts_with("=;")) {
        let f: Vec<&str> = line.splitn(10, ';').collect();
        if f.len() < 10 {
            continue;
        }
        let name = unescape(f[3]);
        if list.iter().any(|x| x.name == name) {
            continue;
        }
        let txt = |key: &str| {
            f[9].split('"').find_map(|s| s.strip_prefix(&format!("{key}="))).map(str::to_string).unwrap_or_default()
        };
        // CUPS's printer sharing announces its queues too; those aren't printers to add again
        if txt("printer-type").is_empty() && txt("rp").starts_with("printers/") && f[6].ends_with(".local") && f[7].starts_with("127.") {
            continue;
        }
        let uuid = txt("UUID");
        let enc: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        let mut uri = format!("dnssd://{enc}.{kind}.local/");
        if !uuid.is_empty() {
            uri += &format!("?uuid={uuid}");
        }
        list.push(Found { model: txt("ty"), host: f[6].trim_end_matches(".local").to_string(), name, uri });
    }
    list
}

/// avahi's escapes in names: `\032` is a space (decimal), `\.` a dot.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1..i + 4].iter().all(u8::is_ascii_digit) {
            out.push(std::str::from_utf8(&b[i + 1..i + 4]).ok().and_then(|d| d.parse::<u8>().ok()).unwrap_or(b'?'));
            i += 4;
        } else if b[i] == b'\\' && i + 1 < b.len() {
            out.push(b[i + 1]);
            i += 2;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Installing CUPS with this system's package manager and starting it (in a terminal: it needs
/// your password). ipp-usb lets USB printers that speak IPP print without a driver too.
fn setup_script() -> Option<String> {
    let install = [
        ("pacman", "sudo pacman -S --needed cups ipp-usb avahi"),
        ("apt-get", "sudo apt-get install cups ipp-usb avahi-daemon"),
        ("dnf", "sudo dnf install cups ipp-usb avahi"),
        ("zypper", "sudo zypper install cups ipp-usb avahi"),
    ]
    .into_iter()
    .find(|(c, _)| has(c))
    .map(|(_, i)| i)?;
    Some(format!("{install} && sudo systemctl enable --now cups.socket avahi-daemon.service && echo && echo 'Printing is set up.'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lpstat() {
        let p = parse_printers(
            "printer Office is idle.  enabled since Thu 12 Dec 2026 10:00:00\n\
             printer Home now printing Home-7.  enabled since Thu 12 Dec 2026 10:00:00\n\
             printer Old disabled since Thu 12 Dec 2026 10:00:00 -\n\
             \tPaused by you\n",
        );
        assert_eq!(p.iter().map(|p| p.state.clone()).collect::<Vec<_>>(), [State::Idle, State::Printing("Home-7".into()), State::Stopped("Paused by you".into())]);
        assert_eq!(parse_uris("device for Office: ipp://10.0.0.5/ipp/print\n"), [("Office".to_string(), "ipp://10.0.0.5/ipp/print".to_string())]);
        let o = parse_options("copies=1 device-uri=ipp://x printer-make-and-model='Brother HL-L2350DW series' printer-location=Study\n");
        assert!(o.contains(&("printer-make-and-model".into(), "Brother HL-L2350DW series".into())));
        assert!(o.contains(&("printer-location".into(), "Study".into())));
        let j = parse_jobs("Office-12   alastair   2048   Thu 12 Dec 2026 16:00:00\n");
        assert_eq!((j[0].printer.as_str(), j[0].size.as_str(), job_number(&j[0].id).as_str()), ("Office", "2 KB", "Job 12"));
    }

    #[test]
    fn reads_avahi_browse() {
        let t = "+;wlan0;IPv4;Brother\\032HL-L2350DW\\032series;_ipp._tcp;local\n\
                 =;wlan0;IPv4;Brother\\032HL-L2350DW\\032series;_ipp._tcp;local;BRN123.local;192.168.1.5;631;\"txtvers=1\" \"ty=Brother HL-L2350DW series\" \"rp=ipp/print\" \"UUID=e3248000-80ce-11db-8000-3c2af4f2b9d1\"\n\
                 =;wlan0;IPv6;Brother\\032HL-L2350DW\\032series;_ipp._tcp;local;BRN123.local;fe80::1;631;\"ty=Brother HL-L2350DW series\"\n";
        let f = parse_browse(t, "_ipp._tcp");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].name, "Brother HL-L2350DW series");
        assert_eq!(f[0].host, "BRN123");
        assert_eq!(f[0].uri, "dnssd://Brother%20HL-L2350DW%20series._ipp._tcp.local/?uuid=e3248000-80ce-11db-8000-3c2af4f2b9d1");
        assert!(same_device("dnssd://Brother%20HL-L2350DW%20series._ipp._tcp.local/?uuid=x", &f[0].uri));
    }

    #[test]
    fn queue_names() {
        assert_eq!(queue_name("Brother HL-L2350DW series"), "Brother_HL-L2350DW_series");
        assert_eq!(queue_name("192.168.1.20"), "192_168_1_20");
        assert_eq!(queue_name("!!"), "Printer");
    }
}

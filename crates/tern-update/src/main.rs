//! tern-update: Tern's software updates, for pacman and Flatpak.
//!
//!   tern-update          the app: what can be updated, and updating it
//!   tern-update settings the app, at its settings: how often to check, and notifications
//!   tern-update daemon   check every few hours and notify about new updates (tern-update.service)
//!   tern-update check    check now and print what's found

#[path = "../../tern-shell/src/config.rs"]
#[allow(dead_code)]
mod config;
mod daemon;
#[path = "../../tern-shell/src/fonts.rs"]
#[allow(dead_code)]
mod fonts;
#[path = "../../tern-settings/src/ui.rs"]
#[allow(dead_code)]
mod ui;
mod updates;

use iced::futures::SinkExt;
use iced::widget::{Space, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Subscription, Task};

use ui::El;
use updates::{Found, Settings};

/// What an update runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Pacman,
    Flatpak,
}

impl Step {
    fn doing(self) -> &'static str {
        match self {
            Step::Pacman => "Updating system packages",
            Step::Flatpak => "Updating apps",
        }
    }
}

/// The app's two pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Updates,
    Settings,
}

/// How often the notifier checks, in hours (0: never, only when you check).
const EVERY: [(u32, &str); 6] = [(1, "Hourly"), (6, "6 hours"), (12, "12 hours"), (24, "Daily"), (168, "Weekly"), (0, "Never")];

#[derive(Debug, Clone)]
enum Message {
    Show(View),
    Check,
    Checked(Box<Found>),
    /// Update these, one after another.
    Update(Vec<Step>),
    Log(String),
    StepDone(Step, Result<(), String>),
    ShowAll(bool),
    Notify(bool),
    Every(u32),
    Terminal(Step),
    Restart,
    Tick,
    // for the shared rows
    #[allow(dead_code)]
    Noop,
}

struct App {
    view: View,
    found: Found,
    checking: bool,
    /// Running now, and the ones after it.
    running: Option<Step>,
    queue: Vec<Step>,
    /// The steps this update has finished.
    finished: Vec<Step>,
    log: Vec<String>,
    /// The step that failed, and why.
    failed: Option<(Step, String)>,
    /// Packages updated that want a restart.
    restart: Vec<String>,
    done: Option<String>,
    show_all: bool,
    settings: Settings,
}

const LIST: usize = 12;

impl App {
    fn new() -> (App, Task<Message>) {
        let app = App {
            view: if std::env::args().nth(1).as_deref() == Some("settings") { View::Settings } else { View::Updates },
            found: Found::load(),
            checking: false,
            running: None,
            queue: vec![],
            finished: vec![],
            log: vec![],
            failed: None,
            restart: vec![],
            done: None,
            show_all: false,
            settings: Settings::load(),
        };
        (app, Task::done(Message::Check))
    }

    fn busy(&self) -> bool {
        self.checking || self.running.is_some()
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Check => {
                if self.busy() {
                    return Task::none();
                }
                self.checking = true;
                return Task::perform(async { tokio::task::spawn_blocking(updates::check).await.unwrap_or_default() }, |f| Message::Checked(Box::new(f)));
            }
            Message::Checked(f) => {
                self.checking = false;
                self.found = *f;
                // you've seen these: the notifier needn't tell you about them
                self.found.notified = self.found.keys();
                self.found.save();
            }
            Message::Update(steps) => {
                if self.busy() || steps.is_empty() {
                    return Task::none();
                }
                self.failed = None;
                self.done = None;
                self.log.clear();
                self.finished.clear();
                self.queue = steps;
                return self.next_step();
            }
            Message::Log(l) => {
                self.log.push(l);
                if self.log.len() > 600 {
                    self.log.drain(..100);
                }
            }
            Message::StepDone(step, r) => {
                self.running = None;
                match r {
                    Ok(()) => {
                        self.finished.push(step);
                        if step == Step::Pacman {
                            self.restart = self.found.needs_restart().into_iter().map(str::to_string).collect();
                        }
                        if !self.queue.is_empty() {
                            return self.next_step();
                        }
                        let (sys, apps) = (self.finished.contains(&Step::Pacman), self.finished.contains(&Step::Flatpak));
                        self.done = Some(
                            match (sys, apps) {
                                (true, true) => "System packages and apps are updated",
                                (true, false) => "System packages are updated",
                                _ => "Apps are updated",
                            }
                            .into(),
                        );
                    }
                    Err(e) => {
                        self.queue.clear();
                        self.failed = Some((step, e));
                    }
                }
                return Task::done(Message::Check);
            }
            Message::Show(v) => self.view = v,
            Message::ShowAll(b) => self.show_all = b,
            Message::Notify(b) => {
                self.settings.notify = b;
                self.settings.save();
            }
            Message::Every(h) => {
                self.settings.every_hours = h;
                self.settings.save();
            }
            Message::Terminal(step) => {
                let cmd = match step {
                    Step::Pacman => "sudo pacman -Syu",
                    Step::Flatpak => "flatpak update",
                };
                let script = format!("{cmd}; printf '\\nPress Enter to close. '; read x");
                let term = tern_common::home().join(".local/bin/tern-terminal");
                let term = if term.exists() { term.display().to_string() } else { "alacritty".into() };
                let _ = std::process::Command::new(term).args(["-e", "sh", "-c", &script]).spawn();
                self.failed = None;
            }
            Message::Restart => {
                let _ = std::process::Command::new("systemctl").arg("reboot").spawn();
            }
            Message::Tick | Message::Noop => {}
        }
        Task::none()
    }

    fn next_step(&mut self) -> Task<Message> {
        if self.queue.is_empty() {
            return Task::none();
        }
        let step = self.queue.remove(0);
        self.running = Some(step);
        if step == Step::Pacman && std::path::Path::new("/var/lib/pacman/db.lck").exists() {
            return Task::done(Message::StepDone(step, Err("Another program is using pacman (or one stopped halfway and left /var/lib/pacman/db.lck behind)".into())));
        }
        Task::run(run_step(step), |m| m)
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match self.view {
            View::Updates => self.updates_page(),
            View::Settings => self.settings_page(),
        };
        let body = container(page.padding([24, 28]).max_width(820)).center_x(Length::Fill);
        container(scrollable(body)).style(|_| container::Style { background: Some(ui::panel().into()), ..Default::default() }).width(Length::Fill).height(Length::Fill).into()
    }

    /// How often to check, and whether to notify.
    fn settings_page(&self) -> iced::widget::Column<'_, Message> {
        let s = &self.settings;
        let top = row![
            ui::action("← Updates", Some(Message::Show(View::Updates))),
            text("Settings").size(ui::SIZE + 9.0).color(ui::text_colour()),
        ]
        .spacing(16)
        .align_y(Alignment::Center);
        let next = if s.every_hours == 0 {
            "Only when you open this window or click Check now".to_string()
        } else {
            let due = self.found.checked + s.every_hours as i64 * 3600 - chrono::Utc::now().timestamp();
            format!("In the background, without asking for your password. Next check {}", in_time(due))
        };
        let checking = ui::card(column![ui::choice("Check for updates", &next, EVERY.iter().map(|(h, l)| (*l, s.every_hours == *h, Message::Every(*h))).collect())]);
        let notify = ui::card(column![ui::toggle_row(
            "Tell me about updates",
            if s.every_hours == 0 { "Only after a check, so not while checking is set to Never" } else { "A notification when new ones come out, with a button to open this window" },
            s.notify,
            Message::Notify,
        )]);
        column![
            top,
            ui::section("CHECKING"),
            checking,
            ui::section("NOTIFICATIONS"),
            notify,
            text(format!("Saved in {}", updates::Settings::path().display())).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()),
        ]
        .spacing(12)
    }

    /// What can be updated, and updating it.
    fn updates_page(&self) -> iced::widget::Column<'_, Message> {
        let f = &self.found;
        let n = f.count();

        // the state, and the two buttons
        let (headline, sub) = if self.checking {
            ("Checking for updates…".to_string(), updates::ago(f.checked))
        } else if let Some(s) = self.running {
            (format!("{s}…", s = s.doing()), "Keep this window open until it's done".to_string())
        } else if n == 0 && f.pacman_error.is_none() && f.flatpak_error.is_none() {
            ("Up to date".to_string(), updates::ago(f.checked))
        } else {
            (daemon::message(f).0, updates::ago(f.checked))
        };
        let mut steps = vec![];
        if !f.packages.is_empty() {
            steps.push(Step::Pacman);
        }
        if !f.flatpaks.is_empty() {
            steps.push(Step::Flatpak);
        }
        let can_update = !self.busy() && !steps.is_empty();
        let update_all: El = if can_update { ui::chip("Update all", true, Message::Update(steps.clone())) } else { ui::action("Update all", None) };
        let header = ui::card(
            row![
                column![text(headline).size(ui::SIZE + 9.0).color(ui::text_colour()), text(sub).size(ui::SIZE - 1.0).color(ui::dim())].spacing(4).width(Length::Fill),
                ui::action("Settings", Some(Message::Show(View::Settings))),
                ui::action("Check now", (!self.busy()).then_some(Message::Check)),
                update_all,
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .padding([14, 0]),
        );
        let mut page = column![header].spacing(12);

        // after an update: restart, failure, or done
        if !self.restart.is_empty() && self.running.is_none() {
            page = page.push(ui::card(ui::row_with(
                "Restart to finish",
                &format!("Updated {}: the running ones stay the old version until you restart", short_list(&self.restart)),
                ui::chip("Restart now", true, Message::Restart),
            )));
        }
        if let Some((step, e)) = &self.failed {
            page = page.push(ui::card(column![
                ui::row_with(&format!("{} didn't finish", step.doing()), e, ui::action("Finish in a terminal", Some(Message::Terminal(*step)))),
            ]));
        } else if let Some(d) = &self.done {
            page = page.push(text(d.clone()).size(ui::SIZE - 1.0).color(ui::dim()));
        }

        // what it's doing, as it goes
        if self.running.is_some() || (!self.log.is_empty() && self.failed.is_some()) {
            let log = scrollable(column(self.log.iter().map(|l| text(l.clone()).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()).into())).spacing(1).padding([8, 0]))
                .anchor_bottom()
                .height(220)
                .width(Length::Fill);
            page = page.push(ui::section("DETAILS")).push(ui::card(log));
        }

        // system packages
        if f.has_pacman {
            let mut list = column![];
            let head_hint = match &f.pacman_error {
                Some(e) => e.clone(),
                None if f.packages.is_empty() => "Up to date".into(),
                None => format!("{} from the Arch Linux repositories. Updated all together, as Arch needs", count(f.packages.len(), "package", "packages")),
            };
            let pacman_btn = ui::action("Update", (!self.busy() && !f.packages.is_empty()).then(|| Message::Update(vec![Step::Pacman])));
            list = list.push(ui::row_with("System", &head_hint, pacman_btn));
            let show = if self.show_all { f.packages.len() } else { LIST.min(f.packages.len()) };
            for p in &f.packages[..show] {
                let mut name = row![text(p.name.clone()).color(ui::text_colour())].spacing(8).align_y(Alignment::Center);
                if updates::restart_package(&p.name) {
                    name = name.push(text("restart").size(ui::SIZE - 3.0).color(ui::accent()));
                }
                list = list.push(ui::divider()).push(
                    row![container(name).width(Length::Fill), text(format!("{} → {}", p.from, p.to)).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim())]
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .padding([7, 0]),
                );
            }
            if f.packages.len() > LIST {
                let label = if self.show_all { "Show fewer".to_string() } else { format!("Show all {}", f.packages.len()) };
                list = list.push(ui::divider()).push(row![Space::new().width(Length::Fill), ui::action(label, Some(Message::ShowAll(!self.show_all)))].padding([8, 0]));
            }
            page = page.push(ui::section("SYSTEM PACKAGES")).push(ui::card(list));
        }

        // Flatpak apps
        if f.has_flatpak {
            let head_hint = match &f.flatpak_error {
                Some(e) => e.clone(),
                None if f.flatpaks.is_empty() => "Up to date".into(),
                None => format!("{} from Flathub and your other Flatpak remotes", count(f.flatpaks.len(), "app or runtime", "apps and runtimes")),
            };
            let flatpak_btn = ui::action("Update", (!self.busy() && !f.flatpaks.is_empty()).then(|| Message::Update(vec![Step::Flatpak])));
            let mut list = column![ui::row_with("Apps", &head_hint, flatpak_btn)];
            for a in &f.flatpaks {
                let right = [a.version.as_str(), a.size.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                list = list.push(ui::divider()).push(
                    row![
                        column![text(a.name.clone()).color(ui::text_colour()), text(a.id.clone()).size(ui::SIZE - 3.0).color(ui::dim())].spacing(1).width(Length::Fill),
                        text(right).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim())
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .padding([7, 0]),
                );
            }
            page = page.push(ui::section("FLATPAK APPS")).push(ui::card(list));
        }

        page
    }

    fn subscription(&self) -> Subscription<Message> {
        // "checked 5 minutes ago" moves on
        iced::time::every(std::time::Duration::from_secs(30)).map(|_| Message::Tick)
    }
}

/// "in 3 hours", "in 20 minutes", or "soon" for one that's due.
fn in_time(secs: i64) -> String {
    match secs {
        ..60 => "soon".into(),
        60..3600 => format!("in {} minutes", secs / 60),
        3600..7200 => "in an hour".into(),
        7200..172800 => format!("in {} hours", secs / 3600),
        _ => format!("in {} days", secs / 86400),
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

/// "linux-zen, nvidia-utils and 3 more".
fn short_list(names: &[String]) -> String {
    match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        2 => format!("{} and {}", names[0], names[1]),
        n => format!("{}, {} and {} more", names[0], names[1], n - 2),
    }
}

/// Run an update, sending its output line by line, then how it went. pacman goes through
/// pkexec (Tern's password prompt); Flatpak asks polkit itself for system-wide apps.
fn run_step(step: Step) -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(64, move |mut tx: iced::futures::channel::mpsc::Sender<Message>| async move {
        use tokio::io::AsyncReadExt;
        let script = match step {
            // --noconfirm takes pacman's default answers; if it needs a real one, it stops and
            // the app offers a terminal
            Step::Pacman => "exec pkexec pacman -Syu --noconfirm 2>&1",
            Step::Flatpak => "exec flatpak update -y --noninteractive 2>&1",
        };
        let child = tokio::process::Command::new("sh").args(["-c", script]).env("LC_ALL", "C").stdout(std::process::Stdio::piped()).stdin(std::process::Stdio::null()).spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(Message::StepDone(step, Err(e.to_string()))).await;
                return;
            }
        };
        let mut out = child.stdout.take().expect("piped");
        let (mut buf, mut line, mut last) = ([0u8; 4096], Vec::new(), String::new());
        while let Ok(n) = out.read(&mut buf).await {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                // progress redraws with \r: each is a line of its own
                if b == b'\n' || b == b'\r' {
                    let l = String::from_utf8_lossy(&line).trim_end().to_string();
                    line.clear();
                    if !l.trim().is_empty() {
                        last = l.clone();
                        let _ = tx.send(Message::Log(l)).await;
                    }
                } else {
                    line.push(b);
                }
            }
        }
        let status = child.wait().await;
        let r = match status.map(|s| s.code()) {
            Ok(Some(0)) => Ok(()),
            // pkexec: 126 is the password prompt dismissed, 127 no prompt could be shown
            Ok(Some(126)) if step == Step::Pacman => Err("Cancelled: the password prompt was closed".into()),
            Ok(Some(127)) if step == Step::Pacman => Err("Couldn't ask for your password (no polkit agent)".into()),
            Ok(_) => Err(if last.is_empty() { "It stopped with an error".into() } else { last.trim_start_matches("error: ").to_string() }),
            Err(e) => Err(e.to_string()),
        };
        let _ = tx.send(Message::StepDone(step, r)).await;
    })
}

/// If the app is already open, bring it forward instead of opening another.
fn focus_open() -> bool {
    let Ok(out) = std::process::Command::new("niri").args(["msg", "-j", "windows"]).output() else { return false };
    let Ok(list) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout) else { return false };
    match list.iter().find(|w| w["app_id"] == "tern-update").and_then(|w| w["id"].as_u64()) {
        Some(id) => std::process::Command::new("niri").args(["msg", "action", "focus-window", "--id", &id.to_string()]).status().is_ok_and(|s| s.success()),
        None => false,
    }
}

fn main() -> iced::Result {
    match std::env::args().nth(1).as_deref() {
        Some("daemon") => {
            daemon::run();
            return Ok(());
        }
        Some("check") => {
            let f = updates::check();
            for p in &f.packages {
                println!("{} {} -> {}", p.name, p.from, p.to);
            }
            for a in &f.flatpaks {
                println!("{} ({}) {}", a.name, a.id, a.version);
            }
            for e in [&f.pacman_error, &f.flatpak_error].into_iter().flatten() {
                eprintln!("{e}");
            }
            println!("{}", if f.count() == 0 { "Up to date".to_string() } else { daemon::message(&f).0 });
            f.save();
            return Ok(());
        }
        Some("-h" | "--help" | "help") => {
            println!("tern-update          the app\ntern-update settings the app, at its settings\ntern-update daemon   check every few hours and notify\ntern-update check    check now and print what's found");
            return Ok(());
        }
        _ => {}
    }
    if focus_open() {
        return Ok(());
    }
    ui::apply(&config::Config::load());
    iced::application(App::new, App::update, App::view)
        .title("Software Update")
        .subscription(App::subscription)
        .theme(|_: &App| if ui::mode().is_light() { iced::Theme::Light } else { iced::Theme::Dark })
        .default_font(ui::font())
        .window(iced::window::Settings {
            size: iced::Size::new(860.0, 760.0),
            min_size: Some(iced::Size::new(560.0, 420.0)),
            platform_specific: iced::window::settings::PlatformSpecific { application_id: "tern-update".into(), ..Default::default() },
            ..Default::default()
        })
        .run()
}

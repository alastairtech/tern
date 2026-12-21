//! tern-update: Tern's software updates, for pacman, Flatpak and Tern itself.
//!
//!   tern-update          the app: what can be updated, and updating it
//!   tern-update settings the app, at its settings: how often to check, and notifications
//!   tern-update changes  the app, at what's new in Tern
//!   tern-update changelog the app, with the changelog open
//!   tern-update daemon   check every few hours and notify about new updates (tern-update.service)
//!   tern-update check    check now and print what's found

#[path = "../../tern-shell/src/config.rs"]
#[allow(dead_code)]
mod config;
mod changelog;
mod daemon;
#[path = "../../tern-shell/src/fonts.rs"]
#[allow(dead_code)]
mod fonts;
#[path = "../../tern-settings/src/ui.rs"]
#[allow(dead_code)]
mod ui;
mod updates;

use iced::futures::SinkExt;
use iced::widget::{Space, button, column, container, mouse_area, opaque, row, scrollable, stack, text};
use iced::{Alignment, Border, Color, Element, Length, Subscription, Task};

use ui::El;
use updates::{Found, Settings};

/// What an update runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Pacman,
    Flatpak,
    Tern,
}

impl Step {
    fn doing(self) -> &'static str {
        match self {
            Step::Pacman => "Updating system packages",
            Step::Flatpak => "Updating apps",
            Step::Tern => "Updating Tern",
        }
    }
}

/// The app's two pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Updates,
    Settings,
    /// What's new in Tern: the commits, and what each changed.
    Changes,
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
    ShowChanges(bool),
    Open(String),
    /// Show a change to Tern, by its hash.
    Change(String),
    /// Open or close the Changelog dialog.
    Changelog(bool),
    /// Open the place on the desktop a change in the changelog can be seen.
    SeeChange(changelog::See),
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
    /// Every change to Tern since the installed one, with their full messages.
    show_changes: bool,
    /// On the Changes page: the change shown (None: the newest).
    change: Option<String>,
    settings: Settings,
    /// The Changelog dialog is open.
    changelog: bool,
}

/// Changes to Tern listed before "Show all".
const CHANGES: usize = 5;

const LIST: usize = 12;

impl App {
    fn new() -> (App, Task<Message>) {
        let app = App {
            view: match std::env::args().nth(1).as_deref() {
                Some("settings") => View::Settings,
                Some("changes") => View::Changes,
                _ => View::Updates,
            },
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
            show_changes: false,
            change: None,
            settings: Settings::load(),
            changelog: std::env::args().nth(1).as_deref() == Some("changelog"),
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
                        self.done = Some(done_message(&self.finished));
                    }
                    Err(e) => {
                        self.queue.clear();
                        self.failed = Some((step, e));
                    }
                }
                return Task::done(Message::Check);
            }
            Message::Show(v) => {
                self.view = v;
                if v == View::Changes {
                    self.change = None;
                }
            }
            Message::Change(hash) => self.change = Some(hash),
            Message::Changelog(open) => self.changelog = open,
            Message::SeeChange(see) => {
                use changelog::See;
                let run = |prog: &str, args: &[&str]| {
                    if let Err(e) = std::process::Command::new(prog).args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
                        eprintln!("tern-update: couldn't run {prog}: {e}");
                    }
                };
                match see {
                    See::Settings(page) => run("tern-settings", &[&page]),
                    See::Shell(args) => run("tern-shell", &[&["msg"], &args.iter().map(String::as_str).collect::<Vec<_>>()[..]].concat()),
                    See::Osk(cmd) => run("tern-osk", &[&cmd]),
                    // here in this app: the dialog makes way for the page
                    See::App(v) => {
                        self.changelog = false;
                        self.view = if v == "settings" { View::Settings } else { View::Updates };
                    }
                }
            }
            Message::ShowAll(b) => self.show_all = b,
            Message::ShowChanges(b) => self.show_changes = b,
            Message::Open(url) => {
                let _ = std::process::Command::new("xdg-open").arg(url).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
            }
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
                    Step::Pacman => "sudo pacman -Syu".to_string(),
                    Step::Flatpak => "flatpak update".to_string(),
                    Step::Tern => self.found.tern.as_ref().map(|t| shell_quote_command(&t.command())).unwrap_or_else(|| "tern pull".into()),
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
        let script = match step {
            // --noconfirm takes pacman's default answers; if it needs a real one, it stops and
            // the app offers a terminal
            Step::Pacman => "exec pkexec pacman -Syu --noconfirm 2>&1".to_string(),
            Step::Flatpak => "exec flatpak update -y --noninteractive 2>&1".to_string(),
            // builds from source (some minutes), installs, and restarts the bar
            Step::Tern => match &self.found.tern {
                Some(t) => format!("exec {} 2>&1", shell_quote_command(&t.command())),
                None => return Task::done(Message::StepDone(step, Err("Tern's checkout wasn't found".into()))),
            },
        };
        Task::run(run_step(step, script), |m| m)
    }

    fn view(&self) -> Element<'_, Message> {
        let bg = |_: &iced::Theme| container::Style { background: Some(ui::panel().into()), ..Default::default() };
        let page: Element<'_, Message> = match self.view {
            View::Updates => self.scrolling(self.updates_page()),
            View::Settings => self.scrolling(self.settings_page()),
            // two panes that scroll on their own
            View::Changes => container(self.changes_page()).padding([24, 28]).style(bg).width(Length::Fill).height(Length::Fill).into(),
        };
        if !self.changelog {
            return page;
        }
        stack![page, changelog_dialog()].into()
    }

    /// A page in the middle, scrolling.
    fn scrolling<'a>(&self, page: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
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
        // last: it builds with the toolchain the packages may have just updated
        if f.tern_update().is_some_and(|t| t.blocked.is_none()) {
            steps.push(Step::Tern);
        }
        let can_update = !self.busy() && !steps.is_empty();
        let update_all: El = if can_update { ui::chip("Update all", true, Message::Update(steps.clone())) } else { ui::action("Update all", None) };
        let header = ui::card(
            row![
                column![text(headline).size(ui::SIZE + 9.0).color(ui::text_colour()), text(sub).size(ui::SIZE - 1.0).color(ui::dim())].spacing(4).width(Length::Fill),
                ui::action("Changelog", Some(Message::Changelog(true))),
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

        // Tern itself
        if f.tern.is_some() || f.tern_error.is_some() {
            page = page.push(ui::section("TERN")).push(self.tern_card());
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

    /// Tern: the installed version against the latest, and what changed between them.
    fn tern_card(&self) -> El {
        let f = &self.found;
        let Some(t) = &f.tern else {
            return ui::card(column![ui::row_with("Tern", f.tern_error.as_deref().unwrap_or_default(), ui::action("Update", None))]);
        };
        let n = t.commits.len();
        let hint = if let Some(e) = &f.tern_error {
            e.clone()
        } else if n == 0 {
            format!("Up to date: {}", t.installed_name())
        } else if let Some(b) = &t.blocked {
            format!("{} since the installed one ({} → {}). {b}", count(n, "change", "changes"), t.installed_name(), t.latest_name())
        } else {
            format!("{} since the installed one ({} → {}). Builds from source, which takes a few minutes, then restarts the bar", count(n, "change", "changes"), t.installed_name(), t.latest_name())
        };
        let can = !self.busy() && n > 0 && t.blocked.is_none();
        let mut list = column![ui::row_with("Tern", &hint, ui::action("Update", can.then_some(Message::Update(vec![Step::Tern]))))];
        if t.installer_changed {
            list = list.push(
                text(format!("The installer changed too: afterwards, run {}/install.sh for what an update can't do (system files, new packages)", t.repo))
                    .size(ui::SIZE - 2.0)
                    .color(ui::accent()),
            );
        }
        let shown = if self.show_changes { n } else { CHANGES.min(n) };
        for c in &t.commits[..shown] {
            let mut about = column![text(c.subject.clone()).color(ui::text_colour())].spacing(3).width(Length::Fill);
            if self.show_changes && !c.body.is_empty() {
                about = about.push(text(c.body.clone()).size(ui::SIZE - 2.0).color(ui::dim()));
            }
            list = list.push(ui::divider()).push(
                row![about, text(format!("{} · {}", c.hash, when(c.when))).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim())].spacing(12).align_y(Alignment::Start).padding([7, 0]),
            );
        }
        if n > 0 {
            let mut buttons = row![Space::new().width(Length::Fill)].spacing(8);
            buttons = buttons.push(ui::action("View changes", Some(Message::Show(View::Changes))));
            // every change, with the whole of each message
            let label = match (self.show_changes, n > CHANGES) {
                (true, true) => "Show fewer".to_string(),
                (true, false) => "Hide details".to_string(),
                (false, true) => format!("Show all {n} changes"),
                (false, false) => "Show details".to_string(),
            };
            buttons = buttons.push(ui::action(label, Some(Message::ShowChanges(!self.show_changes))));
            list = list.push(ui::divider()).push(buttons.padding([8, 0]));
        }
        ui::card(list)
    }

    /// What's new in Tern: the changes down the left, what the picked one did on the right.
    fn changes_page(&self) -> Element<'_, Message> {
        let Some(t) = &self.found.tern else { return text("Tern's checkout wasn't found").color(ui::dim()).into() };
        let mut top = row![
            ui::action("← Updates", Some(Message::Show(View::Updates))),
            column![
                text("What's new in Tern").size(ui::SIZE + 9.0).color(ui::text_colour()),
                text(format!("{} since the installed one, {} → {}", count(t.commits.len(), "change", "changes"), t.installed_name(), t.latest_name())).size(ui::SIZE - 1.0).color(ui::dim()),
            ]
            .spacing(2)
            .width(Length::Fill),
        ]
        .spacing(16)
        .align_y(Alignment::Center);
        if let Some(url) = &t.compare_url {
            top = top.push(ui::action("Open on GitHub", Some(Message::Open(url.clone()))));
        }

        // the list, newest first; the picked one (or the newest) on the right
        let picked = self.change.as_ref().and_then(|h| t.commits.iter().find(|c| &c.hash == h)).or(t.commits.first());
        let mut list = column![].spacing(4);
        for c in &t.commits {
            let on = picked.is_some_and(|p| p.hash == c.hash);
            list = list.push(change_button(&c.subject, &format!("{} · {}", c.hash, when(c.when)), on, Message::Change(c.hash.clone())));
        }
        let list = container(scrollable(list.padding(iced::Padding { right: 12.0, ..Default::default() })).height(Length::Fill)).width(300);

        let mut about = column![].spacing(10);
        match picked {
            Some(c) => {
                about = about.push(text(c.subject.clone()).size(ui::SIZE + 5.0).color(ui::text_colour()));
                let by = [c.hash.clone(), c.author.clone(), when(c.when)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                about = about.push(text(by).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim()));
                let body = if c.body.is_empty() { text("No more to it than that").color(ui::dim()) } else { text(c.body.clone()).color(ui::text_colour()) };
                about = about.push(ui::card(column![body].padding([12, 0])));
            }
            None => about = about.push(text("Tern is up to date").color(ui::dim())),
        }
        let about = scrollable(about.padding(iced::Padding { right: 14.0, ..Default::default() })).width(Length::Fill).height(Length::Fill);
        column![top, row![list, about].spacing(16).height(Length::Fill)].spacing(18).into()
    }

    fn subscription(&self) -> Subscription<Message> {
        // "checked 5 minutes ago" moves on
        let tick = iced::time::every(std::time::Duration::from_secs(30)).map(|_| Message::Tick);
        if !self.changelog {
            return tick;
        }
        // Escape closes the changelog
        let escape = iced::keyboard::listen().filter_map(|e| match e {
            iced::keyboard::Event::KeyPressed { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape), .. } => Some(Message::Changelog(false)),
            _ => None,
        });
        Subscription::batch([tick, escape])
    }
}

/// The Changelog dialog over the page: what's changed in Tern, in plain words, newest first.
/// A click outside it, its X or Escape closes it.
fn changelog_dialog() -> Element<'static, Message> {
    let close = button(text("✕").size(ui::SIZE + 3.0).color(ui::text_colour()).center())
        .width(32)
        .height(32)
        .padding(0)
        .on_press(Message::Changelog(false))
        .style(|_, st| button::Style {
            background: matches!(st, button::Status::Hovered | button::Status::Pressed).then(|| ui::surface2().into()),
            border: Border { radius: 8.0.into(), ..Default::default() },
            ..Default::default()
        });
    let head = row![
        column![
            text(changelog::title()).size(ui::SIZE + 7.0).color(ui::text_colour()),
            text(format!("You have Tern v{}. The latest changes, newest first", env!("CARGO_PKG_VERSION"))).size(ui::SIZE - 1.0).color(ui::dim()),
        ]
        .spacing(3)
        .width(Length::Fill),
        close,
    ]
    .align_y(Alignment::Center);
    let body = scrollable(container(changelog::view()).padding(iced::Padding { right: 14.0, bottom: 8.0, ..Default::default() }))
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill);
    let dialog = container(column![head, ui::divider(), body].spacing(14))
        .padding([20, 24])
        .max_width(680)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(ui::surface().into()),
            border: Border { color: ui::line(), width: 1.0, radius: 14.0.into() },
            shadow: iced::Shadow { color: Color { a: 0.35, ..Color::BLACK }, offset: iced::Vector::new(0.0, 8.0), blur_radius: 28.0 },
            ..Default::default()
        });
    // the page dimmed behind it; a click there closes it
    let backdrop = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::background(Color { a: 0.45, ..Color::BLACK })))
        .on_press(Message::Changelog(false));
    stack![opaque(backdrop), container(opaque(dialog)).center_x(Length::Fill).height(Length::Fill).padding([36, 28])].into()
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

/// One entry in the list of changes: its subject and a line under it; picked, it's tinted.
fn change_button(title: &str, sub: &str, on: bool, msg: Message) -> El {
    iced::widget::button(column![text(title.to_string()).color(ui::text_colour()), text(sub.to_string()).font(ui::mono()).size(ui::SIZE - 3.0).color(ui::dim())].spacing(3))
        .padding([8, 10])
        .width(Length::Fill)
        .on_press(msg)
        .style(move |_, st| iced::widget::button::Style {
            background: Some(
                if on {
                    iced::Color { a: 0.14, ..ui::accent() }
                } else if matches!(st, iced::widget::button::Status::Hovered) {
                    ui::surface2()
                } else {
                    iced::Color::TRANSPARENT
                }
                .into(),
            ),
            border: iced::Border { color: if on { iced::Color { a: 0.6, ..ui::accent() } } else { iced::Color::TRANSPARENT }, width: 1.0, radius: 6.0.into() },
            ..Default::default()
        })
        .into()
}

/// What a finished update says, by the steps it did.
fn done_message(finished: &[Step]) -> String {
    let mut parts = vec![];
    if finished.contains(&Step::Pacman) {
        parts.push("System packages");
    }
    if finished.contains(&Step::Flatpak) {
        parts.push(if parts.is_empty() { "Apps" } else { "apps" });
    }
    if finished.contains(&Step::Tern) {
        parts.push("Tern");
    }
    let verb = if parts.len() == 1 && parts[0] == "Tern" { "is" } else { "are" };
    let list = match parts.len() {
        0 => String::new(),
        1 => parts[0].to_string(),
        n => format!("{} and {}", parts[..n - 1].join(", "), parts[n - 1]),
    };
    format!("{list} {verb} updated")
}

/// "3 Dec", or "3 Dec 2025" from another year, for a change to Tern.
fn when(secs: i64) -> String {
    use chrono::{Datelike, TimeZone};
    let Some(t) = chrono::Local.timestamp_opt(secs, 0).single() else { return String::new() };
    if t.year() == chrono::Local::now().year() { t.format("%-d %b").to_string() } else { t.format("%-d %b %Y").to_string() }
}

/// A command's program path quoted for sh (the checkout's path may have spaces).
fn shell_quote_command(cmd: &str) -> String {
    let (prog, args) = cmd.rsplit_once(' ').unwrap_or((cmd, ""));
    format!("'{}' {args}", prog.replace('\'', "'\\''"))
}

/// Without the colours a command writes for a terminal.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                // to the final letter
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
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

/// Run an update (`script`, for sh), sending its output line by line, then how it went. pacman
/// goes through pkexec (Tern's password prompt); Flatpak asks polkit itself for system-wide
/// apps; Tern's own `tern pull` builds and installs it.
fn run_step(step: Step, script: String) -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(64, move |mut tx: iced::futures::channel::mpsc::Sender<Message>| async move {
        use tokio::io::AsyncReadExt;
        let child = tokio::process::Command::new("sh").args(["-c", &script]).env("LC_ALL", "C").stdout(std::process::Stdio::piped()).stdin(std::process::Stdio::null()).spawn();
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
                    let l = strip_ansi(&String::from_utf8_lossy(&line)).trim_end().to_string();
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
            if let Some(t) = f.tern_update() {
                println!("tern {} -> {} ({} changes)", t.installed_name(), t.latest_name(), t.commits.len());
            }
            for e in [&f.pacman_error, &f.flatpak_error, &f.tern_error].into_iter().flatten() {
                eprintln!("{e}");
            }
            println!("{}", if f.count() == 0 { "Up to date".to_string() } else { daemon::message(&f).0 });
            f.save();
            return Ok(());
        }
        Some("-h" | "--help" | "help") => {
            println!("tern-update          the app\ntern-update settings the app, at its settings\ntern-update changes  the app, at what's new in Tern\ntern-update daemon   check every few hours and notify\ntern-update check    check now and print what's found");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn done_messages() {
        assert_eq!(done_message(&[Step::Pacman, Step::Flatpak]), "System packages and apps are updated");
        assert_eq!(done_message(&[Step::Flatpak]), "Apps are updated");
        assert_eq!(done_message(&[Step::Tern]), "Tern is updated");
        assert_eq!(done_message(&[Step::Pacman, Step::Flatpak, Step::Tern]), "System packages, apps and Tern are updated");
    }

    #[test]
    fn colours_come_out() {
        assert_eq!(strip_ansi("\x1b[1;33m::\x1b[0m Building"), ":: Building");
    }

    #[test]
    fn checkout_paths_are_quoted() {
        assert_eq!(shell_quote_command("/home/a b/tern/bin/tern pull"), "'/home/a b/tern/bin/tern' pull");
    }
}

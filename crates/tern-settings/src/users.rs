//! The Users page: your account (photo, name, password), your fingerprints and where they work,
//! and the other people who can log in (add, make administrator, reset password, remove).
//!
//! Your own photo and name go through AccountsService, which allows them without a password.
//! Everything else needs one, and runs in a terminal (see `term`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iced::widget::{column, container, image, row, text, text_input};
use iced::{Alignment, Border, Length, Task};
use tern_common::account::{self, FINGERS, Fingerprints, Settings, User, finger_name};

use crate::Message;
use crate::finger_dialog::{Dialog, Step};
use crate::term;
use crate::ui::{self, El};

/// PAM files where a fingerprint can stand in for the password.
const PAM_FILES: [(&str, &str, &str); 2] = [
    ("/etc/pam.d/sudo", "sudo in a terminal", "Touch the reader instead of typing your password for sudo"),
    ("/etc/pam.d/polkit-1", "Administrator prompts", "System changes that ask for your password (polkit)"),
];

#[derive(Debug, Clone)]
pub enum Msg {
    ChoosePhoto,
    ChosePhoto(Result<Option<PathBuf>, String>),
    RemovePhoto,
    NameEdit(String),
    SaveName,
    ChangePassword,
    Fingers(Fingerprints),
    /// Open the dialog to add a finger.
    AddFinger,
    PickFinger(String),
    StartAdd,
    AddEvent(crate::enroll::Event),
    CloseFinger,
    AskRemoveFinger(String),
    RemoveFinger,
    FingerRemoved(Result<(), String>),
    FingerUnlock(bool),
    PamFingerprint(&'static str, bool),
    SetAdmin(String, bool),
    SetPassword(String),
    AskRemove(Option<String>),
    Remove(String, bool),
    NewName(String),
    NewFull(String),
    NewAdmin(bool),
    AddUser,
}

fn m(msg: Msg) -> Message {
    Message::Users(msg)
}

pub struct Users {
    me: Option<User>,
    others: Vec<User>,
    /// Photos by login name.
    photos: HashMap<String, (Vec<u8>, image::Handle)>,
    name_edit: String,
    fingers: Option<Fingerprints>,
    /// Adding or removing a finger.
    finger_dialog: Option<Dialog>,
    settings: Settings,
    confirm_remove: Option<String>,
    new_name: String,
    new_full: String,
    new_admin: bool,
    /// After sending something to a terminal, look for its effect for a while.
    watch_until: Option<Instant>,
    status: Option<Result<String, String>>,
}

/// Ask fprintd what's enrolled. Starting fprintd can take 20 seconds while it probes the reader,
/// so it runs as a child that's killed if the window closes first: a blocking thread here would
/// keep Settings open, window and all, until fprintd answered.
fn load_fingers(user: String) -> Task<Message> {
    Task::perform(
        async move {
            match tokio::process::Command::new("fprintd-list").arg(&user).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).kill_on_drop(true).output().await {
                Ok(o) => account::parse_fprintd_list(&String::from_utf8_lossy(&o.stdout)),
                Err(_) => account::Fingerprints::default(),
            }
        },
        |f| m(Msg::Fingers(f)),
    )
}

fn has_fprintd_line(file: &str) -> bool {
    std::fs::read_to_string(file).is_ok_and(|t| t.lines().any(|l| !l.trim_start().starts_with('#') && l.contains("pam_fprintd.so")))
}

fn pam_fprintd_installed() -> bool {
    ["/usr/lib/security/pam_fprintd.so", "/lib/security/pam_fprintd.so", "/usr/lib64/security/pam_fprintd.so", "/lib/x86_64-linux-gnu/security/pam_fprintd.so"]
        .iter()
        .any(|p| Path::new(p).exists())
}

impl Users {
    pub fn new() -> (Users, Task<Message>) {
        let mut u = Users {
            me: None,
            others: Vec::new(),
            photos: HashMap::new(),
            name_edit: String::new(),
            fingers: None,
            finger_dialog: None,
            settings: Settings::load(),
            confirm_remove: None,
            new_name: String::new(),
            new_full: String::new(),
            new_admin: false,
            watch_until: None,
            status: None,
        };
        u.reload_users();
        u.name_edit = u.me.as_ref().map(|m| m.full_name.clone()).unwrap_or_default();
        let task = u.me.as_ref().map_or(Task::none(), |me| load_fingers(me.name.clone()));
        (u, task)
    }

    fn reload_users(&mut self) {
        let me_name = std::env::var("USER").unwrap_or_default();
        let all = account::users();
        // a new handle is a new image to iced (it flickers while it loads): keep the old one
        // unless the picture changed
        let old = std::mem::take(&mut self.photos);
        self.photos = all
            .iter()
            .filter_map(|u| {
                let bytes = std::fs::read(u.avatar()?).ok()?;
                let keep = old.get(&u.name).filter(|(b, _)| *b == bytes).cloned();
                Some((u.name.clone(), keep.unwrap_or_else(|| (bytes.clone(), image::Handle::from_bytes(bytes)))))
            })
            .collect();
        let (me, others): (Vec<User>, Vec<User>) = all.into_iter().partition(|u| u.name == me_name);
        let old_name = self.me.as_ref().map(|m| m.full_name.clone());
        self.me = me.into_iter().next();
        // keep what you're typing, unless it was the old name
        if old_name.as_deref() == Some(self.name_edit.as_str()) {
            self.name_edit = self.me.as_ref().map(|m| m.full_name.clone()).unwrap_or_default();
        }
        self.others = others;
    }

    /// Every couple of seconds: see what a terminal changed.
    pub fn tick(&mut self) -> Task<Message> {
        let Some(until) = self.watch_until else { return Task::none() };
        if Instant::now() > until {
            self.watch_until = None;
            return Task::none();
        }
        self.reload_users();
        self.me.as_ref().map_or(Task::none(), |me| load_fingers(me.name.clone()))
    }

    fn terminal(&mut self, script: &str, args: &[&str], what: &str) {
        self.status = Some(term::run(script, args).map(|()| format!("{what} in the terminal")));
        self.watch_until = Some(Instant::now() + Duration::from_secs(300));
    }

    pub fn update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::ChoosePhoto => {
                let start = Some(tern_common::home().join("Pictures"));
                return Task::perform(crate::portal::pick_image_titled("Choose your photo", start), |r| m(Msg::ChosePhoto(r)));
            }
            Msg::ChosePhoto(Ok(Some(p))) => {
                if let Some(me) = &self.me {
                    self.status = Some(account::set_my_photo(me, Some(&p)).map(|()| "Photo changed".into()));
                    self.reload_users();
                }
            }
            Msg::ChosePhoto(Ok(None)) => {}
            Msg::ChosePhoto(Err(e)) => self.status = Some(Err(format!("No file dialog: {e}"))),
            Msg::RemovePhoto => {
                if let Some(me) = &self.me {
                    self.status = Some(account::set_my_photo(me, None).map(|()| "Photo removed".into()));
                    self.reload_users();
                }
            }
            Msg::NameEdit(s) => self.name_edit = s,
            Msg::SaveName => {
                if let Some(me) = &self.me {
                    if self.name_edit.contains([':', ',', '\n']) {
                        self.status = Some(Err("A name can't have : or , in it".into()));
                    } else {
                        self.status = Some(account::set_my_name(me, &self.name_edit).map(|()| "Name changed".into()));
                        self.reload_users();
                    }
                }
            }
            Msg::ChangePassword => self.terminal("echo 'Change your password:'; passwd", &[], "Change your password"),
            Msg::Fingers(f) => self.fingers = Some(f),
            Msg::AddFinger => {
                let enrolled = self.fingers.as_ref().map(|f| f.enrolled.clone()).unwrap_or_default();
                let free = FINGERS.iter().find(|x| !enrolled.iter().any(|e| e == *x)).unwrap_or(&FINGERS[0]);
                self.finger_dialog = Some(Dialog::add(free.to_string()));
            }
            Msg::PickFinger(f) => {
                if let Some(d) = &mut self.finger_dialog {
                    d.finger = f;
                }
            }
            Msg::StartAdd => {
                if let Some(d) = &mut self.finger_dialog {
                    d.start();
                }
            }
            Msg::AddEvent(e) => {
                let done = e == crate::enroll::Event::Done;
                if let Some(d) = &mut self.finger_dialog {
                    d.event(e);
                }
                if done {
                    return self.me.as_ref().map_or(Task::none(), |me| load_fingers(me.name.clone()));
                }
            }
            // closing ends the subscription, and with it the reader session
            Msg::CloseFinger => self.finger_dialog = None,
            Msg::AskRemoveFinger(f) => self.finger_dialog = Some(Dialog::remove(f)),
            Msg::RemoveFinger => {
                if let Some(d) = &mut self.finger_dialog {
                    d.step = Step::Removing;
                    return Task::perform(crate::enroll::remove(d.finger.clone()), |r| m(Msg::FingerRemoved(r)));
                }
            }
            Msg::FingerRemoved(r) => {
                match r {
                    Ok(()) => {
                        self.finger_dialog = None;
                        self.status = Some(Ok("Fingerprint removed".into()));
                    }
                    Err(e) => {
                        if let Some(d) = &mut self.finger_dialog {
                            d.step = Step::Failed(e);
                        }
                    }
                }
                return self.me.as_ref().map_or(Task::none(), |me| load_fingers(me.name.clone()));
            }
            Msg::FingerUnlock(b) => {
                self.settings.fingerprint_unlock = b;
                self.status = Some(self.settings.save().map(|()| "Saved: the next lock screen uses it".into()).map_err(|e| e.to_string()));
            }
            Msg::PamFingerprint(file, on) => {
                let script = if on {
                    // before the first auth line, so a finger is tried first
                    "echo \"Using fingerprints in $1:\"; grep -q '^[^#]*pam_fprintd.so' \"$1\" || sudo sed -i '0,/^auth/s//auth       sufficient   pam_fprintd.so\\nauth/' \"$1\" && echo Done."
                } else {
                    "echo \"No fingerprints in $1:\"; sudo sed -i '/^[^#]*pam_fprintd\\.so/d' \"$1\" && echo Done."
                };
                self.terminal(script, &[file], if on { "Turning it on" } else { "Turning it off" });
            }
            Msg::SetAdmin(name, on) => {
                let group = account::admin_group();
                let script = if on { "echo \"Making $1 an administrator:\"; sudo gpasswd -a \"$1\" \"$2\"" } else { "echo \"Making $1 a standard user:\"; sudo gpasswd -d \"$1\" \"$2\"" };
                self.terminal(script, &[&name, group], "Changing the account type");
            }
            Msg::SetPassword(name) => self.terminal("echo \"New password for $1:\"; sudo passwd \"$1\"", &[&name], &format!("Setting {name}'s password")),
            Msg::AskRemove(n) => self.confirm_remove = n,
            Msg::Remove(name, keep_home) => {
                self.confirm_remove = None;
                let script = if keep_home { "echo \"Removing $1 (keeping their files):\"; sudo userdel \"$1\" && echo Done." } else { "echo \"Removing $1 and their home folder:\"; sudo userdel -r \"$1\" && echo Done." };
                self.terminal(script, &[&name], &format!("Removing {name}"));
            }
            Msg::NewName(s) => self.new_name = s.to_lowercase(),
            Msg::NewFull(s) => self.new_full = s,
            Msg::NewAdmin(b) => self.new_admin = b,
            Msg::AddUser => {
                let name = self.new_name.trim().to_string();
                if let Some(e) = self.new_user_problem() {
                    self.status = Some(Err(e));
                    return Task::none();
                }
                let group = if self.new_admin { account::admin_group() } else { "" };
                let full = self.new_full.trim().to_string();
                self.terminal(
                    "echo \"Adding $1:\"; if [ -n \"$3\" ]; then sudo useradd -m -c \"$2\" -G \"$3\" \"$1\"; else sudo useradd -m -c \"$2\" \"$1\"; fi && echo \"Now choose $1's password:\" && sudo passwd \"$1\" && echo Done.",
                    &[&name, &full, group],
                    &format!("Adding {name}"),
                );
                self.new_name.clear();
                self.new_full.clear();
                self.new_admin = false;
            }
        }
        Task::none()
    }

    /// Why the new user can't be added yet, if there's a reason.
    fn new_user_problem(&self) -> Option<String> {
        let n = self.new_name.trim();
        if n.is_empty() {
            Some("Type a user name".into())
        } else if !account::valid_name(n) {
            Some("User names are lower case letters, digits, - and _, starting with a letter".into())
        } else if self.others.iter().chain(self.me.iter()).any(|u| u.name == n) || std::fs::read_to_string("/etc/passwd").is_ok_and(|p| p.lines().any(|l| l.split(':').next() == Some(n))) {
            Some(format!("There is already an account called {n}"))
        } else if self.new_full.contains([':', ',', '\n']) {
            Some("A name can't have : or , in it".into())
        } else {
            None
        }
    }

    fn photo(&self, u: &User, size: f32) -> El {
        match self.photos.get(&u.name) {
            Some((_, h)) => image(h.clone()).width(size).height(size).border_radius(size / 2.0).content_fit(iced::ContentFit::Cover).into(),
            None => container(text(u.initials()).size(size * 0.38).color(ui::accent())).center_x(size).center_y(size).style(move |_| container::Style {
                background: Some(ui::surface2().into()),
                border: Border { color: ui::accent(), width: 1.5, radius: (size / 2.0).into() },
                ..Default::default()
            }).into(),
        }
    }

    /// Your name, how many fingers you've added, and how many others can log in.
    pub fn summary(&self) -> (String, usize, usize) {
        let name = self.me.as_ref().map(|m| if m.full_name.is_empty() { m.name.clone() } else { m.full_name.clone() }).unwrap_or_default();
        (name, self.fingers.as_ref().map_or(0, |f| f.enrolled.len()), self.others.len())
    }

    /// The add-or-remove-a-finger dialog, if one is open.
    pub fn dialog(&self) -> Option<El> {
        let d = self.finger_dialog.as_ref()?;
        let f = self.fingers.clone().unwrap_or_default();
        Some(d.view(&f.enrolled, f.reader.as_deref().unwrap_or("")))
    }

    /// Esc: close the dialog (true if one was open).
    pub fn close_dialog(&mut self) -> bool {
        self.finger_dialog.take().is_some()
    }

    /// While adding a finger, the reader's news.
    pub fn subscription(&self) -> iced::Subscription<Message> {
        match &self.finger_dialog {
            Some(d) if d.reading() => iced::Subscription::run_with((d.run, d.finger.clone()), |(_, f)| crate::enroll::add(f.clone())).map(|e| m(Msg::AddEvent(e))),
            _ => iced::Subscription::none(),
        }
    }

    pub fn view(&self) -> El {
        let mut body = column![].spacing(12);
        let Some(me) = &self.me else {
            return body.push(text("Couldn't find your account in /etc/passwd").color(ui::error())).into();
        };

        // You
        let who = column![
            text(me.display().to_string()).size(ui::SIZE + 5.0).color(ui::text_colour()),
            text(format!("{} · {}", me.name, if me.admin { "Administrator" } else { "Standard user" })).size(ui::SIZE - 1.0).color(ui::dim()),
            row![ui::action("Change photo…", Some(m(Msg::ChoosePhoto))), ui::action("Remove photo", self.photos.contains_key(&me.name).then(|| m(Msg::RemovePhoto)))].spacing(8),
        ]
        .spacing(6)
        .width(Length::Fill);
        let name_input = text_input("Full name", &self.name_edit).on_input(|s| m(Msg::NameEdit(s))).on_submit(m(Msg::SaveName)).width(240).padding([7, 10]).style(ui::input_style(false));
        let you = column![
            row![self.photo(me, 80.0), who].spacing(18).align_y(Alignment::Center).padding([12, 0]),
            ui::divider(),
            ui::row_with(
                "Full name",
                "Shown on the lock screen and when logging in",
                row![name_input, ui::action("Save", (self.name_edit.trim() != me.full_name).then(|| m(Msg::SaveName)))].spacing(8).align_y(Alignment::Center),
            ),
            ui::divider(),
            ui::row_with("Password", "A terminal asks for your current one", ui::action("Change password…", Some(m(Msg::ChangePassword)))),
        ];
        body = body.push(ui::section("YOUR ACCOUNT")).push(ui::card(you));

        // Fingerprints
        let fp: El = match &self.fingers {
            None => text("Looking for a fingerprint reader…").color(ui::dim()).into(),
            Some(Fingerprints { reader: None, .. }) => text("No fingerprint reader found (or fprintd isn't installed)").color(ui::dim()).into(),
            Some(f) => {
                let mut c = column![ui::row_with(
                    "Reader",
                    f.reader.as_deref().unwrap_or(""),
                    text(match f.enrolled.len() {
                        0 => "No fingers added".to_string(),
                        1 => "1 finger".to_string(),
                        n => format!("{n} fingers"),
                    })
                    .color(ui::dim()),
                )];
                for e in &f.enrolled {
                    c = c.push(ui::divider()).push(ui::row_with(&finger_name(e), "", ui::action("Remove…", Some(m(Msg::AskRemoveFinger(e.clone()))))));
                }
                if FINGERS.iter().any(|x| !f.enrolled.iter().any(|e| e == *x)) {
                    c = c.push(ui::divider()).push(ui::row_with("Add a finger", "Touch the reader a few times to save a new fingerprint", ui::action("Add a finger…", Some(m(Msg::AddFinger)))));
                }
                c = c.push(ui::divider()).push(ui::toggle_row(
                    "Unlock the screen",
                    "Tern's lock screen takes your finger as well as your password",
                    self.settings.fingerprint_unlock,
                    |b| m(Msg::FingerUnlock(b)),
                ));
                if pam_fprintd_installed() {
                    for (file, title, hint) in PAM_FILES {
                        if Path::new(file).exists() {
                            c = c.push(ui::divider()).push(ui::toggle_row(title, hint, has_fprintd_line(file), move |b| m(Msg::PamFingerprint(file, b))));
                        }
                    }
                }
                c.into()
            }
        };
        body = body.push(ui::section("FINGERPRINT")).push(ui::card(fp));

        // Everyone else
        let mut others = column![];
        if self.others.is_empty() {
            others = others.push(ui::row_with("Only you", "Add someone below", text("")));
        }
        for (i, u) in self.others.iter().enumerate() {
            if i > 0 {
                others = others.push(ui::divider());
            }
            let info = column![
                text(u.display().to_string()).color(ui::text_colour()),
                text(format!("{} · {}", u.name, if u.admin { "Administrator" } else { "Standard user" })).size(ui::SIZE - 2.0).color(ui::dim()),
            ]
            .spacing(2)
            .width(Length::Fill);
            let actions: El = if self.confirm_remove.as_deref() == Some(&u.name) {
                row![
                    text(format!("Remove {}?", u.name)).color(ui::error()),
                    ui::action("Keep files", Some(m(Msg::Remove(u.name.clone(), true)))),
                    ui::action("Delete files too", Some(m(Msg::Remove(u.name.clone(), false)))),
                    ui::action("Cancel", Some(m(Msg::AskRemove(None)))),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            } else {
                row![
                    ui::action(if u.admin { "Make standard" } else { "Make admin" }, Some(m(Msg::SetAdmin(u.name.clone(), !u.admin)))),
                    ui::action("Password…", Some(m(Msg::SetPassword(u.name.clone())))),
                    ui::action("Remove…", Some(m(Msg::AskRemove(Some(u.name.clone()))))),
                ]
                .spacing(8)
                .into()
            };
            others = others.push(row![self.photo(u, 40.0), info, actions].spacing(12).align_y(Alignment::Center).padding([10, 0]));
        }
        body = body.push(ui::section("OTHER USERS")).push(ui::card(others));

        // Add someone
        let bad_name = !self.new_name.is_empty() && !account::valid_name(self.new_name.trim());
        let add = column![
            ui::row_with(
                "User name",
                "For logging in: lower case, no spaces",
                text_input("e.g. sam", &self.new_name).on_input(|s| m(Msg::NewName(s))).on_submit(m(Msg::AddUser)).width(240).padding([7, 10]).style(ui::input_style(bad_name)),
            ),
            ui::divider(),
            ui::row_with("Full name", "Optional", text_input("e.g. Sam Smith", &self.new_full).on_input(|s| m(Msg::NewFull(s))).on_submit(m(Msg::AddUser)).width(240).padding([7, 10]).style(ui::input_style(false))),
            ui::divider(),
            ui::toggle_row("Administrator", "Can use sudo and change the system", self.new_admin, |b| m(Msg::NewAdmin(b))),
            ui::divider(),
            ui::row_with("", "A terminal asks for your password, then theirs", ui::action("Add user…", self.new_user_problem().is_none().then(|| m(Msg::AddUser)))),
        ];
        body = body.push(ui::section("ADD A USER")).push(ui::card(add));

        match &self.status {
            Some(Ok(s)) => body = body.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Err(e)) => body = body.push(text(e.clone()).color(ui::error())),
            None => {}
        }
        body.push(text("New users get a home folder and can log in straight away. Only you can set your own photo here.").size(ui::SIZE - 2.0).color(ui::dim())).into()
    }
}

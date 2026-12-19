//! The Power page: what happens when you leave the computer idle (on AC and on battery), the
//! battery's charge limit and low level, and power profiles. The same settings as
//! DankMaterialShell's, read from it until changed here. Saved in `~/.config/tern/power.toml`;
//! tern-shell acts on them.

use iced::widget::{column, row, text};
use iced::{Alignment, Length};
use tern_common::power::{self, Idle, Power, SuspendBehavior, TIMEOUTS};

use crate::Message;
use crate::ui::{self, El};

/// A timeout in the pick list, shown in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeout(pub u32);

impl std::fmt::Display for Timeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&power::timeout_name(self.0))
    }
}

/// A power profile choice ("" leaves it alone).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile(pub String);

impl std::fmt::Display for Profile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0.as_str() {
            "" => "Don't change",
            "power-saver" => "Power saver",
            "balanced" => "Balanced",
            "performance" => "Performance",
            other => other,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Lock,
    MonitorsOff,
    AfterLock,
    Suspend,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Show the AC (false) or battery (true) timeouts.
    Source(bool),
    Timeout(Field, Timeout),
    Behavior(SuspendBehavior),
    LockBeforeSuspend(bool),
    /// Sliders: saved on release.
    ChargeLimit(f32),
    LowThreshold(f32),
    Save,
    ApplyChargeLimit,
    AutoSaver(bool),
    AcProfile(Profile),
    BatteryProfile(Profile),
    /// Set a brightness on battery (true) or AC (false), or not; the level (saved on release).
    BrightnessOn(bool, bool),
    Brightness(bool, f32),
}

fn m(msg: Msg) -> Message {
    Message::Power(msg)
}

pub struct PowerPage {
    cfg: Power,
    /// Editing the battery timeouts (else AC).
    battery_tab: bool,
    has_battery: bool,
    /// Hibernate and suspend-then-hibernate work here.
    can_hibernate: bool,
    status: Option<Result<String, String>>,
    /// There's a backlight to set (a laptop's screen).
    has_backlight: bool,
}

/// The screen's brightness now, in percent.
fn backlight_now() -> Option<u8> {
    let dev = std::fs::read_dir("/sys/class/backlight").ok()?.next()?.ok()?;
    let read = |f: &str| std::fs::read_to_string(dev.path().join(f)).ok()?.trim().parse::<u64>().ok();
    let (cur, max) = (read("brightness")?, read("max_brightness")?);
    Some((cur * 100 / max.max(1)).clamp(1, 100) as u8)
}

/// logind says this computer can hibernate.
fn can_hibernate() -> bool {
    std::process::Command::new("busctl")
        .args(["call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "CanHibernate"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("\"yes\""))
}

impl PowerPage {
    /// Seconds to lock, displays off and suspend for the tab shown, and whether it's battery's.
    pub fn idle_now(&self) -> ((u32, u32, u32), bool) {
        let i = self.cfg.idle(self.battery_tab);
        ((i.lock, i.monitors_off, i.suspend), self.battery_tab)
    }

    pub fn new() -> PowerPage {
        let has_battery = power::has_battery();
        PowerPage { cfg: Power::load(), battery_tab: has_battery && power::on_battery(), has_battery, can_hibernate: can_hibernate(), status: None, has_backlight: backlight_now().is_some() }
    }

    fn brightness_mut(&mut self, battery: bool) -> &mut u8 {
        if battery { &mut self.cfg.battery_brightness } else { &mut self.cfg.ac_brightness }
    }

    fn idle_mut(&mut self) -> &mut Idle {
        if self.battery_tab { &mut self.cfg.battery } else { &mut self.cfg.ac }
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Source(b) => {
                self.battery_tab = b;
                return;
            }
            Msg::Timeout(f, Timeout(s)) => {
                let i = self.idle_mut();
                match f {
                    Field::Lock => i.lock = s,
                    Field::MonitorsOff => i.monitors_off = s,
                    Field::AfterLock => i.monitors_off_after_lock = s,
                    Field::Suspend => i.suspend = s,
                }
            }
            Msg::Behavior(b) => self.idle_mut().suspend_behavior = b,
            Msg::LockBeforeSuspend(b) => self.cfg.lock_before_suspend = b,
            Msg::ChargeLimit(v) => {
                self.cfg.charge_limit = v.round().clamp(50.0, 100.0) as u8;
                return;
            }
            Msg::LowThreshold(v) => {
                self.cfg.low_threshold = v.round().clamp(5.0, 40.0) as u8;
                return;
            }
            Msg::Save => {}
            Msg::ApplyChargeLimit => {
                self.status = Some(apply_charge_limit(self.cfg.charge_limit));
                // saved too, so the limit shown is the one you chose
            }
            Msg::AutoSaver(b) => self.cfg.auto_power_saver = b,
            Msg::AcProfile(p) => self.cfg.ac_profile = p.0,
            Msg::BatteryProfile(p) => self.cfg.battery_profile = p.0,
            Msg::BrightnessOn(battery, on) => {
                // starting from the brightness now
                let v = if on { backlight_now().unwrap_or(if battery { 50 } else { 80 }) } else { 0 };
                *self.brightness_mut(battery) = v;
            }
            Msg::Brightness(battery, v) => {
                *self.brightness_mut(battery) = v.round().clamp(1.0, 100.0) as u8;
                return;
            }
        }
        match self.cfg.save() {
            Ok(()) => {
                if !matches!(self.status, Some(Ok(ref s)) if s.starts_with("A terminal")) {
                    self.status = Some(Ok("Saved: tern-shell uses it straight away".into()));
                }
            }
            Err(e) => self.status = Some(Err(format!("Couldn't save {}: {e}", power::path().display()))),
        }
    }

    pub fn view(&self) -> El {
        let c = &self.cfg;
        let i = if self.battery_tab { &c.battery } else { &c.ac };
        let opts: Vec<Timeout> = TIMEOUTS.iter().map(|s| Timeout(*s)).collect();
        let pick = |title: &str, hint: &str, v: u32, f: Field| {
            let mut opts = opts.clone();
            if !opts.contains(&Timeout(v)) {
                opts.push(Timeout(v));
                opts.sort_by_key(|t| t.0);
            }
            ui::row_with(title, hint, ui::pick(opts, Some(Timeout(v)), move |t| m(Msg::Timeout(f, t)), 200.0, ui::font()))
        };

        let mut idle = column![];
        if self.has_battery {
            idle = idle
                .push(ui::choice(
                    "Power source",
                    "Different timeouts when plugged in and on battery",
                    vec![("Plugged in", !self.battery_tab, m(Msg::Source(false))), ("On battery", self.battery_tab, m(Msg::Source(true)))],
                ))
                .push(ui::divider());
        }
        idle = idle
            .push(pick("Lock after", "Lock the screen when you've been away this long", i.lock, Field::Lock))
            .push(ui::divider())
            .push(pick("Turn off displays after", "", i.monitors_off, Field::MonitorsOff))
            .push(ui::divider())
            .push(pick("Turn off displays after locking", "Once the screen is locked", i.monitors_off_after_lock, Field::AfterLock))
            .push(ui::divider())
            .push(pick("Suspend after", "", i.suspend, Field::Suspend));
        if self.can_hibernate {
            idle = idle.push(ui::divider()).push(ui::row_with(
                "When suspending",
                "Hibernate saves to disk and uses no power; suspend then hibernate does both, hibernating later",
                ui::pick(SuspendBehavior::ALL.to_vec().into_iter().map(Behavior).collect(), Some(Behavior(i.suspend_behavior)), |b: Behavior| m(Msg::Behavior(b.0)), 220.0, ui::font()),
            ));
        }
        idle = idle.push(ui::divider()).push(ui::toggle_row(
            "Lock before suspend",
            "Also when the lid closes or another program suspends",
            c.lock_before_suspend,
            |b| m(Msg::LockBeforeSuspend(b)),
        ));

        let mut body = column![].spacing(12);
        if !Power::saved() {
            body = body.push(
                text("Showing your DankMaterialShell settings (or the defaults). Changing anything saves them for Tern.").size(ui::SIZE - 1.0).color(ui::dim()),
            );
        }
        body = body
            .push(ui::section("WHEN IDLE"))
            .push(ui::card(idle))
            .push(text("Apps that keep the screen on, like a playing video, hold these off.").size(ui::SIZE - 2.0).color(ui::dim()));

        if self.has_battery {
            let hw = power::hardware_charge_limit();
            let file = power::charge_limit_file();
            let hint = match (&file, hw) {
                (None, _) => "This battery has no charge limit setting".to_string(),
                (Some(_), Some(h)) if h == c.charge_limit => format!("The battery stops charging at {h}% now"),
                (Some(_), Some(h)) => format!("The battery stops at {h}% now; apply to change it"),
                (Some(_), None) => "Apply to set it on the battery".to_string(),
            };
            let mut battery = column![ui::slider_row("Charge limit", c.charge_limit as u32, 50.0..=100.0, " %", |x| m(Msg::ChargeLimit(x)), m(Msg::Save))];
            battery = battery.push(
                row![
                    text(hint).size(ui::SIZE - 2.0).color(ui::dim()).width(Length::Fill),
                    ui::action("Apply to battery", (file.is_some() && hw != Some(c.charge_limit)).then(|| m(Msg::ApplyChargeLimit))),
                ]
                .spacing(12)
                .align_y(Alignment::Center)
                .padding(iced::Padding { bottom: 10.0, ..Default::default() }),
            );
            battery = battery
                .push(ui::divider())
                .push(ui::slider_row("Low battery", c.low_threshold as u32, 5.0..=40.0, " %", |x| m(Msg::LowThreshold(x)), m(Msg::Save)))
                .push(text("Below this the bar's battery turns red").size(ui::SIZE - 2.0).color(ui::dim()))
                .push(ui::divider())
                .push(ui::toggle_row("Power saver when low", "Switch to the power saver profile at the low battery level", c.auto_power_saver, |b| m(Msg::AutoSaver(b))));
            body = body.push(ui::section("BATTERY")).push(ui::card(battery));
        }

        let profiles: Vec<Profile> = std::iter::once(String::new()).chain(power::PROFILES.iter().map(|s| s.to_string())).map(Profile).collect();
        let mut prof = column![ui::row_with(
            "On AC power",
            "Switch to this profile when plugged in",
            ui::pick(profiles.clone(), Some(Profile(c.ac_profile.clone())), |p| m(Msg::AcProfile(p)), 200.0, ui::font()),
        )];
        if self.has_battery {
            prof = prof.push(ui::divider()).push(ui::row_with(
                "On battery",
                "Switch to this profile when unplugged",
                ui::pick(profiles, Some(Profile(c.battery_profile.clone())), |p| m(Msg::BatteryProfile(p)), 200.0, ui::font()),
            ));
        }
        body = body.push(ui::section("POWER PROFILES")).push(ui::card(prof));

        if self.has_backlight {
            // a switch for each power source, and its level under it when on
            let source = |battery: bool, title: &str, hint: &str| {
                let v = if battery { c.battery_brightness } else { c.ac_brightness };
                let mut col = column![ui::toggle_row(title, hint, v > 0, move |on| m(Msg::BrightnessOn(battery, on)))];
                if v > 0 {
                    col = col.push(
                        iced::widget::container(ui::slider_row("Brightness", v as u32, 1.0..=100.0, " %", move |x| m(Msg::Brightness(battery, x)), m(Msg::Save)))
                            .padding(iced::Padding { bottom: 6.0, ..Default::default() }),
                    );
                }
                col
            };
            let mut bright = column![source(false, "On AC power", "Set the screen to this brightness when plugged in")];
            if self.has_battery {
                bright = bright.push(ui::divider()).push(source(true, "On battery", "Set the screen to this brightness when unplugged"));
            }
            body = body
                .push(ui::section("SCREEN BRIGHTNESS"))
                .push(ui::card(bright))
                .push(text("Also set when you log in. You can still change it from the side panel or the brightness keys.").size(ui::SIZE - 2.0).color(ui::dim()));
        }

        match &self.status {
            Some(Ok(s)) => body = body.push(text(s.clone()).size(ui::SIZE - 1.0).color(ui::dim())),
            Some(Err(e)) => body = body.push(text(e.clone()).color(ui::error())),
            None => {}
        }
        body.push(text(format!("Saved in {}", power::path().display())).font(ui::mono()).size(ui::SIZE - 2.0).color(ui::dim())).into()
    }
}

/// What suspending does, for the pick list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Behavior(pub SuspendBehavior);

impl std::fmt::Display for Behavior {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.name())
    }
}

/// Set the battery's charge limit. The file belongs to root, so a terminal asks for your
/// password (sudo); there is no polkit agent in the Tern session to ask instead.
fn apply_charge_limit(limit: u8) -> Result<String, String> {
    let file = power::charge_limit_file().ok_or("This battery has no charge limit setting")?;
    let script = format!(
        "echo 'Setting the battery charge limit to {limit}% (needs your password):'; echo {limit} | sudo tee {} >/dev/null && echo 'Done.' || echo 'It did not work.'; printf 'Press Enter to close. '; read x",
        file.display()
    );
    let term = tern_common::home().join(".local/bin/tern-terminal");
    let term = if term.exists() { term.display().to_string() } else { "alacritty".into() };
    std::process::Command::new(term).args(["-e", "sh", "-c", &script]).spawn().map_err(|e| format!("Couldn't open a terminal: {e}"))?;
    Ok("A terminal is asking for your password to set the limit".into())
}

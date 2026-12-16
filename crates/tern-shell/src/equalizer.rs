//! Runs Tern's equalizer (tern_common::equalizer) while the Sound page has it on: a pipewire
//! process hosting the filter-chain, started with the saved bands. The Sound page changes the
//! bands of the running one itself; this only starts and stops it.

use std::process::{Child, Command, Stdio};

use tern_common::equalizer;

use crate::config::Config;

#[derive(Default)]
pub struct Equalizer {
    child: Option<Child>,
    /// When it was last started: one that keeps exiting is tried once a minute.
    started: Option<std::time::Instant>,
}

impl Equalizer {
    /// Start or stop it to match the settings. Cheap when nothing changed.
    pub fn apply(&mut self, cfg: &Config) {
        if let Some(c) = &mut self.child
            && !matches!(c.try_wait(), Ok(None))
        {
            self.child = None;
        }
        if !cfg.eq_on {
            self.stop();
            return;
        }
        let retry_wait = self.started.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(60));
        if self.child.is_some() || retry_wait {
            return;
        }
        let path = equalizer::conf_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, equalizer::conf(&equalizer::bands(&cfg.eq_gains))) {
            eprintln!("equalizer: couldn't write {}: {e}", path.display());
            return;
        }
        // one left by an earlier tern-shell (restarted in place) would be a second equalizer
        kill_strays();
        self.started = Some(std::time::Instant::now());
        match Command::new("pipewire").arg("-c").arg(&path).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            Ok(c) => self.child = Some(c),
            Err(e) => eprintln!("equalizer: couldn't start pipewire ({e})"),
        }
    }

    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if self.started.take().is_some() {
            kill_strays();
        }
    }
}

impl Drop for Equalizer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn kill_strays() {
    let path = equalizer::conf_path();
    let _ = Command::new("pkill").args(["-u", &std::env::var("USER").unwrap_or_default(), "-f", &format!("pipewire -c {}", path.display())]).status();
}

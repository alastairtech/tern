//! Tern's polkit authentication agent: when an app asks to do something that needs an
//! administrator (pkexec, a disk tool, changing the time zone…), polkit asks the agent, which shows
//! a password dialog. The password itself is checked by polkit's helper (with PAM, so a
//! fingerprint works too), which the agent talks to over polkit's socket, or by running the
//! setuid helper on systems without the socket.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use iced::futures::SinkExt;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};
use zbus::zvariant::{OwnedValue, Value};

const AUTHORITY: &str = "org.freedesktop.PolicyKit1";
const AUTHORITY_PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AGENT_PATH: &str = "/org/tern/PolicyKit1/AuthenticationAgent";
const HELPER_SOCKET: &str = "/run/polkit/agent-helper.socket";
const HELPER: &[&str] = &["/usr/lib/polkit-1/polkit-agent-helper-1", "/usr/libexec/polkit-agent-helper-1", "/usr/lib/policykit-1/polkit-agent-helper-1"];

/// Someone who can say yes: polkit offers the users (and groups' members) that may.
#[derive(Debug, Clone, PartialEq)]
pub struct User {
    pub uid: u32,
    pub name: String,
    /// Their full name, if set.
    pub real: String,
}

impl User {
    pub fn label(&self) -> String {
        if self.real.is_empty() || self.real == self.name { self.name.clone() } else { format!("{} ({})", self.real, self.name) }
    }
}

/// An app asking for permission.
#[derive(Debug, Clone)]
pub struct Request {
    pub cookie: String,
    pub action: String,
    /// What it wants to do, in polkit's words.
    pub message: String,
    /// Who can authenticate, you first when you can.
    pub users: Vec<User>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Agent),
    Begin(Request),
    /// polkit took a request back (the app went away or it timed out).
    Cancel(String),
    Unavailable(String),
}

/// For telling polkit how a request ended.
#[derive(Clone, Default)]
pub struct Agent {
    waiting: Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>,
}

impl std::fmt::Debug for Agent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Agent")
    }
}

impl Agent {
    /// The request is over: authenticated (the helper has told polkit) or given up.
    pub fn finish(&self, cookie: &str, ok: bool) {
        if let Some(tx) = self.waiting.lock().unwrap().remove(cookie) {
            let _ = tx.send(ok);
        }
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
enum PkError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Cancelled(String),
}

struct Server {
    agent: Agent,
    tx: mpsc::UnboundedSender<Event>,
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Server {
    /// Answered only once the dialog is done.
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        _icon_name: String,
        _details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> Result<(), PkError> {
        let (tx, rx) = oneshot::channel();
        self.agent.waiting.lock().unwrap().insert(cookie.clone(), tx);
        let users = users(&identities, &passwd(), &groups(), uid());
        if users.is_empty() {
            self.agent.waiting.lock().unwrap().remove(&cookie);
            return Err(PkError::Cancelled("no one here can authenticate".into()));
        }
        let _ = self.tx.send(Event::Begin(Request { cookie, action: action_id, message, users }));
        match rx.await {
            Ok(true) => Ok(()),
            _ => Err(PkError::Cancelled("dismissed".into())),
        }
    }

    async fn cancel_authentication(&self, cookie: String) {
        self.agent.finish(&cookie, false);
        let _ = self.tx.send(Event::Cancel(cookie));
    }
}

/// Our uid (from /proc: no libc here).
fn uid() -> u32 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find_map(|l| l.strip_prefix("Uid:")?.split_whitespace().next()?.parse().ok()))
        .unwrap_or(u32::MAX)
}

/// /etc/passwd: uid → (name, full name).
fn passwd() -> HashMap<u32, (String, String)> {
    let text = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            let real = f.get(4)?.split(',').next().unwrap_or("").to_string();
            Some((f.get(2)?.parse().ok()?, (f[0].to_string(), real)))
        })
        .collect()
}

/// /etc/group: gid → member names.
fn groups() -> HashMap<u32, Vec<String>> {
    let text = std::fs::read_to_string("/etc/group").unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            Some((f.get(2)?.parse().ok()?, f.get(3)?.split(',').filter(|m| !m.is_empty()).map(str::to_string).collect()))
        })
        .collect()
}

/// The users polkit's identities stand for, you first, without repeats.
fn users(identities: &[(String, HashMap<String, OwnedValue>)], passwd: &HashMap<u32, (String, String)>, groups: &HashMap<u32, Vec<String>>, me: u32) -> Vec<User> {
    let num = |d: &HashMap<String, OwnedValue>, k: &str| d.get(k).and_then(|v| u32::try_from(&**v).ok().or_else(|| i32::try_from(&**v).ok().map(|i| i as u32)));
    let mut uids: Vec<u32> = Vec::new();
    for (kind, d) in identities {
        match kind.as_str() {
            "unix-user" => uids.extend(num(d, "uid")),
            "unix-group" => {
                for m in num(d, "gid").and_then(|g| groups.get(&g)).into_iter().flatten() {
                    uids.extend(passwd.iter().find(|(_, (n, _))| n == m).map(|(u, _)| *u));
                }
            }
            _ => {}
        }
    }
    let mut out: Vec<User> = Vec::new();
    for u in uids {
        if out.iter().any(|o| o.uid == u) {
            continue;
        }
        let (name, real) = passwd.get(&u).cloned().unwrap_or_else(|| (u.to_string(), String::new()));
        out.push(User { uid: u, name, real });
    }
    if let Some(i) = out.iter().position(|u| u.uid == me) {
        let you = out.remove(i);
        out.insert(0, you);
    }
    out
}

/// The sessions to register for: the one we were started in, then the one polkit puts us in
/// (a systemd user service, like tern-shell, may be counted in the user manager's session).
async fn sessions(system: &zbus::Connection) -> Vec<String> {
    let mut out: Vec<String> = std::env::var("XDG_SESSION_ID").ok().filter(|s| !s.is_empty()).into_iter().collect();
    if let Ok(p) = zbus::Proxy::new(system, "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager").await {
        if let Ok(path) = p.call::<_, _, zbus::zvariant::OwnedObjectPath>("GetSessionByPID", &(std::process::id(),)).await {
            if let Ok(s) = zbus::Proxy::new(system, "org.freedesktop.login1", path, "org.freedesktop.login1.Session").await {
                if let Ok(id) = s.get_property::<String>("Id").await {
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
        }
    }
    out
}

pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(16, async |mut out| {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let agent = Agent::default();
        let conn = async {
            let conn = zbus::connection::Builder::system()?.serve_at(AGENT_PATH, Server { agent: agent.clone(), tx })?.build().await?;
            let authority = zbus::Proxy::new(&conn, AUTHORITY, AUTHORITY_PATH, "org.freedesktop.PolicyKit1.Authority").await?;
            let locale = std::env::var("LANG").unwrap_or_else(|_| "C".into());
            let mut last = zbus::Error::Failure("no login session".into());
            for id in sessions(&conn).await {
                let subject = ("unix-session", HashMap::from([("session-id", Value::from(id.as_str()))]));
                match authority.call_method("RegisterAuthenticationAgent", &(subject, locale.as_str(), AGENT_PATH)).await {
                    Ok(_) => return Ok(conn),
                    Err(e) => last = e,
                }
            }
            Err(last)
        }
        .await;
        let conn = match conn {
            Ok(c) => c,
            Err(e) => {
                let _ = out.send(Event::Unavailable(format!("couldn't register with polkit ({e})"))).await;
                return;
            }
        };
        let _ = out.send(Event::Ready(agent)).await;
        while let Some(ev) = rx.recv().await {
            if out.send(ev).await.is_err() {
                break;
            }
        }
        drop(conn);
    })
}

// --- checking the password ------------------------------------------------------------------

/// What polkit's helper says while it checks.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// It wants an answer: the password (hidden) or something to show as typed.
    Prompt { text: String, echo: bool },
    /// Something to show (such as "Place your finger on the reader").
    Info(String),
    Error(String),
    /// Finished: authenticated or not.
    Done(bool),
}

/// For answering the helper's prompts. Dropping it stops the check.
#[derive(Debug, Clone)]
pub struct Session(mpsc::UnboundedSender<String>);

impl Session {
    pub fn answer(&self, text: String) {
        let _ = self.0.send(text);
    }
}

/// Start checking `user` for the request `cookie`.
pub fn authenticate(user: String, cookie: String) -> (Session, impl iced::futures::Stream<Item = Step>) {
    let (answers_tx, answers) = mpsc::unbounded_channel::<String>();
    let steps = iced::stream::channel(8, async move |mut out| {
        let done = match helper(&user, &cookie, answers, &mut out).await {
            Ok(ok) => ok,
            Err(e) => {
                let _ = out.send(Step::Error(format!("Couldn't reach polkit's helper ({e})"))).await;
                false
            }
        };
        let _ = out.send(Step::Done(done)).await;
    });
    (Session(answers_tx), steps)
}

type Reader = Box<dyn tokio::io::AsyncRead + Unpin + Send>;
type Writer = Box<dyn tokio::io::AsyncWrite + Unpin + Send>;

/// Run the helper's conversation; true when it says SUCCESS.
async fn helper(user: &str, cookie: &str, mut answers: mpsc::UnboundedReceiver<String>, out: &mut iced::futures::channel::mpsc::Sender<Step>) -> std::io::Result<bool> {
    // the socket (polkit 126 and later), else the setuid helper, which takes the user as its
    // argument and the cookie on its input
    let (reader, mut writer, _child): (Reader, Writer, Option<tokio::process::Child>) = match tokio::net::UnixStream::connect(HELPER_SOCKET).await {
        Ok(s) => {
            let (r, mut w) = s.into_split();
            w.write_all(format!("{user}\n").as_bytes()).await?;
            (Box::new(r), Box::new(w), None)
        }
        Err(_) => {
            let path = HELPER.iter().find(|p| std::path::Path::new(p).exists()).ok_or_else(|| std::io::Error::other("no polkit-agent-helper-1"))?;
            let mut child = tokio::process::Command::new(path)
                .arg(user)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .kill_on_drop(true)
                .spawn()?;
            let (r, w) = (child.stdout.take().unwrap(), child.stdin.take().unwrap());
            (Box::new(r), Box::new(w), Some(child))
        }
    };
    writer.write_all(format!("{cookie}\n").as_bytes()).await?;
    let mut lines = BufReader::new(reader).lines();
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else { return Ok(false) };
                let step = match parse(&line) {
                    Some(Step::Done(ok)) => return Ok(ok),
                    Some(s) => s,
                    None => continue,
                };
                if out.send(step).await.is_err() {
                    return Ok(false);
                }
            }
            answer = answers.recv() => {
                // the dialog is gone: stop (closing the connection ends the helper)
                let Some(mut a) = answer else { return Ok(false) };
                a.push('\n');
                let sent = writer.write_all(a.as_bytes()).await;
                // don't leave the password lying in memory longer than needed
                a.clear();
                sent?;
            }
        }
    }
}

fn parse(line: &str) -> Option<Step> {
    let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
    Some(match kind {
        "PAM_PROMPT_ECHO_OFF" => Step::Prompt { text: rest.to_string(), echo: false },
        "PAM_PROMPT_ECHO_ON" => Step::Prompt { text: rest.to_string(), echo: true },
        "PAM_ERROR_MSG" => Step::Error(rest.to_string()),
        "PAM_TEXT_INFO" => Step::Info(rest.to_string()),
        "SUCCESS" => Step::Done(true),
        "FAILURE" => Step::Done(false),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_helper() {
        assert_eq!(parse("PAM_PROMPT_ECHO_OFF Password: "), Some(Step::Prompt { text: "Password: ".into(), echo: false }));
        assert_eq!(parse("PAM_TEXT_INFO Place your finger"), Some(Step::Info("Place your finger".into())));
        assert_eq!(parse("SUCCESS"), Some(Step::Done(true)));
        assert_eq!(parse("FAILURE"), Some(Step::Done(false)));
        assert_eq!(parse("noise"), None);
    }

    #[test]
    fn picks_who_can_authenticate() {
        let passwd = HashMap::from([(0, ("root".to_string(), String::new())), (1000, ("sam".to_string(), "Sam Rivers".to_string())), (1001, ("kim".to_string(), String::new()))]);
        let groups = HashMap::from([(998, vec!["kim".to_string(), "sam".to_string()])]);
        let ids = vec![
            ("unix-user".to_string(), HashMap::from([("uid".to_string(), OwnedValue::from(0u32))])),
            ("unix-group".to_string(), HashMap::from([("gid".to_string(), OwnedValue::from(998u32))])),
        ];
        let us = users(&ids, &passwd, &groups, 1000);
        assert_eq!(us.iter().map(|u| u.uid).collect::<Vec<_>>(), [1000, 0, 1001]);
        assert_eq!(us[0].label(), "Sam Rivers (sam)");
        assert_eq!(us[1].label(), "root");
    }
}

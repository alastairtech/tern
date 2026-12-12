//! greetd's protocol: JSON messages over the socket in $GREETD_SOCK, each after its length as a
//! 32-bit number in the machine's byte order. One request, one reply, in turn.
//!
//! A login: `create_session` (the user name) → greetd answers with PAM's questions
//! (`auth_message`: a password to ask for, or a line to show) and each gets
//! `post_auth_message_response` → `success` once PAM is satisfied → `start_session` (the command)
//! → `success`, and the greeter exits for the session to start.
//!
//! Without $GREETD_SOCK (`tern-greeter --demo`), a stand-in answers: any password but "wrong"
//! logs in.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::Mutex;

use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthKind {
    /// Ask for something and show it as typed.
    Visible,
    /// Ask for something hidden: the password.
    Secret,
    /// A line to show (the fingerprint reader is waiting, say).
    Info,
    /// A problem to show.
    Error,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply {
    Success,
    Error {
        /// "auth_error" for a wrong password, else "error".
        error_type: String,
        description: String,
    },
    AuthMessage {
        auth_message_type: AuthKind,
        auth_message: String,
    },
}

pub struct Greetd {
    /// None: the demo's stand-in.
    sock: Option<Mutex<UnixStream>>,
    demo_asked: Mutex<bool>,
}

impl Greetd {
    /// greetd's socket, or the demo's stand-in without one.
    pub fn connect(demo: bool) -> Result<Greetd, String> {
        let sock = match std::env::var_os("GREETD_SOCK") {
            Some(path) if !demo => Some(Mutex::new(UnixStream::connect(path).map_err(|e| format!("Couldn't reach greetd: {e}"))?)),
            _ => None,
        };
        Ok(Greetd { sock, demo_asked: Mutex::new(false) })
    }

    pub fn is_demo(&self) -> bool {
        self.sock.is_none()
    }

    pub fn create_session(&self, user: &str) -> Result<Reply, String> {
        self.send(json!({"type": "create_session", "username": user}))
    }

    /// The answer to PAM's question; `None` for a line that was only shown.
    pub fn respond(&self, answer: Option<&str>) -> Result<Reply, String> {
        self.send(json!({"type": "post_auth_message_response", "response": answer}))
    }

    pub fn start_session(&self, cmd: &[String], env: &[String]) -> Result<Reply, String> {
        self.send(json!({"type": "start_session", "cmd": cmd, "env": env}))
    }

    pub fn cancel(&self) -> Result<Reply, String> {
        self.send(json!({"type": "cancel_session"}))
    }

    fn send(&self, req: serde_json::Value) -> Result<Reply, String> {
        let Some(sock) = &self.sock else { return Ok(self.demo(&req)) };
        let mut s = sock.lock().map_err(|_| "greetd connection broken".to_string())?;
        let body = serde_json::to_vec(&req).map_err(|e| e.to_string())?;
        s.write_all(&(body.len() as u32).to_ne_bytes()).map_err(|e| e.to_string())?;
        s.write_all(&body).map_err(|e| e.to_string())?;
        let mut len = [0u8; 4];
        s.read_exact(&mut len).map_err(|e| format!("greetd went away: {e}"))?;
        let mut buf = vec![0u8; u32::from_ne_bytes(len) as usize];
        s.read_exact(&mut buf).map_err(|e| e.to_string())?;
        parse(&buf)
    }

    /// What greetd would say, near enough to try the screens out.
    fn demo(&self, req: &serde_json::Value) -> Reply {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut asked = self.demo_asked.lock().unwrap();
        match req["type"].as_str() {
            Some("create_session") => {
                *asked = true;
                Reply::AuthMessage { auth_message_type: AuthKind::Secret, auth_message: "Password: ".into() }
            }
            Some("post_auth_message_response") if req["response"] == "wrong" => {
                Reply::Error { error_type: "auth_error".into(), description: "Authentication failure".into() }
            }
            Some("start_session") => {
                eprintln!("tern-greeter (demo): would start {}", req["cmd"]);
                Reply::Success
            }
            _ => Reply::Success,
        }
    }
}

pub fn parse(buf: &[u8]) -> Result<Reply, String> {
    serde_json::from_slice(buf).map_err(|e| format!("greetd said something unexpected: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_replies() {
        assert_eq!(parse(br#"{"type":"success"}"#).unwrap(), Reply::Success);
        assert_eq!(
            parse(br#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#).unwrap(),
            Reply::AuthMessage { auth_message_type: AuthKind::Secret, auth_message: "Password: ".into() }
        );
        assert!(matches!(parse(br#"{"type":"error","error_type":"auth_error","description":"nope"}"#).unwrap(), Reply::Error { error_type, .. } if error_type == "auth_error"));
    }

    #[test]
    fn demo_logs_in() {
        let g = Greetd { sock: None, demo_asked: Mutex::new(false) };
        assert!(matches!(g.create_session("sam").unwrap(), Reply::AuthMessage { auth_message_type: AuthKind::Secret, .. }));
        assert!(matches!(g.respond(Some("wrong")).unwrap(), Reply::Error { .. }));
        assert_eq!(g.respond(Some("right")).unwrap(), Reply::Success);
    }
}

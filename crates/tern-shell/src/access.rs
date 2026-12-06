//! Tern's permission prompts: xdg-desktop-portal asks its Access backend whenever a sandboxed
//! (Flatpak) app wants something it hasn't been allowed yet, such as the camera, your location or
//! a screenshot. With `org.freedesktop.impl.portal.Access=tern` in the portals config (Settings →
//! Privacy sets it), that backend is this: the shell shows the question, and the portal stores the
//! answer, which the Privacy page lists and can change.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::futures::SinkExt;
use tokio::sync::{mpsc, oneshot};
use zbus::object_server::ObjectServer;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

/// The name the portal config's `tern` stands for (session/tern.portal).
pub const NAME: &str = "org.freedesktop.impl.portal.desktop.tern";
const PATH: &str = "/org/freedesktop/portal/desktop";

/// Granted, denied (the user said no or closed it), or ended another way (the app went away).
pub const GRANTED: u32 = 0;
pub const DENIED: u32 = 1;
const ENDED: u32 = 2;

/// A checkbox (no options) or a pick from options, as the portal offers them.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub id: String,
    pub label: String,
    /// (id, label); empty for a checkbox, whose value is "true" or "false".
    pub options: Vec<(String, String)>,
    pub value: String,
}

/// A question for the user.
#[derive(Debug, Clone)]
pub struct Ask {
    pub id: u64,
    /// The asking app's id (a Flatpak's), empty for an app that isn't sandboxed.
    pub app_id: String,
    pub title: String,
    pub subtitle: String,
    pub body: String,
    pub grant: String,
    pub deny: String,
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready(Prompts),
    Ask(Ask),
    /// The portal took a question back.
    Close(u64),
    Unavailable(String),
}

type Answer = (u32, Vec<(String, String)>);

/// For answering questions.
#[derive(Clone, Default)]
pub struct Prompts {
    waiting: std::sync::Arc<std::sync::Mutex<HashMap<u64, oneshot::Sender<Answer>>>>,
}

impl std::fmt::Debug for Prompts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Prompts")
    }
}

impl Prompts {
    /// Answer question `id`: `GRANTED` or `DENIED`, with the choices as they were left.
    pub fn answer(&self, id: u64, response: u32, choices: &[Choice]) {
        if let Some(tx) = self.waiting.lock().unwrap().remove(&id) {
            let _ = tx.send((response, choices.iter().map(|c| (c.id.clone(), c.value.clone())).collect()));
        }
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);

struct Server {
    prompts: Prompts,
    tx: mpsc::UnboundedSender<Event>,
}

/// The portal's handle for one question: it calls Close on it when the app gives up.
struct Request {
    id: u64,
    prompts: Prompts,
    tx: mpsc::UnboundedSender<Event>,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl Request {
    async fn close(&self) {
        if let Some(tx) = self.prompts.waiting.lock().unwrap().remove(&self.id) {
            let _ = tx.send((ENDED, Vec::new()));
        }
        let _ = self.tx.send(Event::Close(self.id));
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Access")]
impl Server {
    /// Answered once the user has.
    #[allow(clippy::too_many_arguments)]
    async fn access_dialog(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
        handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        title: String,
        subtitle: String,
        body: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.prompts.waiting.lock().unwrap().insert(id, tx);
        let handle = OwnedObjectPath::from(handle);
        let _ = server.at(&handle, Request { id, prompts: self.prompts.clone(), tx: self.tx.clone() }).await;
        let label = |k: &str, default: &str| options.get(k).and_then(|v| String::try_from(v.try_clone().ok()?).ok()).filter(|s| !s.is_empty()).unwrap_or_else(|| default.into());
        let choices = options.get("choices").map(|v| parse_choices(v)).unwrap_or_default();
        let _ = self.tx.send(Event::Ask(Ask {
            id,
            app_id,
            title,
            subtitle,
            body,
            grant: label("grant_label", "Allow"),
            deny: label("deny_label", "Don't Allow"),
            choices,
        }));
        let (response, chosen) = rx.await.unwrap_or((ENDED, Vec::new()));
        let _ = server.remove::<Request, _>(&handle).await;
        let mut results = HashMap::new();
        if !chosen.is_empty()
            && let Ok(v) = OwnedValue::try_from(Value::from(chosen))
        {
            results.insert("choices".to_string(), v);
        }
        (response, results)
    }
}

/// The portal's `choices`: a(ssa(ss)s), each (id, label, options, initial value).
fn parse_choices(v: &Value) -> Vec<Choice> {
    let Value::Array(arr) = v else { return Vec::new() };
    arr.iter()
        .filter_map(|item| {
            let Value::Structure(s) = item else { return None };
            let f = s.fields();
            let str_at = |i: usize| match f.get(i) {
                Some(Value::Str(s)) => Some(s.to_string()),
                _ => None,
            };
            let options = match f.get(2) {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(|o| match o {
                        Value::Structure(p) => match p.fields() {
                            [Value::Str(a), Value::Str(b)] => Some((a.to_string(), b.to_string())),
                            _ => None,
                        },
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            let value = str_at(3).unwrap_or_default();
            let value = if options.is_empty() && value != "true" { "false".into() } else { value };
            Some(Choice { id: str_at(0)?, label: str_at(1)?, options, value })
        })
        .collect()
}

pub fn stream() -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(16, async |mut out| {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let prompts = Prompts::default();
        let conn = async {
            let conn = zbus::connection::Builder::session()?.serve_at(PATH, Server { prompts: prompts.clone(), tx })?.build().await?;
            conn.request_name_with_flags(NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into()).await?;
            Ok::<_, zbus::Error>(conn)
        }
        .await;
        let conn = match conn {
            Ok(c) => c,
            Err(e) => {
                let _ = out.send(Event::Unavailable(e.to_string())).await;
                return;
            }
        };
        let _ = out.send(Event::Ready(prompts)).await;
        while let Some(ev) = rx.recv().await {
            if out.send(ev).await.is_err() {
                break;
            }
        }
        drop(conn);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_choices() {
        let v = Value::from(vec![
            ("remember".to_string(), "Remember".to_string(), Vec::<(String, String)>::new(), "true".to_string()),
            ("q".to_string(), "Quality".to_string(), vec![("hi".to_string(), "High".to_string()), ("lo".to_string(), "Low".to_string())], "lo".to_string()),
            ("x".to_string(), "Unset".to_string(), Vec::<(String, String)>::new(), String::new()),
        ]);
        let c = parse_choices(&v);
        assert_eq!(c.len(), 3);
        assert_eq!((c[0].id.as_str(), c[0].value.as_str(), c[0].options.len()), ("remember", "true", 0));
        assert_eq!(c[1].options[1], ("lo".to_string(), "Low".to_string()));
        assert_eq!(c[1].value, "lo");
        assert_eq!(c[2].value, "false");
    }
}

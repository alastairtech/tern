//! Outputs, inputs and app streams from PipeWire (through `pactl`), for the volume menu.

use serde_json::Value;
use tokio::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub name: String,
    pub description: String,
    pub volume: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub index: u32,
    pub app: String,
    pub volume: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Audio {
    pub sinks: Vec<Device>,
    pub sources: Vec<Device>,
    pub default_sink: String,
    pub default_source: String,
    pub streams: Vec<Stream>,
}

impl Audio {
    pub fn sink(&self) -> Option<&Device> {
        self.sinks.iter().find(|d| d.name == self.default_sink).or(self.sinks.first())
    }
    pub fn source(&self) -> Option<&Device> {
        self.sources.iter().find(|d| d.name == self.default_source).or(self.sources.first())
    }
}

/// A change made from the menu.
#[derive(Debug, Clone)]
pub enum Cmd {
    SinkVolume(String, u8),
    SinkMute(String, bool),
    DefaultSink(String),
    SourceVolume(String, u8),
    SourceMute(String, bool),
    DefaultSource(String),
    StreamVolume(u32, u8),
    StreamMute(u32, bool),
}

impl Audio {
    /// Apply a change to the copy shown, so the menu answers at once.
    pub fn apply(&mut self, cmd: &Cmd) {
        fn dev<'a>(list: &'a mut [Device], name: &str) -> Option<&'a mut Device> {
            list.iter_mut().find(|d| d.name == name)
        }
        match cmd {
            Cmd::SinkVolume(n, v) => dev(&mut self.sinks, n).into_iter().for_each(|d| d.volume = *v),
            Cmd::SinkMute(n, m) => dev(&mut self.sinks, n).into_iter().for_each(|d| d.muted = *m),
            Cmd::SourceVolume(n, v) => dev(&mut self.sources, n).into_iter().for_each(|d| d.volume = *v),
            Cmd::SourceMute(n, m) => dev(&mut self.sources, n).into_iter().for_each(|d| d.muted = *m),
            Cmd::DefaultSink(n) => self.default_sink = n.clone(),
            Cmd::DefaultSource(n) => self.default_source = n.clone(),
            Cmd::StreamVolume(i, v) => self.streams.iter_mut().filter(|s| s.index == *i).for_each(|s| s.volume = *v),
            Cmd::StreamMute(i, m) => self.streams.iter_mut().filter(|s| s.index == *i).for_each(|s| s.muted = *m),
        }
    }
}

async fn output(args: &[&str]) -> Option<String> {
    let out = Command::new("pactl").args(args).kill_on_drop(true).output().await.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

async fn list(kind: &str) -> Vec<Value> {
    output(&["-f", "json", "list", kind])
        .await
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

pub async fn read() -> Audio {
    let (sinks, sources, streams, default_sink, default_source) =
        tokio::join!(list("sinks"), list("sources"), list("sink-inputs"), output(&["get-default-sink"]), output(&["get-default-source"]));
    Audio {
        // the equalizer passes sound on to the output; it isn't one to pick
        sinks: sinks.iter().filter_map(device).filter(|d| d.name != tern_common::equalizer::NODE).collect(),
        // monitors are the outputs heard back as inputs; not something to pick as a microphone
        sources: sources.iter().filter(|s| s["properties"]["device.class"].as_str() != Some("monitor")).filter_map(device).collect(),
        default_sink: default_sink.unwrap_or_default().trim().to_string(),
        default_source: default_source.unwrap_or_default().trim().to_string(),
        // speech-dispatcher keeps a silent stream open all the time; it isn't an app playing anything
        streams: streams.iter().filter_map(stream).filter(|s| !s.app.starts_with("speech-dispatcher")).collect(),
    }
}

/// Average channel volume in percent.
fn volume(v: &Value) -> u8 {
    let chans: Vec<f32> = v
        .as_object()
        .map(|m| m.values().filter_map(|c| c["value_percent"].as_str()?.trim_end_matches('%').parse().ok()).collect())
        .unwrap_or_default();
    if chans.is_empty() { 0 } else { (chans.iter().sum::<f32>() / chans.len() as f32).round().min(255.0) as u8 }
}

fn device(v: &Value) -> Option<Device> {
    Some(Device {
        name: v["name"].as_str()?.to_string(),
        description: v["description"].as_str().unwrap_or("Unknown device").to_string(),
        volume: volume(&v["volume"]),
        muted: v["mute"].as_bool().unwrap_or(false),
    })
}

fn stream(v: &Value) -> Option<Stream> {
    let props = &v["properties"];
    let app = props["application.name"].as_str().or(props["media.name"].as_str()).unwrap_or("Unknown app").to_string();
    Some(Stream { index: v["index"].as_u64()? as u32, app, volume: volume(&v["volume"]), muted: v["mute"].as_bool().unwrap_or(false) })
}

/// Carry out a change.
pub async fn run(cmd: Cmd) {
    let flag = |b: bool| if b { "1" } else { "0" }.to_string();
    let args: Vec<String> = match cmd {
        Cmd::SinkVolume(n, v) => vec!["set-sink-volume".into(), n, format!("{v}%")],
        Cmd::SinkMute(n, m) => vec!["set-sink-mute".into(), n, flag(m)],
        Cmd::DefaultSink(n) => vec!["set-default-sink".into(), n],
        Cmd::SourceVolume(n, v) => vec!["set-source-volume".into(), n, format!("{v}%")],
        Cmd::SourceMute(n, m) => vec!["set-source-mute".into(), n, flag(m)],
        Cmd::DefaultSource(n) => vec!["set-default-source".into(), n],
        Cmd::StreamVolume(i, v) => vec!["set-sink-input-volume".into(), i.to_string(), format!("{v}%")],
        Cmd::StreamMute(i, m) => vec!["set-sink-input-mute".into(), i.to_string(), flag(m)],
    };
    let _ = Command::new("pactl").args(&args).kill_on_drop(false).status().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_devices_and_streams() {
        let sink: Value = serde_json::from_str(
            r#"{"index":59,"name":"alsa_output.x","description":"Built-in Audio","mute":false,"volume":{"front-left":{"value_percent":"50%"},"front-right":{"value_percent":"60%"}}}"#,
        )
        .unwrap();
        let d = device(&sink).unwrap();
        assert_eq!((d.description.as_str(), d.volume, d.muted), ("Built-in Audio", 55, false));
        let input: Value = serde_json::from_str(
            r#"{"index":1503,"mute":true,"volume":{"mono":{"value_percent":"100%"}},"properties":{"application.name":"Firefox"}}"#,
        )
        .unwrap();
        let s = stream(&input).unwrap();
        assert_eq!((s.index, s.app.as_str(), s.volume, s.muted), (1503, "Firefox", 100, true));
    }
}

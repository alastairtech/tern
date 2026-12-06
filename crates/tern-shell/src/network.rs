//! Wi-Fi through NetworkManager (`nmcli`): the bar's icon and the network menu.

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// What the bar shows: whether Wi-Fi is on, and the network in use with its signal.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wifi {
    pub enabled: bool,
    /// SSID and signal (0-100) of the network in use.
    pub connected: Option<(String, u8)>,
    /// Connected by cable.
    pub wired: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Network {
    pub ssid: String,
    pub signal: u8,
    pub secure: bool,
    pub in_use: bool,
    /// NetworkManager has a connection for it, so it connects without asking.
    pub saved: bool,
}

/// Everything the menu shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Details {
    pub wifi: Wifi,
    pub device: Option<String>,
    pub ip: Option<String>,
    pub networks: Vec<Network>,
}

async fn output(args: &[&str]) -> Option<String> {
    let out = Command::new("nmcli").args(args).kill_on_drop(true).output().await.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Split one line of `nmcli -t` output, where `:` separates fields and `\:` is a literal colon.
pub fn fields(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    out.last_mut().unwrap().push(n);
                }
            }
            ':' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

/// The networks NetworkManager last saw, strongest first, one entry per name.
fn parse_list(text: &str, saved: &[String]) -> Vec<Network> {
    let mut nets: Vec<Network> = Vec::new();
    for line in text.lines() {
        let f = fields(line);
        if f.len() < 4 || f[1].is_empty() {
            continue;
        }
        let net = Network {
            ssid: f[1].clone(),
            signal: f[2].parse().unwrap_or(0),
            secure: !f[3].trim().is_empty() && f[3].trim() != "--",
            in_use: f[0].trim() == "*",
            saved: saved.contains(&f[1]),
        };
        match nets.iter_mut().find(|n| n.ssid == net.ssid) {
            // the same name from several access points: keep the strongest, and in-use if any is
            Some(n) => {
                n.in_use |= net.in_use;
                n.signal = n.signal.max(net.signal);
            }
            None => nets.push(net),
        }
    }
    nets.sort_by(|a, b| b.in_use.cmp(&a.in_use).then(b.signal.cmp(&a.signal)));
    nets
}

/// The bar's view, cheap enough to read every few seconds (no scan).
pub async fn read() -> Wifi {
    let (radio, list, devices) = tokio::join!(
        output(&["radio", "wifi"]),
        output(&["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "dev", "wifi", "list", "--rescan", "no"]),
        output(&["-t", "-f", "TYPE,STATE", "device"]),
    );
    let enabled = radio.is_some_and(|r| r.trim() == "enabled");
    let connected = parse_list(&list.unwrap_or_default(), &[]).into_iter().find(|n| n.in_use).map(|n| (n.ssid, n.signal));
    let wired = devices.unwrap_or_default().lines().map(fields).any(|f| f.len() >= 2 && f[0] == "ethernet" && f[1] == "connected");
    Wifi { enabled, connected: connected.filter(|_| enabled), wired }
}

/// The menu's view. With `rescan`, asks the card to look for networks first (takes a few seconds).
pub async fn details(rescan: bool) -> Details {
    if rescan {
        let _ = output(&["dev", "wifi", "rescan"]).await;
    }
    let (wifi, list, saved, devices) = tokio::join!(
        read(),
        output(&["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "dev", "wifi", "list", "--rescan", "no"]),
        output(&["-t", "-f", "NAME,TYPE", "connection", "show"]),
        output(&["-t", "-f", "DEVICE,TYPE,STATE", "device"]),
    );
    let saved: Vec<String> =
        saved.unwrap_or_default().lines().map(fields).filter(|f| f.len() >= 2 && f[1] == "802-11-wireless").map(|f| f[0].clone()).collect();
    let device =
        devices.unwrap_or_default().lines().map(fields).find(|f| f.len() >= 3 && f[1] == "wifi").map(|f| f[0].clone());
    let ip = match (&device, &wifi.connected) {
        (Some(d), Some(_)) => output(&["-t", "-g", "IP4.ADDRESS", "dev", "show", d]).await.and_then(|s| {
            s.lines().next().map(|l| l.split('/').next().unwrap_or(l).trim().to_string()).filter(|s| !s.is_empty())
        }),
        _ => None,
    };
    let networks = if wifi.enabled { parse_list(&list.unwrap_or_default(), &saved) } else { Vec::new() };
    Details { wifi, device, ip, networks }
}

/// A change from the menu. Errors come back as a message to show.
#[derive(Debug, Clone)]
pub enum Cmd {
    Radio(bool),
    /// Connect to a network: saved ones as they are, others with the password given (if any).
    Connect { ssid: String, password: Option<String> },
    Disconnect(String),
}

pub async fn run(cmd: Cmd) -> Result<(), String> {
    let out = match cmd {
        Cmd::Radio(on) => Command::new("nmcli").args(["radio", "wifi", if on { "on" } else { "off" }]).output().await,
        Cmd::Disconnect(device) => Command::new("nmcli").args(["dev", "disconnect", &device]).output().await,
        Cmd::Connect { ssid, password: None } => Command::new("nmcli").args(["dev", "wifi", "connect", &ssid]).output().await,
        // --ask reads the password from stdin, which keeps it out of the process list
        Cmd::Connect { ssid, password: Some(pw) } => {
            let mut child = Command::new("nmcli")
                .args(["--ask", "dev", "wifi", "connect", &ssid])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(format!("{pw}\n").as_bytes()).await;
            }
            child.wait_with_output().await
        }
    }
    .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let err = err.trim().trim_start_matches("Error: ");
        Err(if err.is_empty() { "NetworkManager refused".into() } else { err.lines().last().unwrap_or(err).to_string() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_escaped_fields() {
        assert_eq!(fields(r"*:Cafe\: Guest:68:WPA2"), ["*", "Cafe: Guest", "68", "WPA2"]);
    }

    #[test]
    fn lists_networks() {
        let text = " :Upstairs 5G:100:WPA1 WPA2\n*:Home Network:68:WPA2 WPA3\n :Neighbour:52:WPA2\n ::52:WPA2 802.1X\n :Neighbour:34:WPA2\n :Open Cafe:40:\n";
        let nets = parse_list(text, &["Neighbour".into()]);
        let names: Vec<&str> = nets.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(names, ["Home Network", "Upstairs 5G", "Neighbour", "Open Cafe"]);
        assert!(nets[0].in_use && nets[2].saved && !nets[3].secure);
        assert_eq!(nets[2].signal, 52);
    }
}

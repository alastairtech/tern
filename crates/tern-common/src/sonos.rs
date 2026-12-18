//! Sonos speakers, for casting to (crate::cast): found with an SSDP search, grouped as the
//! Sonos app groups them (one speaker's ZoneGroupTopology describes them all), and told what to
//! play over UPnP (SOAP on port 1400), always through the group's coordinator.

use std::io::{Read, Write};
use std::net::{TcpStream, UdpSocket};
use std::time::{Duration, Instant};

use crate::cast::{Device, Kind};

pub const PORT: u16 = 1400;
const AV: (&str, &str) = ("/MediaRenderer/AVTransport/Control", "urn:schemas-upnp-org:service:AVTransport:1");
const TOPOLOGY: (&str, &str) = ("/ZoneGroupTopology/Control", "urn:schemas-upnp-org:service:ZoneGroupTopology:1");

/// The groups on the network now (about a second). Empty when there are no Sonos.
pub fn discover() -> Vec<Device> {
    for ip in search() {
        if let Ok(body) = soap(&ip, TOPOLOGY, "GetZoneGroupState", "") {
            let groups = groups(&unescape(&body));
            if !groups.is_empty() {
                return groups;
            }
        }
    }
    Vec::new()
}

/// The speakers that answer an SSDP search, by address.
fn search() -> Vec<String> {
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return Vec::new() };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
    let ask = b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: urn:schemas-upnp-org:device:ZonePlayer:1\r\n\r\n";
    let mut found: Vec<String> = Vec::new();
    let start = Instant::now();
    let mut sent = 0;
    while start.elapsed() < Duration::from_millis(1200) {
        // twice: it's UDP
        if sent < 2 && start.elapsed() >= Duration::from_millis(300 * sent) {
            let _ = sock.send_to(ask, "239.255.255.250:1900");
            sent += 1;
        }
        let mut buf = [0u8; 2048];
        let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
        let text = String::from_utf8_lossy(&buf[..n]).to_lowercase();
        let ip = from.ip().to_string();
        if text.contains("zoneplayer") && !found.contains(&ip) {
            found.push(ip);
            // one is enough to describe them all; a moment more for a spare
            if found.len() >= 2 {
                break;
            }
        }
    }
    found
}

/// The groups in a ZoneGroupState: each named for its speakers (its coordinator's first),
/// played through its coordinator. Hidden ones (a bonded sub or surround) are left out.
pub fn groups(xml: &str) -> Vec<Device> {
    let mut out = Vec::new();
    for group in xml.split("<ZoneGroup ").skip(1) {
        let group = group.split("</ZoneGroup>").next().unwrap_or_default();
        let coordinator = attr(group, "Coordinator").unwrap_or_default();
        let mut lead: Option<Device> = None;
        let mut names: Vec<String> = Vec::new();
        let mut members = Vec::new();
        for member in group.split("<ZoneGroupMember ").skip(1) {
            let tag = member.split('>').next().unwrap_or_default();
            let (Some(uuid), Some(name)) = (attr(tag, "UUID"), attr(tag, "ZoneName")) else { continue };
            if attr(tag, "Invisible").as_deref() == Some("1") {
                continue;
            }
            members.push(uuid.clone());
            if uuid == coordinator {
                let location = attr(tag, "Location").unwrap_or_default();
                let host = location.split("://").nth(1).unwrap_or_default().split('/').next().unwrap_or_default();
                let (ip, port) = host.split_once(':').map_or((host, PORT), |(h, p)| (h, p.parse().unwrap_or(PORT)));
                lead = Some(Device { kind: Kind::Sonos, id: uuid, name: String::new(), model: "Sonos".into(), ip: ip.to_string(), port, members: Vec::new() });
                if !names.contains(&name) {
                    names.insert(0, name);
                }
            } else if !names.contains(&name) {
                names.push(name);
            }
        }
        if let Some(mut d) = lead.filter(|d| !d.ip.is_empty()) {
            d.name = names.join(" + ");
            d.members = members;
            out.push(d);
        }
    }
    out.sort_by_key(|d| d.name.to_lowercase());
    out
}

/// An attribute's value in a tag's text.
fn attr(tag: &str, name: &str) -> Option<String> {
    let at = tag.find(&format!(" {name}=\"")).map(|i| i + name.len() + 3).or_else(|| tag.starts_with(&format!("{name}=\"")).then_some(name.len() + 2))?;
    let rest = &tag[at..];
    Some(unescape(&rest[..rest.find('"')?]))
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// A SOAP call; the response's body, or what went wrong (with UPnP's error code).
pub fn soap(ip: &str, (path, service): (&str, &str), action: &str, args: &str) -> Result<String, String> {
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:{action} xmlns:u="{service}">{args}</u:{action}></s:Body></s:Envelope>"#
    );
    let host = if ip.contains(':') { ip.to_string() } else { format!("{ip}:{PORT}") };
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: text/xml; charset=\"utf-8\"\r\nSOAPACTION: \"{service}#{action}\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let addr = host.parse().map_err(|_| format!("bad address {host}"))?;
    let mut sock = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| e.to_string())?;
    let _ = sock.set_read_timeout(Some(Duration::from_secs(5)));
    sock.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut resp = Vec::new();
    sock.read_to_end(&mut resp).map_err(|e| e.to_string())?;
    let resp = String::from_utf8_lossy(&resp);
    let (head, body) = resp.split_once("\r\n\r\n").unwrap_or((&resp, ""));
    let body = if head.to_lowercase().contains("transfer-encoding: chunked") { dechunk(body) } else { body.to_string() };
    let ok = head.split(' ').nth(1) == Some("200");
    if ok {
        Ok(body)
    } else {
        let code = body.split("<errorCode>").nth(1).and_then(|c| c.split('<').next()).unwrap_or("?");
        Err(format!("{action} failed (error {code})"))
    }
}

fn dechunk(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((size, after)) = rest.split_once("\r\n") {
        let Ok(n) = usize::from_str_radix(size.trim().split(';').next().unwrap_or("0"), 16) else { break };
        if n == 0 || after.len() < n {
            break;
        }
        out.push_str(&after[..n]);
        rest = after[n..].trim_start_matches("\r\n");
    }
    out
}

/// The text of `<tag>` in a response.
pub fn field(body: &str, tag: &str) -> Option<String> {
    let start = body.find(&format!("<{tag}>"))? + tag.len() + 2;
    let end = body[start..].find(&format!("</{tag}>"))? + start;
    Some(unescape(&body[start..end]))
}

/// Play an MP3 stream at `url` (http://…) on the group led by `ip`, as a radio station: it
/// plays as it comes, with no end.
pub fn play_stream(ip: &str, url: &str, title: &str) -> Result<String, String> {
    let uri = url.replacen("http://", "x-rincon-mp3radio://", 1);
    let meta = format!(
        r#"<DIDL-Lite xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/" xmlns:r="urn:schemas-rinconnetworks-com:metadata-1-0/" xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/"><item id="R:0/0/0" parentID="R:0/0" restricted="true"><dc:title>{}</dc:title><upnp:class>object.item.audioItem.audioBroadcast</upnp:class><desc id="cdudn" nameSpace="urn:schemas-rinconnetworks-com:metadata-1-0/">SA_RINCON65031_</desc></item></DIDL-Lite>"#,
        escape(title)
    );
    soap(ip, AV, "SetAVTransportURI", &format!("<InstanceID>0</InstanceID><CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>", escape(&uri), escape(&meta)))?;
    soap(ip, AV, "Play", "<InstanceID>0</InstanceID><Speed>1</Speed>")?;
    Ok(uri)
}

/// What the group is playing, and whether it is: (its URI, PLAYING / TRANSITIONING /
/// PAUSED_PLAYBACK / STOPPED).
pub fn now_playing(ip: &str) -> Result<(String, String), String> {
    let media = soap(ip, AV, "GetMediaInfo", "<InstanceID>0</InstanceID>")?;
    let transport = soap(ip, AV, "GetTransportInfo", "<InstanceID>0</InstanceID>")?;
    Ok((field(&media, "CurrentURI").unwrap_or_default(), field(&transport, "CurrentTransportState").unwrap_or_default()))
}

pub fn stop(ip: &str) -> Result<String, String> {
    soap(ip, AV, "Stop", "<InstanceID>0</InstanceID>")
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &str = r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_B" ID="RINCON_B:1"><ZoneGroupMember UUID="RINCON_A" Location="http://192.168.1.20:1400/xml/device_description.xml" ZoneName="Kitchen" Invisible="0"/><ZoneGroupMember UUID="RINCON_B" Location="http://192.168.1.21:1400/xml/device_description.xml" ZoneName="Living Room"><Satellite UUID="RINCON_S" Location="http://192.168.1.22:1400/xml/device_description.xml" ZoneName="Living Room" Invisible="1"/></ZoneGroupMember><ZoneGroupMember UUID="RINCON_SUB" Location="http://192.168.1.23:1400/xml/device_description.xml" ZoneName="Living Room" Invisible="1"/></ZoneGroup><ZoneGroup Coordinator="RINCON_C" ID="RINCON_C:5"><ZoneGroupMember UUID="RINCON_C" Location="http://192.168.1.30:1400/xml/device_description.xml" ZoneName="Bed &amp; Breakfast"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#;

    #[test]
    fn groups_from_topology() {
        let g = groups(STATE);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].name, "Bed & Breakfast");
        assert_eq!(g[1].name, "Living Room + Kitchen");
        assert_eq!((g[1].id.as_str(), g[1].ip.as_str(), g[1].port), ("RINCON_B", "192.168.1.21", 1400));
        assert_eq!(g[1].members, ["RINCON_A", "RINCON_B"]);
        assert!(g[1].is("RINCON_A") && !g[1].is("RINCON_C"));
        assert_eq!(g[1].kind, Kind::Sonos);
    }

    #[test]
    fn soap_round_trip() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            while !String::from_utf8_lossy(&req).contains("</s:Envelope>") {
                let n = s.read(&mut buf).unwrap();
                req.extend_from_slice(&buf[..n]);
            }
            let body = "<s:Envelope><s:Body><u:GetTransportInfoResponse><CurrentTransportState>PLAYING</CurrentTransportState></u:GetTransportInfoResponse></s:Body></s:Envelope>";
            write!(s, "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{body}\r\n0\r\n\r\n", body.len()).unwrap();
            String::from_utf8_lossy(&req).into_owned()
        });
        let body = soap(&addr, AV, "GetTransportInfo", "<InstanceID>0</InstanceID>").unwrap();
        let req = server.join().unwrap();
        assert!(req.starts_with("POST /MediaRenderer/AVTransport/Control HTTP/1.1"));
        assert!(req.contains("SOAPACTION: \"urn:schemas-upnp-org:service:AVTransport:1#GetTransportInfo\""));
        assert_eq!(field(&body, "CurrentTransportState").as_deref(), Some("PLAYING"));
    }

    #[test]
    fn soap_errors_say_their_code() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let body = "<s:Fault><detail><UPnPError><errorCode>714</errorCode></UPnPError></detail></s:Fault>";
            write!(s, "HTTP/1.1 500 Internal Server Error\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        });
        assert_eq!(stop(&addr).unwrap_err(), "Stop failed (error 714)");
    }
}

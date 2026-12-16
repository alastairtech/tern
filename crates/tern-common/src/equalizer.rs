//! Tern's equalizer: ten bands in a PipeWire filter-chain, run as a WirePlumber smart filter
//! so it sits in front of whichever output is playing without becoming the output itself.
//! tern-shell runs it (`pipewire -c` on the file [`conf`] writes) while the Sound page has it
//! on; the Sound page changes its bands as they move, with `pw-cli`, without restarting it.

use std::process::{Command, Stdio};

/// The bands' middles, in Hz (the first a low shelf, the last a high shelf).
pub const BANDS: [f32; 10] = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
/// How far a band goes up or down, in dB.
pub const RANGE: f32 = 12.0;
/// The filter's node name, to find it and to leave it out of lists of outputs.
pub const NODE: &str = "tern_equalizer";
/// Q of the peaking bands: an octave wide, so neighbours meet. The shelves are gentler.
const Q_PEAK: f32 = 1.41;
const Q_SHELF: f32 = 0.71;

/// A preset: its id (as saved), its name, and the bands' gains in dB.
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub gains: [f32; 10],
}

pub const PRESETS: &[Preset] = &[
    Preset { id: "flat", name: "Flat", gains: [0.0; 10] },
    Preset { id: "bass-boost", name: "Bass boost", gains: [6.0, 5.0, 4.0, 2.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0] },
    Preset { id: "bass-reducer", name: "Bass reducer", gains: [-6.0, -5.0, -4.0, -2.0, -0.5, 0.0, 0.0, 0.0, 0.0, 0.0] },
    Preset { id: "treble-boost", name: "Treble boost", gains: [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 2.0, 4.0, 5.0, 6.0] },
    Preset { id: "treble-reducer", name: "Treble reducer", gains: [0.0, 0.0, 0.0, 0.0, 0.0, -0.5, -2.0, -4.0, -5.0, -6.0] },
    Preset { id: "vocal", name: "Vocal", gains: [-2.0, -2.0, -1.0, 1.0, 3.0, 4.0, 3.0, 1.5, 0.0, -1.0] },
    Preset { id: "spoken", name: "Spoken word", gains: [-5.0, -4.0, -2.0, 1.0, 3.0, 4.0, 4.0, 2.5, 0.0, -2.0] },
    Preset { id: "rock", name: "Rock", gains: [5.0, 4.0, 3.0, 1.0, -1.0, -1.0, 1.0, 3.0, 4.0, 4.5] },
    Preset { id: "pop", name: "Pop", gains: [-1.0, 1.0, 3.0, 4.0, 3.0, 0.0, -1.0, -1.0, 1.0, 2.0] },
    Preset { id: "jazz", name: "Jazz", gains: [3.0, 2.0, 1.0, 2.0, -1.0, -1.0, 0.0, 1.0, 2.0, 3.0] },
    Preset { id: "classical", name: "Classical", gains: [4.0, 3.0, 2.0, 1.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0] },
    Preset { id: "electronic", name: "Electronic", gains: [5.0, 4.0, 1.0, 0.0, -2.0, 1.0, 0.0, 1.0, 4.0, 5.0] },
    Preset { id: "hip-hop", name: "Hip-hop", gains: [5.0, 4.5, 2.0, 3.0, -1.0, -1.0, 1.0, 0.0, 2.0, 3.0] },
    Preset { id: "acoustic", name: "Acoustic", gains: [4.0, 3.0, 2.0, 1.0, 1.5, 1.0, 2.0, 3.0, 2.0, 1.0] },
    Preset { id: "loudness", name: "Loudness", gains: [6.0, 4.0, 1.0, 0.0, -1.0, 0.0, 0.0, 1.0, 3.5, 5.0] },
    Preset { id: "small-speakers", name: "Small speakers", gains: [-4.0, -2.0, 1.0, 3.0, 3.0, 2.0, 1.0, 1.0, 0.0, -1.0] },
    Preset { id: "late-night", name: "Late night", gains: [-4.0, -3.0, -1.5, 0.0, 1.0, 2.0, 1.5, 0.0, -1.5, -3.0] },
];

pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

/// Saved gains as ten bands in range (missing ones flat).
pub fn bands(saved: &[f32]) -> [f32; 10] {
    let mut g = [0.0; 10];
    for (o, v) in g.iter_mut().zip(saved) {
        *o = v.clamp(-RANGE, RANGE);
    }
    g
}

/// How much to turn the sound down before the bands so boosts don't clip: as much as the
/// biggest boost, as a linear gain.
pub fn preamp(gains: &[f32; 10]) -> f32 {
    let top = gains.iter().copied().fold(0.0, f32::max);
    10f32.powf(-top / 20.0)
}

fn band_node(i: usize) -> (&'static str, f32) {
    match i {
        0 => ("bq_lowshelf", Q_SHELF),
        9 => ("bq_highshelf", Q_SHELF),
        _ => ("bq_peaking", Q_PEAK),
    }
}

/// Where tern-shell keeps the file it runs the equalizer from.
pub fn conf_path() -> std::path::PathBuf {
    crate::config_dir().join("equalizer.conf")
}

/// A pipewire config that runs just the equalizer, with these gains.
pub fn conf(gains: &[f32; 10]) -> String {
    let mut nodes = format!("                    {{ type = builtin name = pre label = mixer control = {{ \"Gain 1\" = {:.4} }} }}\n", preamp(gains));
    let mut links = String::from("                    { output = \"pre:Out\" input = \"eq1:In\" }\n");
    for (i, (f, g)) in BANDS.iter().zip(gains).enumerate() {
        let (label, q) = band_node(i);
        nodes += &format!("                    {{ type = builtin name = eq{} label = {label} control = {{ \"Freq\" = {f:.1} \"Q\" = {q:.2} \"Gain\" = {g:.2} }} }}\n", i + 1);
        if i > 0 {
            links += &format!("                    {{ output = \"eq{i}:Out\" input = \"eq{}:In\" }}\n", i + 1);
        }
    }
    format!(
        r#"# Written by Tern (Settings → Sound → Equalizer); changes made here are overwritten.
context.properties = {{
    log.level = 0
}}
context.spa-libs = {{
    audio.convert.* = audioconvert/libspa-audioconvert
    support.*       = support/libspa-support
}}
context.modules = [
    {{ name = libpipewire-module-rt args = {{ }} flags = [ ifexists nofail ] }}
    {{ name = libpipewire-module-protocol-native }}
    {{ name = libpipewire-module-client-node }}
    {{ name = libpipewire-module-adapter }}
    {{ name = libpipewire-module-filter-chain
        args = {{
            node.description = "Tern equalizer"
            media.name       = "Tern equalizer"
            filter.graph = {{
                nodes = [
{nodes}                ]
                links = [
{links}                ]
                inputs  = [ "pre:In 1" ]
                outputs = [ "eq10:Out" ]
            }}
            audio.channels = 2
            audio.position = [ FL FR ]
            capture.props = {{
                node.name   = "{NODE}"
                media.class = Audio/Sink
                filter.smart = true
                filter.smart.name = "tern-equalizer"
            }}
            playback.props = {{
                node.name    = "{NODE}_out"
                node.passive = true
            }}
        }}
    }}
]
"#
    )
}

/// The running equalizer's node, from pw-dump.
fn node_id() -> Option<u64> {
    let out = Command::new("pw-dump").stderr(Stdio::null()).output().ok()?;
    let all: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    all.as_array()?.iter().find(|o| o["info"]["props"]["node.name"].as_str() == Some(NODE)).and_then(|o| o["id"].as_u64())
}

/// EasyEffects is running: it moves every app's sound (the equalizer's too) through itself,
/// so Tern's equalizer may be passed by.
pub fn easyeffects_running() -> bool {
    Command::new("pgrep").args(["-x", "easyeffects"]).stdout(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Set the running equalizer's bands now. An error when it isn't running (yet).
pub fn set_live(gains: &[f32; 10]) -> Result<(), String> {
    let id = node_id().ok_or("the equalizer isn't running yet")?;
    let mut params = format!("\"pre:Gain 1\" {:.4}", preamp(gains));
    for (i, g) in gains.iter().enumerate() {
        params += &format!(" \"eq{}:Gain\" {g:.2}", i + 1);
    }
    let out = Command::new("pw-cli").args(["set-param", &id.to_string(), "Props", &format!("{{ params = [ {params} ] }}")]).output().map_err(|e| format!("pw-cli: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// The bands' combined effect at `f` Hz, in dB (without the preamp), from the same biquads
/// PipeWire uses (the Audio EQ Cookbook's), for drawing the curve.
pub fn response(gains: &[f32; 10], f: f32, rate: f32) -> f32 {
    use std::f32::consts::PI;
    let mut db = 0.0;
    for (i, (&f0, &g)) in BANDS.iter().zip(gains).enumerate() {
        if g.abs() < 0.01 {
            continue;
        }
        let (kind, q) = band_node(i);
        let a = 10f32.powf(g / 40.0);
        let w0 = 2.0 * PI * f0 / rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            "bq_lowshelf" => {
                let s = 2.0 * a.sqrt() * alpha;
                (a * ((a + 1.0) - (a - 1.0) * cos + s), 2.0 * a * ((a - 1.0) - (a + 1.0) * cos), a * ((a + 1.0) - (a - 1.0) * cos - s), (a + 1.0) + (a - 1.0) * cos + s, -2.0 * ((a - 1.0) + (a + 1.0) * cos), (a + 1.0) + (a - 1.0) * cos - s)
            }
            "bq_highshelf" => {
                let s = 2.0 * a.sqrt() * alpha;
                (a * ((a + 1.0) + (a - 1.0) * cos + s), -2.0 * a * ((a - 1.0) + (a + 1.0) * cos), a * ((a + 1.0) + (a - 1.0) * cos - s), (a + 1.0) - (a - 1.0) * cos + s, 2.0 * ((a - 1.0) - (a + 1.0) * cos), (a + 1.0) - (a - 1.0) * cos - s)
            }
            _ => (1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a),
        };
        // |H(e^jw)| at f
        let w = 2.0 * PI * f / rate;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let num = ((b0 + b1 * c1 + b2 * c2).powi(2) + (b1 * s1 + b2 * s2).powi(2)).sqrt();
        let den = ((a0 + a1 * c1 + a2 * c2).powi(2) + (a1 * s1 + a2 * s2).powi(2)).sqrt();
        db += 20.0 * (num / den).log10();
    }
    db
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_stay_in_range_with_unique_ids() {
        for (i, p) in PRESETS.iter().enumerate() {
            assert!(p.gains.iter().all(|g| g.abs() <= RANGE), "{}", p.id);
            assert!(PRESETS[i + 1..].iter().all(|q| q.id != p.id), "{}", p.id);
        }
        assert_eq!(preset("rock").unwrap().name, "Rock");
    }

    #[test]
    fn the_preamp_makes_room_for_the_biggest_boost() {
        assert_eq!(preamp(&[0.0; 10]), 1.0);
        let mut g = [0.0; 10];
        g[3] = 6.0;
        g[5] = -9.0;
        assert!((preamp(&g) - 0.501).abs() < 0.01);
    }

    #[test]
    fn the_curve_peaks_at_a_boosted_band() {
        let mut g = [0.0; 10];
        g[5] = 6.0;
        let at = response(&g, 1000.0, 48000.0);
        assert!((at - 6.0).abs() < 0.1, "{at}");
        assert!(response(&g, 100.0, 48000.0).abs() < 0.5);
        assert_eq!(response(&[0.0; 10], 440.0, 48000.0), 0.0);
        // a low shelf lifts everything under it
        g = [0.0; 10];
        g[0] = 6.0;
        assert!(response(&g, 15.0, 48000.0) > 5.0);
    }

    #[test]
    fn the_config_chains_every_band() {
        let c = conf(&bands(&[3.0, -2.0]));
        assert!(c.contains("name = eq10 label = bq_highshelf"));
        assert!(c.contains("{ output = \"eq9:Out\" input = \"eq10:In\" }"));
        assert!(c.contains("\"Gain\" = 3.00") && c.contains("\"Gain\" = -2.00"));
        assert!(c.contains(&format!("node.name   = \"{NODE}\"")));
    }
}

//! Things that need your password run in a terminal: there is no graphical polkit agent in the
//! Tern session to ask for it. Values are passed as the script's `$1`, `$2`… (never pasted into
//! it), so names can't break out of the command.

/// Open a terminal running `script` under `sh -c`, with `args` as `$1`…; it waits for Enter at
/// the end so you can read what happened.
pub fn run(script: &str, args: &[&str]) -> Result<(), String> {
    let full = format!("{script}\nprintf '\\nPress Enter to close. '; read x");
    let term = tern_common::home().join(".local/bin/tern-terminal");
    let term = if term.exists() { term.display().to_string() } else { "alacritty".into() };
    std::process::Command::new(term)
        .args(["-e", "sh", "-c", &full, "tern"])
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Couldn't open a terminal: {e}"))
}

/// Shell lines that start a text polkit agent for this terminal (fprintd asks polkit before
/// enrolling or deleting fingerprints) and stop it when the script ends.
pub const POLKIT_AGENT: &str = "pkttyagent --fallback & agent=$!; trap 'kill $agent 2>/dev/null' EXIT; sleep 0.5";

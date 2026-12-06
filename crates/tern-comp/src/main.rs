//! tern-comp: Tern's Wayland compositor.
//!
//! The skeleton follows Smithay's "smallvil" example (MIT); layout, input and the
//! window switcher are Tern's own.
//!
//!   tern-comp                 run nested in a window (winit backend)
//!   tern-comp -- CMD ARGS...  also start CMD inside it

mod handlers;
mod input;
mod ipc;
mod layout;
mod render;
mod state;
mod winit;

use smithay::reexports::{calloop::EventLoop, wayland_server::Display};

pub use state::Tern;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.first().map(String::as_str) == Some("msg") {
        std::process::exit(if ipc::send(&argv[1..]) == std::process::ExitCode::SUCCESS { 0 } else { 1 });
    }
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "tern_comp=info,warn".into());
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let mut event_loop: EventLoop<Tern> = EventLoop::try_new()?;
    let display: Display<Tern> = Display::new()?;
    let mut state = Tern::new(&mut event_loop, display);

    winit::init(&mut event_loop, &mut state)?;

    // SAFETY: single-threaded at this point; children inherit the nested socket.
    unsafe { std::env::set_var("WAYLAND_DISPLAY", &state.socket_name) };
    tracing::info!("listening on WAYLAND_DISPLAY={}", state.socket_name.to_string_lossy());
    ipc::listen(&mut event_loop, &state.socket_name.to_string_lossy());

    let mut args = std::env::args().skip(1).skip_while(|a| a != "--");
    if args.next().is_some() {
        let cmd: Vec<String> = args.collect();
        if let Some((prog, rest)) = cmd.split_first() {
            state::spawn(prog, rest);
        }
    }

    event_loop.run(None, &mut state, |_| {})?;
    Ok(())
}

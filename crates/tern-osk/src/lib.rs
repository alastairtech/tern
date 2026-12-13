//! Tern's on-screen keyboard, shared: tern-osk shows it for the session, and the lock and login
//! screens build it into their own windows (`board::Mode::InApp`).

pub mod board;
pub mod emoji;
pub mod keys;
pub mod wl;

pub use board::{Board, Look, Mode, Msg, Out};

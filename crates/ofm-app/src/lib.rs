//! The window of OpenFootManager. It draws what `ofm-view` describes and sends back intents: the
//! world stays with the thread of `ofm-play`, or on another machine.

mod draw;
mod film;
mod folders;
mod pitch;
mod shared;
mod shell;
mod start;
mod theme;
mod workshop;

pub use shell::{App, run};

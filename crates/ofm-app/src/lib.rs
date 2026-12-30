//! The window of OpenFootManager. It draws what `ofm-view` describes and sends back intents: the
//! world stays with the thread of `desk`.

pub mod desk;
mod draw;
mod film;
mod pitch;
mod shell;
mod start;
mod theme;
mod workshop;

pub use shell::{App, run};

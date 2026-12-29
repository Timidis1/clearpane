//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod ask;
pub mod bubble;
pub mod calc;
pub mod cards;
pub mod codes;
pub mod config;
pub mod date;
pub mod discord;
pub mod edit;
pub mod extras;
pub mod feeds;
pub mod files;
pub mod i18n;
pub mod ics;
pub mod layout;
pub mod looks;
pub mod marks;
pub mod music;
pub mod night;
pub mod players;
pub mod procs;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod right;
pub mod saved;
pub mod screens;
pub mod search;
pub mod sieve;
pub mod sports;
pub mod stash;
pub mod store;
pub mod sun;
pub mod tasks;
pub mod theme;
pub mod toast;
pub mod tray_menu;
pub mod usage;
pub mod voice;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Smooth Clearpane";
/// What files, folders and registry keys are called, and what `--version` answers. An update is only taken if the new program gives
/// the same answer, so this has to stay as it is, whatever happens to the name above.
pub const ID: &str = "Clearpane";
/// The project this one is built on. The texts in `lang` speak of it, so that they can still be taken from there.
pub const ORIGIN: &str = "Smooth";

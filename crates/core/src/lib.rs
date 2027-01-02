//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod applist;
pub mod ask;
pub mod banner;
pub mod blink;
pub mod bluetooth;
pub mod bubble;
pub mod calc;
pub mod calendars;
pub mod cards;
pub mod chooser;
pub mod codes;
pub mod config;
pub mod copilot;
pub mod counters;
pub mod date;
pub mod discord;
pub mod downloads;
pub mod edit;
pub mod extras;
pub mod feeds;
pub mod files;
pub mod finger;
pub mod flow;
pub mod folders;
pub mod gpu;
pub mod habits;
pub mod hush;
pub mod i18n;
pub mod ics;
pub mod jumps;
pub mod keyboard;
pub mod layout;
pub mod live;
pub mod looks;
pub mod lyrics;
pub mod marks;
pub mod music;
pub mod night;
pub mod players;
pub mod procs;
pub mod qr;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod right;
pub mod saved;
pub mod screens;
pub mod search;
pub mod secrets;
pub mod sieve;
pub mod sports;
pub mod start;
pub mod stash;
pub mod stats;
pub mod store;
pub mod sun;
pub mod tasks;
pub mod theme;
pub mod toast;
pub mod tray_menu;
pub mod usage;
pub mod voice;
pub mod wheel;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Smooth Clearpane";
/// What files, folders and registry keys are called, and what `--version` answers. An update is only taken if the new program gives
/// the same answer, so this has to stay as it is, whatever happens to the name above.
pub const ID: &str = "Clearpane";
/// The project this one is built on. The texts in `lang` speak of it, so that they can still be taken from there.
pub const ORIGIN: &str = "Smooth";

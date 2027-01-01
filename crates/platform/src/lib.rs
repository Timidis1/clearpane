//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
pub mod about;
pub mod admin;
pub mod agents;
pub mod apps;
pub mod ask;
pub mod audio;
pub mod badges;
pub mod cabinet;
pub mod calendars;
pub mod cameras;
pub mod carry;
pub mod chimes;
pub mod clipboard;
pub mod clock;
pub mod copilot;
mod counters;
pub mod desks;
pub mod desktop;
pub mod dials;
pub mod discord;
pub mod downloads;
pub mod drives;
pub mod extras;
pub mod fileop;
pub mod files;
pub mod folder;
pub mod frames;
pub mod gear;
mod gpu;
mod headset;
pub mod hotspot;
pub mod image;
pub mod indicator;
pub mod inner;
pub mod jumps;
pub mod keyboard;
pub mod keys;
pub mod knobs;
pub mod machine;
pub mod media;
pub mod net;
pub mod night;
pub mod notify;
pub mod ocr;
pub mod opencode;
pub mod pack;
pub mod pair;
pub mod place;
pub mod places;
pub mod player;
pub mod power;
pub mod prefs;
pub mod printers;
pub mod privacy;
pub mod program;
pub mod region;
pub mod screens;
pub mod services;
pub mod sessions;
pub mod sight;
pub mod space;
pub mod sqlite;
pub mod stats;
pub mod taskbar;
pub mod tasks;
pub mod themes;
pub mod thumbbar;
pub mod tray;
pub mod updates;
pub mod usage;
pub mod util;
pub mod vault;
pub mod voice;
pub mod vpn;
pub mod wallpaper;
pub mod web;
pub mod wins;

use std::sync::Arc;

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

pub use windows::core::{Error, Result};

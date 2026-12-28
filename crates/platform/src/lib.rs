//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
pub mod about;
pub mod agents;
pub mod apps;
pub mod audio;
pub mod banners;
pub mod cabinet;
pub mod clipboard;
pub mod desktop;
pub mod discord;
pub mod extras;
pub mod fileop;
pub mod files;
pub mod folder;
pub mod frames;
pub mod image;
pub mod keys;
pub mod media;
pub mod net;
pub mod notify;
pub mod pack;
pub mod places;
pub mod power;
pub mod prefs;
pub mod privacy;
pub mod screens;
pub mod sqlite;
pub mod stats;
pub mod taskbar;
pub mod tasks;
pub mod themes;
pub mod thumbbar;
pub mod tray;
pub mod util;
pub mod voice;
pub mod wallpaper;
pub mod web;
pub mod wins;

use std::sync::Arc;

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

pub use windows::core::{Error, Result};

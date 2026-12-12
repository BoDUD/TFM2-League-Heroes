//! 生涯存档里我们英雄的副本跟着大地图 mod 的开关自动对齐（README.md）。
//!
//! - league_addons.dll 初始化时调 [`start`]，每帧调 [`note_scene`]。
//! - save_sync_cli 是同一套代码的命令行版：拿真存档核对、手动刷。

pub mod gz;
pub mod json;
pub mod mods;
pub mod refresh;
pub mod save;
pub mod sync;

pub use sync::{note_scene, start};

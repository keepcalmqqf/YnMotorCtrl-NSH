//! The NSH implementation of the YnMotorCtrl host prototype.

use nsh_core::prelude::*;

mod app;
mod core;
mod ui;

pub use app::root::{App, AppElement, app};

#[native_module("ynmotorctrl-nsh/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

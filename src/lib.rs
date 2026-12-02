//! The NSH implementation of the YnMotorCtrl host prototype.

use nsh_core::prelude::*;

mod config;
mod helpers;
mod log_view;
mod pages;
mod protocol;
mod root;
mod sampling;
mod shell;
mod theme;
mod theme_test;
mod transport;
mod types;
mod widgets;

pub use root::{App, AppElement, app};

#[native_module("ynmotorctrl-nsh/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

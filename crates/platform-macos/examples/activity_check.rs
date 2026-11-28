#![allow(clippy::print_stdout)]
//! Prints the meeting-detection signals and login item state.

use cv_platform_macos::{audio_activity, login_item};

fn main() {
    println!("input in use: {}", audio_activity::input_in_use_by_others());
    println!("call app: {:?}", audio_activity::running_call_app());
    println!("login item enabled: {}", login_item::is_enabled());
}

//! Prints the output volume and writes the same value back (no audible change).
#![allow(clippy::print_stdout)]
fn main() {
    let v = cv_platform_macos::system_volume::volume();
    println!("volume: {v:?}");
    if let Some(v) = v {
        println!(
            "set same value: {}",
            cv_platform_macos::system_volume::set_volume(v)
        );
        println!(
            "volume after: {:?}",
            cv_platform_macos::system_volume::volume()
        );
    }
}

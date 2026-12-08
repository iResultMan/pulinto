//! Linux-only tool (uinput); the code and its usage are in `linux/kbharness.rs`.

#[cfg(target_os = "linux")]
#[path = "linux/kbharness.rs"]
mod linux;

fn main() {
    #[cfg(target_os = "linux")]
    linux::main();
    #[cfg(not(target_os = "linux"))]
    eprintln!("kbharness needs Linux (uinput)");
}

//! Linux-only tool (uinput); the code and its usage are in `linux/tapkeys.rs`.

#[cfg(target_os = "linux")]
#[path = "linux/tapkeys.rs"]
mod linux;

fn main() {
    #[cfg(target_os = "linux")]
    linux::main();
    #[cfg(not(target_os = "linux"))]
    eprintln!("tapkeys needs Linux (uinput)");
}

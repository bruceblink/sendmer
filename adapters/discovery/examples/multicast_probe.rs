//! Explicit isolated-network test executable; not an end-user CLI.

#[cfg(target_os = "linux")]
#[path = "multicast_probe/linux.rs"]
mod linux;

#[cfg(target_os = "linux")]
fn main() {
    linux::run();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("isolated multicast probe requires Linux");
    std::process::exit(1);
}

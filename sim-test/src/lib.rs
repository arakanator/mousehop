#[path = "../../src/config.rs"] pub mod config;
#[path = "../../src/devices.rs"] pub mod devices;
#[path = "../../src/input.rs"] pub mod input;
#[path = "../../src/hidpp.rs"] pub mod hidpp;
#[path = "../../src/agent.rs"] pub mod agent;
pub mod platform {
    pub fn timestamp(_date: bool) -> String { "t".into() }
    pub fn ghub_running() -> bool { false }
    pub fn open_in_notepad(_p: &std::path::Path) {}
    pub fn settings_open() -> bool { false }
}
#[cfg(test)] mod sim_test;

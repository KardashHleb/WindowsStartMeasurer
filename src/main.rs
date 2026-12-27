//! Measures Windows boot, logon, and desktop handoff, then writes a log.
//! Double-click opens the control window; `--measure` is used by the logon task.

#![windows_subsystem = "windows"]

mod events;
mod gui;
mod measure;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--measure") {
        if measure::autostart_enabled() {
            measure::measure();
        }
        return;
    }
    if args.iter().any(|a| a == "--install") {
        measure::install(true);
        return;
    }
    if args.iter().any(|a| a == "--uninstall") {
        measure::uninstall(true);
        return;
    }
    if args.iter().any(|a| a == "--gui") {
        gui::run();
        return;
    }
    if measure::launched_by_scheduler() {
        if measure::autostart_enabled() {
            measure::measure();
        }
        return;
    }
    gui::run();
}

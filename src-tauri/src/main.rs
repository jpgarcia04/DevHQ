#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `devhq --read-copy` reads one local copy for a window or a gate that started it: no window,
    // a request on stdin and the reading on stdout, in a process that cannot start programs.
    if std::env::args().nth(1).as_deref() == Some("--read-copy") {
        std::process::exit(devhq_lib::local_copies::read_copy_main());
    }
    // `devhq --read-installation` reads one installed executable's file the same way: a request on
    // stdin, the reading on stdout, in a process that cannot start programs.
    if std::env::args().nth(1).as_deref() == Some("--read-installation") {
        std::process::exit(devhq_lib::installations::read_installation_main());
    }
    // `devhq --read-once` reads once what the window reads when it opens, and ends; `devhq
    // --export-copy <folder>` leaves a verified copy of the inventory there, and ends. No window.
    match std::env::args().nth(1).as_deref() {
        Some("--read-once") => {
            std::process::exit(devhq_lib::read_once::main(std::env::args().skip(2)))
        }
        Some("--export-copy") => {
            std::process::exit(devhq_lib::export::main(std::env::args().skip(2)))
        }
        _ => {}
    }
    // `devhq --mcp` is the agent gate: no window, only MCP over stdin and stdout.
    if std::env::args().skip(1).any(|arg| arg == "--mcp") {
        std::process::exit(devhq_lib::gate::main(std::env::args().skip(1)));
    }
    devhq_lib::run();
}

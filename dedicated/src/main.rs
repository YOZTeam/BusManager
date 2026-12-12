use std::io::BufRead;

use busmanager_server::{config::HELP, parse, NoWorld, Parsed, Room, Server};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cfg = match parse(&args, |k| std::env::var(k).ok()) {
        Ok(Parsed::Run(c)) => c,
        Ok(Parsed::Help) => {
            println!("{HELP}");
            return;
        }
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    let backend = match busmanager_server::world::backend_for(&cfg) {
        Ok(Some(b)) => {
            println!("[server] game world loaded ({} mode)", cfg.mode);
            b
        }
        Ok(None) => {
            println!("[server] no --map given: lobby only (chat and the shared clock)");
            Box::new(NoWorld)
        }
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };
    let room = Room::new(cfg, backend);
    let server = match Server::start(room) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot start: {e}");
            std::process::exit(1);
        }
    };
    // Ctrl-C, SIGTERM (Docker stop, panel stop) and the console `stop` all end the same way.
    let sig = server.stop_handle();
    if let Err(e) = ctrlc::set_handler(move || sig.request_stop()) {
        eprintln!("warning: cannot watch for Ctrl-C: {e}");
    }
    // Console commands from stdin (a panel's console box sends them here).
    let console = server.console_handle();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            match line {
                Ok(l) => console.send(l),
                Err(_) => break,
            }
        }
    });
    server.wait();
}

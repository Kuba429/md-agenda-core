use agenda_core::cli::{get_output, CliOutput};
use std::io::Write;

fn main() {
    match get_output() {
        CliOutput::Json(value) => println!("{}", value),
        CliOutput::Bytes(bytes) => {
            let _ = std::io::stdout().write_all(&bytes);
        }
        CliOutput::Error(message) => {
            eprintln!("{}", message);
            std::process::exit(1);
        }
    }
}

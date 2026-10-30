use agenda_core::cli::{CliOutput, get_output};
use std::io::{BufWriter, Write};

fn main() {
    match get_output() {
        CliOutput::Json(value) => {
            let mut out = BufWriter::new(std::io::stdout().lock());
            let _ = serde_json::to_writer(&mut out, &value);
            let _ = out.write_all(b"\n");
            let _ = out.flush();
        }
        CliOutput::Bytes(bytes) => {
            let _ = std::io::stdout().write_all(&bytes);
        }
        CliOutput::Error(message) => {
            eprintln!("{}", message);
            std::process::exit(1);
        }
    }
}

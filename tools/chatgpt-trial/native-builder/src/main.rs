use std::io::{self, Write};
use violet_native_build::{compile, read_request, Tools};
fn main() {
    let result = read_request(io::stdin().lock()).and_then(|r| compile(&r, &Tools::installed()));
    match result {
        Ok((receipt, elf)) => {
            let mut out = io::stdout().lock();
            if serde_json::to_writer(&mut out, &receipt).is_err()
                || out.write_all(b"\n").is_err()
                || out.write_all(&elf).is_err()
            {
                std::process::exit(1);
            }
        }
        Err(e) => {
            let _ = writeln!(io::stderr(), "{e}");
            std::process::exit(1);
        }
    }
}

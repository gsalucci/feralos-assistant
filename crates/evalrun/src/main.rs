fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = Vec::new();
    let result = evalrun::cli::run_cli(&args, &mut out);
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(2);
    }
    use std::io::Write as _;
    let _ = std::io::stdout().write_all(&out);
}

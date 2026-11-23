fn main() {
    std::process::exit(assistant::cli::run(std::env::args().skip(1).collect()));
}

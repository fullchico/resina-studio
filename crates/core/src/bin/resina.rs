fn main() { std::process::exit(resina_core::cli::run(&std::env::args().skip(1).collect::<Vec<_>>())) }

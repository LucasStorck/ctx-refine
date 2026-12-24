use clap::Parser;
use ctx_refine::cli::Cli;

fn main() -> anyhow::Result<()> {
    Cli::parse().run()
}

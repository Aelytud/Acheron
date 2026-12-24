mod serve;

use std::io::BufRead as _;
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use kronos_config::Source;

use acheron_core::Config;

#[derive(Debug, Parser)]
#[command(
    name = "acheron",
    version,
    about = "Acheron: self-hosted streaming for your sources and your library"
)]
struct Cli {
    /// Path to `acheron.yaml` (default: `./acheron.yaml` if present).
    #[arg(long, short, env = "ACHERON_CONFIG", global = true)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Run the API server (API on `server.bind`, health + metrics on `server.admin_bind`).
    Serve,
    /// Load and validate the configuration (including environment overrides).
    ValidateConfig,
    /// Print or write the JSON Schema of `acheron.yaml`.
    Schema {
        #[arg(long, short)]
        output: Option<PathBuf>,
    },
    /// Read a password from stdin and print its argon2id hash for `auth.local.users`.
    HashPassword,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let source = Source {
        path: cli.config.clone(),
    };

    match cli.command {
        Commands::Schema { output } => {
            kronos_config::write_schema::<Config>(output.as_deref())?;
            Ok(())
        }
        Commands::HashPassword => {
            let mut line = String::new();
            std::io::stdin().lock().read_line(&mut line)?;
            let password = line.trim_end_matches(['\r', '\n']);
            anyhow::ensure!(!password.is_empty(), "empty password");
            println!("{}", kronos_auth::hash_password(password)?);
            Ok(())
        }
        Commands::ValidateConfig => {
            kronos_config::load::<Config>(&source)?;
            println!("configuration is valid");
            Ok(())
        }
        Commands::Serve => serve::serve(source).await,
    }
}

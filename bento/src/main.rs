use bento::contract::agent::Agent;
use bento::contract::names::EnvName;
use bento::contract::protocol::{AgentParams, SecretParams, SecretValue, SecretsSetParams};
use bento::serve::core::Bento;
use clap::{Parser, Subcommand};
use serde::Serialize;
use std::io::Read;
use std::process::ExitCode;

/// Install, configure and run coding agents.
#[derive(Parser)]
#[command(name = "bento", version)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Serve the bento protocol on standard input and output.
    Serve,
    /// The agents bento installs.
    #[command(subcommand)]
    Agents(AgentsCmd),
    /// Secrets, by name; no command prints a value.
    #[command(subcommand)]
    Secrets(SecretsCmd),
}

#[derive(Subcommand)]
enum AgentsCmd {
    /// Each agent's packages, pinned and installed.
    List,
    /// Install an agent's pinned packages.
    Install {
        #[arg(value_parser = parse_agent)]
        agent: Agent,
    },
}

#[derive(Subcommand)]
enum SecretsCmd {
    /// Set a secret; its value is read from standard input.
    Set {
        #[arg(value_parser = parse_name)]
        name: EnvName,
    },
    /// Remove a secret.
    Delete {
        #[arg(value_parser = parse_name)]
        name: EnvName,
    },
    /// The names of the secrets that are set.
    List,
}

fn parse_agent(s: &str) -> Result<Agent, String> {
    serde_json::from_value(serde_json::Value::from(s)).map_err(|_| {
        let ids: Vec<_> = Agent::ALL.iter().map(|a| a.id()).collect();
        format!("expected one of {}", ids.join(", "))
    })
}

fn parse_name(s: &str) -> Result<EnvName, String> {
    EnvName::parse(s).map_err(|e| e.to_string())
}

fn print<T: Serialize>(r: Result<T, bento::contract::error::Error>) -> ExitCode {
    match r {
        Ok(v) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&v).expect("a result serializes")
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("bento: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let bento = match Bento::from_process() {
        Ok(b) => b,
        Err(e) => {
            eprintln!("bento: {e}");
            return ExitCode::FAILURE;
        }
    };
    match cli.command {
        Cmd::Serve => {
            match bento::serve::serve(&bento, std::io::stdin().lock(), std::io::stdout().lock()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("bento: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Cmd::Agents(AgentsCmd::List) => print(Ok(bento.agents_list())),
        Cmd::Agents(AgentsCmd::Install { agent }) => {
            print(bento.agents_install(AgentParams { agent }))
        }
        Cmd::Secrets(SecretsCmd::Set { name }) => {
            let mut value = String::new();
            if let Err(e) = std::io::stdin().read_to_string(&mut value) {
                eprintln!("bento: reading the value: {e}");
                return ExitCode::FAILURE;
            }
            let value = value
                .strip_suffix('\n')
                .map(|v| v.strip_suffix('\r').unwrap_or(v))
                .unwrap_or(&value)
                .to_owned();
            print(bento.secrets_set(SecretsSetParams {
                name,
                value: SecretValue::from(value),
            }))
        }
        Cmd::Secrets(SecretsCmd::Delete { name }) => {
            print(bento.secrets_delete(SecretParams { name }))
        }
        Cmd::Secrets(SecretsCmd::List) => print(bento.secrets_list()),
    }
}

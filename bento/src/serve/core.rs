//! One typed function per served method (design §10). `bento serve` and
//! the CLI both call these; a mutating one holds the home lock.

use crate::agents::env::EnvMap;
use crate::contract::agent::Agent;
use crate::contract::error::Error;
use crate::contract::protocol::*;
use crate::install;
use crate::store::home::Home;
use crate::store::lock::HomeLock;
use crate::store::secrets;

pub struct Bento {
    pub home: Home,
    /// The environment bento was started with; child processes inherit it.
    pub inherited: EnvMap,
}

impl Bento {
    pub fn from_process() -> Result<Bento, Error> {
        let inherited: EnvMap = std::env::vars_os().collect();
        Ok(Bento {
            home: Home::resolve(&inherited)?,
            inherited,
        })
    }

    pub fn initialize(&self, p: InitializeParams) -> Result<InitializeResult, Error> {
        if p.protocol_version != PROTOCOL_VERSION {
            return Err(Error::UnsupportedVersion {
                requested: p.protocol_version,
                supported: PROTOCOL_VERSION,
            });
        }
        Ok(InitializeResult {
            protocol_version: PROTOCOL_VERSION,
            bento_version: env!("CARGO_PKG_VERSION").to_owned(),
            agents: Agent::ALL.to_vec(),
        })
    }

    pub fn agents_list(&self) -> AgentsListResult {
        AgentsListResult {
            agents: Agent::ALL
                .iter()
                .map(|a| install::status(&self.home, *a))
                .collect(),
        }
    }

    pub fn agents_install(&self, p: AgentParams) -> Result<AgentsInstallResult, Error> {
        let lock = HomeLock::acquire(&self.home)?;
        install::install(&lock, p.agent, &self.inherited)
    }

    pub fn secrets_set(&self, p: SecretsSetParams) -> Result<Empty, Error> {
        let lock = HomeLock::acquire(&self.home)?;
        secrets::set(&lock, p.name, p.value).map(|()| Empty {})
    }

    pub fn secrets_delete(&self, p: SecretParams) -> Result<Empty, Error> {
        let lock = HomeLock::acquire(&self.home)?;
        secrets::delete(&lock, &p.name).map(|()| Empty {})
    }

    pub fn secrets_list(&self) -> Result<SecretsListResult, Error> {
        secrets::names(&self.home).map(|names| SecretsListResult { names })
    }
}

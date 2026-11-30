//! Which agent to run, from the name a person configured.

use agent_client_protocol::AcpAgent;

/// A name that is none of the agents [`agent`] knows, and not a command this
/// build can run.
///
/// `Display` and `Debug` are written by hand, through `loggable`, never
/// printing the configured line itself: the library's own parse failure
/// puts the whole line in the cause's `data`, and a line configured as a
/// command may carry an inline `env KEY=value`.
#[derive(thiserror::Error)]
pub struct UnknownAgent(#[source] agent_client_protocol::Error);

impl std::fmt::Display for UnknownAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "not an agent srava knows, nor a command srava can run: {}",
            crate::loggable(&self.0)
        )
    }
}

impl std::fmt::Debug for UnknownAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("UnknownAgent")
            .field(&crate::loggable(&self.0))
            .finish()
    }
}

/// Which agent to run, from the name a person configured: `claude` — also
/// what an empty name means — `codex`, or a command line of its own.
///
/// Here rather than in the binary because the answer is a wire-format type,
/// and this is the only crate that knows one.
///
/// # Errors
///
/// [`UnknownAgent`] when the name is neither a known agent nor a command.
pub fn agent(which: &str) -> Result<AcpAgent, UnknownAgent> {
    match which {
        "codex" => Ok(AcpAgent::codex()),
        "" | "claude" => Ok(AcpAgent::claude_agent()),
        other => other.parse::<AcpAgent>().map_err(UnknownAgent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A configured line with no command, only environment assignments, is
    /// the shape most likely to carry a secret — and the one this build
    /// cannot run. Neither the source of that failure nor the secret in the
    /// command line it was configured with may reach a log.
    #[test]
    fn an_unknown_agent_error_carries_its_cause_and_never_prints_the_command() {
        let secret = "API_KEY=super-secret-value";
        let error = agent(secret).expect_err("no command, only an env assignment");

        assert!(
            std::error::Error::source(&error).is_some(),
            "UnknownAgent must carry its cause as a source"
        );
        let displayed = error.to_string();
        let debugged = format!("{error:?}");
        assert!(!displayed.contains(secret), "{displayed}");
        assert!(!debugged.contains(secret), "{debugged}");
    }
}

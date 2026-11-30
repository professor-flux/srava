//! Runs the configured agent on Agent Link (`launcher/docs/design.md` §3,
//! Connecting): the link then reports `Left` however the agent's life ends,
//! including when there is no agent to start; and replaces it when the person
//! switches (`launcher/docs/design.md` §3, Life).

use std::sync::{Arc, Mutex, PoisonError};

use srava_agent_link::AgentLink;
use srava_connect::Live;

/// Runs the agent `which` names on `link`, serving until it leaves.
pub(crate) fn run(link: &Arc<srava_agent_link::Client>, which: &str) {
    let adapter = match srava_agent_link::agent(which) {
        Ok(adapter) => adapter,
        Err(e) => {
            tracing::error!(error = %e, "SRAVA_AGENT is not a command");
            // No agent will run, so the link says so, as an agent that
            // left: whoever waits on it is told.
            link.not_launched();
            return;
        }
    };
    if let Err(e) = futures::executor::block_on(Arc::clone(link).run(adapter)) {
        tracing::error!(error = %e, "the agent could not be reached");
    }
}

/// The agent running now, and how to change it.
pub(crate) struct Agents {
    live: Arc<Live>,
    current: Mutex<Arc<srava_agent_link::Client>>,
}

impl Agents {
    /// Connects the components to a new link and runs the agent `which`
    /// names on it, on a thread of its own, because `run` serves the
    /// connection until the agent closes it.
    ///
    /// A connection that cannot be made is not fatal. The chord still works
    /// and the capture still runs; the link reports `Left`, so a prompt made
    /// then is shown failed: no session can be opened
    /// (`launcher/docs/design.md` §3, Life).
    pub(crate) fn start(live: Arc<Live>, which: &str) -> std::io::Result<Arc<Self>> {
        let first = launch(&live, which)?;
        Ok(Arc::new(Self {
            live,
            current: Mutex::new(first),
        }))
    }

    /// Ends the agent running and runs the one `which` names in its place.
    /// The old one is ended first, so its `Left` withdraws its questions
    /// from the components before they are replaced. Nothing is dropped
    /// when the new one cannot start: the old one is already gone.
    pub(crate) fn switch(&self, which: &str) -> std::io::Result<()> {
        let old = Arc::clone(&self.current.lock().unwrap_or_else(PoisonError::into_inner));
        old.stop();
        let next = launch(&self.live, which)?;
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = next;
        Ok(())
    }
}

/// A new link, the components connected to it, and the agent run on it.
fn launch(live: &Live, which: &str) -> std::io::Result<Arc<srava_agent_link::Client>> {
    let link = Arc::new(srava_agent_link::Client::new());
    live.replace(Arc::clone(&link) as Arc<dyn AgentLink>);
    let serving = Arc::clone(&link);
    let which = which.to_owned();
    let started = std::thread::Builder::new()
        .name("srava-agent".into())
        .spawn(move || {
            tracing::info!("connecting to the agent");
            run(&serving, &which);
        });
    if let Err(e) = started {
        // No agent will run, so the link says so, as `run` does.
        link.not_launched();
        return Err(e);
    }
    Ok(link)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, PoisonError};

    use srava_agent_link::AgentLink as _;

    use super::*;

    /// A name the command-line parser refuses: an unclosed quote.
    const NOT_A_COMMAND: &str = "\"unterminated";

    #[test]
    fn addressing_with_no_agent_to_start_the_link_reports_left() {
        assert!(
            srava_agent_link::agent(NOT_A_COMMAND).is_err(),
            "the fixture must name no command"
        );
        let link = Arc::new(srava_agent_link::Client::new());
        let heard = Arc::new(Mutex::new(Vec::new()));
        let recording = Arc::clone(&heard);
        link.start(Arc::new(move |event| {
            recording
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(format!("{event:?}"));
        }));

        run(&link, NOT_A_COMMAND);

        assert_eq!(
            *heard.lock().unwrap_or_else(PoisonError::into_inner),
            vec!["Left".to_owned()]
        );
    }

    /// What each screen was asked, in order, with the screen's name.
    #[derive(Default)]
    struct Journal(Mutex<Vec<String>>);

    impl Journal {
        fn note(&self, what: &str) {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(what.to_owned());
        }
        fn seen(&self) -> Vec<String> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    struct Sessions(Arc<Journal>);
    impl srava_session_manager::SessionsScreen for Sessions {
        fn start(&self, _: srava_session_manager::Emit<srava_session_manager::Action>) {
            self.0.note("sessions started");
        }
        fn show(&self, panel: srava_session_manager::Panel) {
            self.0.note(&format!("sessions shown {panel:?}"));
        }
    }
    struct Cards(Arc<Journal>);
    impl srava_turn_view::TurnScreen for Cards {
        fn show(&self, turns: Vec<srava_turn_view::Turn>) {
            self.0.note(&format!("cards shown {}", turns.len()));
        }
    }
    struct Questions(Arc<Journal>);
    impl srava_turn_view::QuestionScreen for Questions {
        fn start(&self, _: srava_turn_view::Emit<srava_turn_view::Action>) {
            self.0.note("questions started");
        }
        fn show(&self, questions: Vec<srava_turn_view::Question>) {
            self.0.note(&format!("questions shown {}", questions.len()));
        }
    }
    struct NoPrompts;
    impl srava_prompt_builder::Prompts for NoPrompts {
        fn start(&self, _: srava_prompt_builder::Emit<srava_prompt_builder::Prompt>) {}
    }

    /// The old agent is stopped before the parts are connected to the new
    /// one: its `Left` reaches the screens first, so its questions are
    /// withdrawn while the components that hold them still exist. The order
    /// is seen through the screens, which say so when the old link reports
    /// `Left` and again when the new link's components start.
    #[cfg(unix)]
    #[test]
    fn switching_stops_the_old_agent_before_the_new_one_is_connected() {
        let journal = Arc::new(Journal::default());
        let live = Arc::new(Live::new(srava_connect::Template {
            directory: std::path::PathBuf::from("/work"),
            sessions: Arc::new(Sessions(Arc::clone(&journal))),
            cards: Arc::new(Cards(Arc::clone(&journal))),
            questions: Arc::new(Questions(Arc::clone(&journal))),
            prompts: Arc::new(NoPrompts),
        }));
        // An agent that never answers: alive until it is stopped.
        let agents = Agents::start(Arc::clone(&live), "sleep 60").expect("a thread");
        journal.note("-- switch");

        agents.switch(NOT_A_COMMAND).expect("a thread");

        let seen = journal.seen();
        let at = |what: &str, from: usize| {
            seen.iter()
                .enumerate()
                .skip(from)
                .find(|(_, entry)| entry.as_str() == what)
                .map(|(i, _)| i)
        };
        let switched = at("-- switch", 0).expect("the marker");
        let withdrawn = at("questions shown 0", switched).expect("the old agent's Left");
        let connected = at("questions started", switched).expect("the new agent's parts");
        assert!(
            withdrawn < connected,
            "the new agent was connected before the old one left: {seen:#?}"
        );
    }
}

//! Agent Link's one listener: every event to Session Manager, then to Turn
//! View (`launcher/docs/design.md` §3, Connecting).

use std::sync::Arc;

use srava_agent_link::{AgentLink, Event};
use srava_session_manager::SessionManager;
use srava_turn_view::TurnView;

/// Starts Agent Link once, handing each event to Session Manager and then to
/// Turn View: the link takes one listener, and both components hear
/// everything it reports. Weakly, so the link does not keep alive what owns
/// it.
pub fn listen(link: &dyn AgentLink, sessions: &Arc<SessionManager>, turns: &Arc<TurnView>) {
    let sessions = Arc::downgrade(sessions);
    let turns = Arc::downgrade(turns);
    link.start(Arc::new(move |event: Event| {
        if let Some(sessions) = sessions.upgrade() {
            sessions.heard(event.clone());
        }
        if let Some(turns) = turns.upgrade() {
            turns.heard(event);
        }
    }));
}

//! What a person reads of Turn View's values: how a turn stopped, why it
//! failed, and what is housekeeping. Pure.

use srava_turn_view::{ErrorCode, Failure, Raw, StopReason, Unopened};

use crate::screens::answer::view::ToolCallKind;

/// How a turn stopped, in words when a person needs telling; `None` for an
/// ordinary end, which is for the log.
///
/// ACP says a refusal should be reflected to a person, and one never told
/// cannot tell a refusal from an answer that never came. An ordinary end,
/// and a cancellation a person caused by asking again, are not news.
pub fn stopped(reason: StopReason) -> Option<String> {
    let said = match reason {
        StopReason::EndTurn | StopReason::Cancelled => return None,
        StopReason::Refusal => "The agent declined to answer",
        StopReason::MaxTokens => "The agent ran out of room to answer",
        StopReason::MaxTurnRequests => "The agent stopped after too many steps",
        // A reason this build does not know is still a reason the turn ended.
        _ => "The agent stopped, for a reason srava cannot name",
    };
    Some(said.to_owned())
}

/// Why a turn failed, in words. Every failure is worded: none is for the
/// log alone.
pub fn failed(failure: &Failure) -> String {
    match failure {
        Failure::Refused { code, message } => {
            refused(*code, message, "The agent refused the prompt")
        }
        Failure::Unreadable => UNREADABLE.to_owned(),
        Failure::Unopened(why) => format!("Couldn't open a session: {}", unopened(why)),
        Failure::AgentStopped => STOPPED.to_owned(),
    }
}

/// Why no session could be opened, in words; a lower-case clause, composed
/// after `unopened`'s own colon.
fn unopened(why: &Unopened) -> String {
    match why {
        Unopened::Refused { code, message } => refused(*code, message, "the agent refused"),
        Unopened::Unreadable => UNREADABLE_PHRASE.to_owned(),
        Unopened::AgentGone => "the agent isn't running".to_owned(),
    }
}

/// An answer that could not be read.
const UNREADABLE: &str = "The agent's answer could not be read";

/// The same, lower-case, for `unopened`'s composed sentence.
const UNREADABLE_PHRASE: &str = "the agent's answer could not be read";

/// A prompt that waited behind a cancelled one, never sent.
const STOPPED: &str = "The agent stopped before this was sent";

/// A reply cut off by a newer question in its session. Without it a
/// cancelled answer and a slow one look identical.
pub const SUPERSEDED: &str = "That question was replaced by a newer one.";

/// A reply the agent left before finishing.
pub const AGENT_GONE: &str = "The agent is no longer available.";

/// A refusal in the agent's message, or by its code when it gave none.
fn refused(code: ErrorCode, message: &str, otherwise: &str) -> String {
    if message.trim().is_empty() {
        format!("{otherwise} (code {})", i32::from(code))
    } else {
        message.to_owned()
    }
}

/// The word the answer card shows while the current call runs, by its
/// kind; a kind with no word of its own, or none named, is `Working`.
pub const fn working(kind: Option<ToolCallKind>) -> &'static str {
    match kind {
        Some(ToolCallKind::Think) => THINKING,
        Some(ToolCallKind::Execute) => "Running",
        Some(ToolCallKind::Read) => "Reading",
        Some(ToolCallKind::Edit) => "Editing",
        Some(ToolCallKind::Search) => "Searching",
        Some(ToolCallKind::Fetch) => "Fetching",
        Some(
            ToolCallKind::Delete
            | ToolCallKind::Move
            | ToolCallKind::SwitchMode
            | ToolCallKind::Other,
        )
        | None => "Working",
    }
}

/// The agent reasoning, or a call of the think kind.
pub const THINKING: &str = "Thinking";

/// Whether a message is an implementation's own rather than ACP's.
///
/// ACP reserves the leading underscore for these, as it reserves `_meta`.
/// Keyed on the prefix, so the next one is known too.
pub fn is_an_extension(raw: &Raw) -> bool {
    raw.method().starts_with('_')
}

#[cfg(test)]
mod tests {
    use srava_turn_view::{ErrorCode, Failure, Raw, StopReason, Unopened};

    use super::*;

    fn refused(message: &str) -> Failure {
        Failure::Refused {
            code: ErrorCode::from(-32603),
            message: message.to_owned(),
        }
    }

    /// Every text srava words for a person starts with a capital; an agent's
    /// own message is shown as it sent it.
    #[test]
    fn carried_every_worded_stop_and_failure_starts_with_a_capital() {
        let capital = |s: &str| s.chars().next().is_some_and(char::is_uppercase);
        for reason in [
            StopReason::Refusal,
            StopReason::MaxTokens,
            StopReason::MaxTurnRequests,
        ] {
            let said = stopped(reason).expect("worded");
            assert!(capital(&said), "{said}");
        }
        for failure in [
            refused(" "),
            Failure::Unreadable,
            Failure::AgentStopped,
            Failure::Unopened(Unopened::AgentGone),
            Failure::Unopened(Unopened::Unreadable),
        ] {
            let said = failed(&failure);
            assert!(capital(&said), "{said}");
        }
    }

    #[test]
    fn carried_an_ordinary_end_is_not_worded_for_a_person() {
        assert_eq!(stopped(StopReason::EndTurn), None);
        assert_eq!(stopped(StopReason::Cancelled), None);
    }

    #[test]
    fn carried_the_stops_a_person_needs_are_worded() {
        for reason in [
            StopReason::Refusal,
            StopReason::MaxTokens,
            StopReason::MaxTurnRequests,
        ] {
            assert!(stopped(reason).is_some(), "{reason:?} went unsaid");
        }
    }

    #[test]
    fn carried_a_refusal_is_worded_by_its_message() {
        assert_eq!(
            failed(&refused("the prompt was too large")),
            "the prompt was too large"
        );
    }

    #[test]
    fn carried_a_refusal_with_no_message_is_worded_by_its_code() {
        assert!(failed(&refused(" ")).contains("-32603"));
    }

    #[test]
    fn carried_an_unreadable_answer_is_worded() {
        assert_eq!(
            failed(&Failure::Unreadable),
            "The agent's answer could not be read"
        );
    }

    #[test]
    fn carried_a_prompt_the_agent_stopped_before_sending_is_worded() {
        assert_eq!(
            failed(&Failure::AgentStopped),
            "The agent stopped before this was sent"
        );
    }

    #[test]
    fn carried_a_prompt_no_session_took_says_why() {
        let refused = Unopened::Refused {
            code: ErrorCode::from(-32000),
            message: "no sessions today".to_owned(),
        };
        assert_eq!(
            failed(&Failure::Unopened(refused)),
            "Couldn't open a session: no sessions today"
        );
        let silent = Unopened::Refused {
            code: ErrorCode::from(-32000),
            message: String::new(),
        };
        assert_eq!(
            failed(&Failure::Unopened(silent)),
            "Couldn't open a session: the agent refused (code -32000)"
        );
        assert_eq!(
            failed(&Failure::Unopened(Unopened::Unreadable)),
            "Couldn't open a session: the agent's answer could not be read"
        );
        assert_eq!(
            failed(&Failure::Unopened(Unopened::AgentGone)),
            "Couldn't open a session: the agent isn't running"
        );
    }

    #[test]
    fn carried_an_extensions_message_is_known_by_its_prefix() {
        assert!(is_an_extension(&Raw::new(
            "_auth/status_update",
            serde_json::Value::Null
        )));
        assert!(!is_an_extension(&Raw::new(
            "session/update",
            serde_json::Value::Null
        )));
    }
}

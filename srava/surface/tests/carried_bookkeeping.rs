//! `carried` (design §2, "Nothing is lost"), at the surfaces that render.
//!
//! "Everything the agent sends reaches a surface. A kind this system has no
//! particular rendering for is shown plainly; a kind the schema itself does
//! not name arrives as an unnamed thing and is shown plainly too. Neither is
//! dropped, and neither prevents the rest of the message from arriving."
//!
//! The last clause is the one a surface can break on its own. What the agent
//! sends reaches the answer card through `answer::turns::TurnCards`, tested there;
//! the answer card decides here what stays off its face.

// ── the answer card: what is kept off its face ──────────────────────────
//
// The last clause at the seam that decides it: whether an event reaches
// `reduce` at all. Here rather than beside the host's `surfaces::answer`,
// where it could only be a unit test beside a window.

mod kept_off {
    use agent_client_protocol_schema::v1::{
        ContentChunk, MessageId, SessionInfoUpdate, SessionUpdate,
    };
    use srava_surface::screens::answer;
    use srava_surface::screens::answer::ReplyId;
    use srava_surface::screens::answer::Told;
    use srava_surface::screens::answer::event::{AgentEvent, Unrecognised};
    use srava_surface::screens::answer::screen::{Face, Screen, reduce};

    /// Builds a `Told` carrying one chunk of an agent message, the same
    /// shape `screen.rs`'s own tests build.
    fn chunk(id: &str, text: &str) -> Told {
        let mut c = ContentChunk::new(text.into());
        c.message_id = Some(MessageId::new(id));
        Told::FromAgent(
            None,
            AgentEvent::Named(Box::new(SessionUpdate::AgentMessageChunk(c))),
        )
    }

    /// Session bookkeeping arriving mid-turn: a named update `view.rs` folds
    /// into `Housekeeping` rather than the agent's own text or reasoning.
    fn session_bookkeeping() -> Told {
        Told::FromAgent(
            None,
            AgentEvent::Named(Box::new(SessionUpdate::SessionInfoUpdate(
                SessionInfoUpdate::default(),
            ))),
        )
    }

    /// The other source of `Housekeeping`: an unnamed event about the
    /// session itself, arriving before anything is drawn.
    fn session_opened() -> Told {
        Told::FromAgent(
            None,
            AgentEvent::Bookkeeping(Unrecognised::new(r#"{"sessionId":"abc"}"#)),
        )
    }

    fn finished() -> ReplyId {
        ReplyId::new(1)
    }

    /// `keeps_off_the_screen`'s whole job: bookkeeping arriving mid-turn
    /// (either shape `view.rs` folds into `Housekeeping`) is kept off the
    /// screen; a turn ending that happens to draw as `Housekeeping` too
    /// (`Told::Abandoned`) is not, because `reduce` still needs to see it.
    #[test]
    fn carried_only_session_bookkeeping_is_kept_off_the_screen() {
        assert!(answer::keeps_off_the_screen(&session_bookkeeping()).is_some());
        assert!(answer::keeps_off_the_screen(&session_opened()).is_some());
        assert!(
            answer::keeps_off_the_screen(&Told::Abandoned(finished())).is_none(),
            "a turn ending must still reach reduce, however it draws"
        );
        assert!(answer::keeps_off_the_screen(&chunk("m1", "hello")).is_none());
    }

    /// The defect this module exists to close, pinned directly on
    /// `screen.face` rather than through a `TurnFinished` that would mask
    /// it: `reduce` keeps `screen.reply` apart from `screen.face`, so a
    /// `TurnFinished` right after bookkeeping still parses the buffer
    /// correctly regardless of what `face` was poisoned to in between —
    /// that survival is real but proves nothing about this defect.
    /// What the defect actually breaks is what is on screen *between* the
    /// chunk and the turn ending: a streaming reply is what a person is
    /// reading right then, and the old ordering — call `reduce`
    /// unconditionally, then check `Housekeeping` only to decide whether to
    /// draw — leaves `screen.face` as `Face::Plain` with the bookkeeping
    /// text the moment `reduce` runs on it, before any check happens at
    /// all. Skipping the draw after that point is too late: the state a
    /// later draw (the next chunk, the next tool update) renders from has
    /// already been overwritten.
    ///
    /// Mirrors `show`'s own logic — check `keeps_off_the_screen` before
    /// calling `reduce` at all, rather than calling `reduce` and checking
    /// afterward — because `show` itself needs a real window to construct
    /// against (see the comment above this section). Run against the old
    /// ordering (call `reduce` unconditionally, then check
    /// `keeps_off_the_screen` only to decide the `return`) this fails: after
    /// the bookkeeping event, `screen.face` is `Face::Plain`, not
    /// `Face::Streaming`, because the call already happened.
    #[test]
    fn carried_a_mid_turn_housekeeping_event_does_not_poison_the_face() {
        let mut screen = Screen::default();

        for shown in [chunk("m1", "the actual reply"), session_bookkeeping()] {
            if answer::keeps_off_the_screen(&shown).is_some() {
                continue;
            }
            reduce(&mut screen, &shown);
        }

        assert_eq!(
            screen.face,
            Face::Streaming {
                id: "m1".to_owned(),
                text: "the actual reply".to_owned(),
            },
            "bookkeeping arriving mid-turn must not overwrite the face a person is reading"
        );
    }
}

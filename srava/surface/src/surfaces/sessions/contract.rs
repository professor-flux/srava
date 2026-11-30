//! What the sessions panel is told and what it may say, typed on both sides;
//! `app/src/bindings.ts` is generated from these.
//!
//! Nothing here decides anything. The panel is Session Manager's `Panel`,
//! spelled for the page; what a person does is Session Manager's `Action`.

use serde::{Deserialize, Serialize};
use specta::Type;
use srava_session_manager::{Action, SessionId};

use crate::bridge::newest::Said;
use crate::bridge::page::Told;
use crate::screens::sessions::conversation::{self, Exchanged, Mark, Recent};
use crate::screens::sessions::{
    At as Worked, CLOSED, Row as Drawn, Standing as Stands, Titled, Touched, placeholder, rows,
    standing, titled,
};
use crate::surfaces::answer::contract::{Block, Tool, wire_tool};

/// What the sessions panel is told to draw.
///
/// No `Debug`: a session's title is the agent's text and may name a
/// person's work.
#[derive(Clone, PartialEq, Serialize, Type)]
pub(crate) struct SessionsPanel {
    /// How the agent's sessions are known.
    listing: Listing,
    /// Every session the list draws, open or listed, in the order it draws
    /// them, each as it reads (`screens::sessions::rows`).
    rows: Vec<Row>,
    /// Whether a request is outstanding, so the page can say it is asking
    /// rather than show a stale list as though it were fresh.
    asking: bool,
    /// Why the last thing a person asked for was refused.
    refused: Option<String>,
    /// The conversation a person opened beside the list, if any.
    conversation: Option<Conversation>,
    /// Whether the panel only peeks from under the notch: the page draws its
    /// handle, not the list.
    peeking: bool,
}

/// One row of the list, as `screens::sessions::Row` decided it.
#[derive(Clone, PartialEq, Serialize, Type)]
pub(crate) struct Row {
    /// What goes back when a person picks it. Never drawn as the label: an
    /// identifier is the agent's to choose and is not a name.
    id: String,
    title: String,
    /// Where it works, when that does not already name the row.
    cwd: Option<String>,
    at: Option<At>,
    /// Whether srava holds it open, so picking it chooses it rather than
    /// loading it again.
    open: bool,
    current: bool,
    /// How the newest reply begins, on one line.
    reply: Option<String>,
    /// Said in place of the reply while it is still coming.
    running: Option<String>,
    /// The region last drawn over, cut out, as a `data:` URL.
    mark: Option<String>,
}

/// When a row was last worked in (`screens::sessions::At`).
#[derive(Clone, PartialEq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum At {
    /// Milliseconds since the Unix epoch, spelled by the page in the
    /// person's locale.
    Instant {
        #[specta(type = specta_typescript::Number)]
        ms: u64,
    },
    /// The agent's `updated_at`, as it spelled it.
    Agent { text: String },
    /// Words to show as they are.
    Words { text: String },
}

impl Row {
    fn of(row: Drawn) -> Self {
        Self {
            id: row.id.0.to_string(),
            title: row.title,
            cwd: row.cwd,
            at: row.at.map(|at| match at {
                Worked::Instant(ms) => At::Instant { ms },
                Worked::Agent(text) => At::Agent { text },
                Worked::Words(text) => At::Words {
                    text: text.to_owned(),
                },
            }),
            open: row.open,
            current: row.current,
            reply: row.reply,
            running: row.running.map(str::to_owned),
            mark: row.mark.as_ref().map(data_url),
        }
    }
}

/// One session's conversation, drawn beside the list.
///
/// No `Debug`: it is a person's words and the agent's.
#[derive(Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Conversation {
    id: String,
    /// What heads it: what the person first asked in it, or the agent's
    /// title when nothing asked is known (`conversation::heading`).
    title: Option<String>,
    /// The agent's title, beneath, when it says something else.
    agent_title: Option<String>,
    exchanges: Vec<Exchange>,
    /// Where its session stands: open, it is drawn and written to.
    standing: Standing,
    /// What the field says where words go.
    placeholder: String,
    /// Said in the conversation when its session is neither open nor
    /// loading.
    note: Option<String>,
}

/// `screens::sessions::Standing`, as the page switches on it.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Standing {
    Open,
    Loading,
    Closed,
}

/// One thing asked and what came of it.
#[derive(Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Exchange {
    asked: String,
    /// The reply, in the shapes the answer card draws: parsed whole once
    /// over, as far as it has come while its turn runs.
    blocks: Vec<Block>,
    /// What the closed row over the reasoning and tool lines says
    /// (`conversation::steps`); `null` when there are neither, and no row.
    steps: Option<String>,
    /// The agent's reasoning, when it gave any.
    thinking: Option<String>,
    /// Each tool call's line, as the conversation draws it.
    tools: Vec<Tool>,
    /// What has no drawing of its own, as text, in order.
    plain: Vec<String>,
    state: ExchangeState,
    /// The region drawn over while asking, cut out, as a `data:` URL.
    mark: Option<String>,
}

#[derive(Clone, PartialEq, Serialize, Type)]
#[serde(tag = "state", rename_all = "camelCase")]
pub(crate) enum ExchangeState {
    Done,
    Running,
    Stopped { why: String },
}

impl Conversation {
    /// `id`'s conversation, from its exchanges (`conversation::exchanges`):
    /// what Session Manager holds of it, then the turns kept since.
    pub(crate) fn of(
        id: &SessionId,
        panel: &srava_session_manager::Panel,
        all: &[conversation::Exchange],
    ) -> Self {
        use crate::screens::answer::markdown::{parse, parse_partial};

        let open = panel.open.iter().find(|open| open.id == *id);
        let listed = match &panel.listing {
            srava_session_manager::Listing::Listed(sessions, _) => sessions
                .iter()
                .find(|session| session.session_id == *id)
                .and_then(|session| session.title.clone()),
            _ => None,
        };
        let agent = match open.map(|open| titled(&open.info)) {
            Some(Titled::Named(title)) => Some(title),
            Some(Titled::Cleared) => None,
            Some(Titled::Unsaid) | None => listed,
        };
        let heading = conversation::heading(all, agent);
        let stands = standing(panel, id);
        Self {
            id: id.0.to_string(),
            title: heading.title,
            agent_title: heading.agent,
            exchanges: all
                .iter()
                .map(|exchange| {
                    let running = exchange.state == Exchanged::Running;
                    let blocks = if running {
                        parse_partial(&exchange.reply)
                    } else {
                        parse(&exchange.reply)
                    };
                    Exchange {
                        mark: exchange.mark.as_ref().map(data_url),
                        asked: exchange.asked.clone(),
                        blocks: blocks
                            .into_iter()
                            .map(|block| Block::of(block, !running))
                            .collect(),
                        steps: conversation::steps(exchange),
                        thinking: (!exchange.thinking.is_empty())
                            .then(|| exchange.thinking.clone()),
                        tools: exchange.tools.iter().map(wire_tool).collect(),
                        plain: exchange.plain.clone(),
                        state: match &exchange.state {
                            Exchanged::Done => ExchangeState::Done,
                            Exchanged::Running => ExchangeState::Running,
                            Exchanged::Stopped(why) => ExchangeState::Stopped { why: why.clone() },
                        },
                    }
                })
                .collect(),
            standing: match stands {
                Stands::Open => Standing::Open,
                Stands::Loading => Standing::Loading,
                Stands::Closed => Standing::Closed,
            },
            placeholder: placeholder(stands).to_owned(),
            note: (stands == Stands::Closed).then(|| CLOSED.to_owned()),
        }
    }
}

/// How the agent's sessions are known.
///
/// Three tags, kept apart on the wire as they are in Rust: a page that told
/// an empty list from a failure by the length of an array would be the
/// defect `carried` names, written in TypeScript.
#[derive(Clone, PartialEq, Serialize, Type)]
#[serde(tag = "state", rename_all = "camelCase")]
pub(crate) enum Listing {
    /// Nothing has been asked yet.
    Unasked,
    /// The agent answered, with no sessions or some: the rows are what it
    /// listed and what srava holds open.
    Listed {
        /// The agent listed more than are shown.
        more: bool,
    },
    /// The agent could not be asked, or what came back was not a list.
    Failed { why: String },
}

/// An image as the page's `img` takes it, under the CSP's `img-src data:`.
fn data_url(mark: &Mark) -> String {
    format!("data:{};base64,{}", mark.mime, mark.data)
}

impl SessionsPanel {
    /// `recent` is what srava has seen of each session's newest exchange,
    /// and `touched` when a person last worked in each this run.
    pub(crate) fn of(
        panel: &srava_session_manager::Panel,
        conversation: Option<Conversation>,
        recent: &dyn Fn(&SessionId) -> Recent,
        touched: &Touched,
        peeking: bool,
    ) -> Self {
        use srava_session_manager::Listing as Known;

        Self {
            listing: match &panel.listing {
                Known::Unasked => Listing::Unasked,
                Known::Listed(_, more) => Listing::Listed { more: *more },
                Known::Failed(why) => Listing::Failed { why: why.clone() },
            },
            rows: rows(panel, recent, touched)
                .into_iter()
                .map(Row::of)
                .collect(),
            asking: panel.asking,
            refused: panel.refused.clone(),
            conversation,
            peeking,
        }
    }
}

/// Everything the sessions panel can be told.
#[derive(Clone, Serialize, Type)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub(crate) enum SessionsTold {
    Panel(SessionsPanel),
}

impl Told for SessionsTold {
    fn kind(&self) -> &'static str {
        match self {
            Self::Panel(_) => "panel",
        }
    }
}

/// Everything the sessions panel may say. Its `Debug` names only the kind:
/// the identifiers it echoes are the agent's.
#[derive(Clone, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum SessionsSaid {
    Ready,
    Measured {
        #[specta(type = specta_typescript::Number)]
        width: f64,
        #[specta(type = specta_typescript::Number)]
        height: f64,
    },
    /// Ask for the next page of the listing.
    More,
    /// Open a new session.
    New,
    /// Load a listed session, by the identifier it was drawn with.
    Load {
        id: String,
    },
    /// Make an open session the current one.
    Choose {
        id: String,
    },
    /// A person is done with the panel.
    Close,
    /// Write to the session whose conversation is open, by the identifier
    /// it was drawn with: its words.
    Ask {
        id: String,
        text: String,
    },
    /// Put the conversation away, keeping the list.
    Unview,
}

impl core::fmt::Debug for SessionsSaid {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "SessionsSaid::{}", self.kind())
    }
}

impl SessionsSaid {
    /// What a person did, as Session Manager's action, if it is one.
    pub(crate) fn action(&self) -> Option<Action> {
        let id = |id: &str| SessionId::new(id);
        match self {
            Self::More => Some(Action::More),
            Self::New => Some(Action::New),
            Self::Load { id: session } => Some(Action::Load(id(session))),
            Self::Choose { id: session } => Some(Action::Choose(id(session))),
            Self::Ready | Self::Measured { .. } | Self::Close | Self::Ask { .. } | Self::Unview => {
                None
            }
        }
    }

    /// The session whose conversation a person opened, when this opens one:
    /// picking a session, from either list, opens its conversation beside
    /// it.
    pub(crate) fn viewed(&self) -> Option<SessionId> {
        match self {
            Self::Load { id } | Self::Choose { id } => Some(SessionId::new(id.as_str())),
            _ => None,
        }
    }
}

impl Said for SessionsSaid {
    fn kind(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Measured { .. } => "measured",
            Self::More => "more",
            Self::New => "new",
            Self::Load { .. } => "load",
            Self::Choose { .. } => "choose",
            Self::Close => "close",
            Self::Ask { .. } => "ask",
            Self::Unview => "unview",
        }
    }
    fn latest_wins(&self) -> bool {
        // Only a measurement: what a person did always counts, and two
        // choices are two choices.
        matches!(self, Self::Measured { .. })
    }
    fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

/// Which screen's component each message reaches (`crate::table`).
impl crate::table::Mounted for SessionsSaid {
    fn screen(&self) -> Option<crate::table::Screen> {
        use crate::table::Screen;
        match self {
            Self::Ready | Self::Measured { .. } | Self::Close | Self::Unview => None,
            Self::Ask { .. } => Some(Screen::Chat),
            Self::More | Self::New | Self::Load { .. } | Self::Choose { .. } => {
                Some(Screen::Sessions)
            }
        }
    }
}
/// What the sessions command reaches.
pub(crate) struct Wired {
    pub(crate) present: std::sync::Arc<super::SessionsPresent>,
    pub(crate) newest: std::sync::Mutex<crate::bridge::newest::Newest<&'static str>>,
}

/// Everything the sessions panel says arrives here, and only from it.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Tauri command takes its arguments by value"
)]
pub(crate) fn sessions(
    webview: tauri::Webview,
    seq: u64,
    said: SessionsSaid,
    wired: tauri::State<'_, Wired>,
) {
    if !super::SPEC.speaks(webview.label()) {
        tracing::warn!(
            from = webview.label(),
            kind = said.kind(),
            "a window posted something that is not its to say"
        );
        return;
    }
    if !crate::table::belongs(&said, crate::table::Window::Sessions) {
        tracing::warn!(
            kind = said.kind(),
            "a page sent a message for a screen its window does not show"
        );
        return;
    }
    let fresh = wired
        .newest
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .fresh(super::SPEC.label, seq, &said);
    if !fresh {
        tracing::debug!(
            seq,
            kind = said.kind(),
            "a post overtaken by a later one of its kind was dropped"
        );
        return;
    }
    if let Some(session) = said.viewed() {
        wired.present.view(Some(session));
    }
    if let Some(action) = said.action() {
        wired.present.act(action);
        return;
    }
    match said {
        SessionsSaid::Ready => wired.present.resend(),
        SessionsSaid::Measured { width, height } => wired.present.measured(width, height),
        SessionsSaid::Close => wired.present.close_panel(),
        SessionsSaid::Ask { id, text } => wired.present.ask(SessionId::new(id), text),
        SessionsSaid::Unview => wired.present.view(None),
        SessionsSaid::More
        | SessionsSaid::New
        | SessionsSaid::Load { .. }
        | SessionsSaid::Choose { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    /// Every message this window's page can send reaches only a screen this
    /// window shows (`surface/docs/design.md` §2, Each screen shown once).
    #[test]
    fn mounted_a_windows_messages_reach_only_its_screens() {
        use crate::table::{Mounted as _, Screen, Window, window};
        let id = || "s1".to_owned();
        let all = [
            (SessionsSaid::Ready, None),
            (
                SessionsSaid::Measured {
                    width: 1.0,
                    height: 1.0,
                },
                None,
            ),
            (SessionsSaid::More, Some(Screen::Sessions)),
            (SessionsSaid::New, Some(Screen::Sessions)),
            (SessionsSaid::Load { id: id() }, Some(Screen::Sessions)),
            (SessionsSaid::Choose { id: id() }, Some(Screen::Sessions)),
            (SessionsSaid::Close, None),
            (
                SessionsSaid::Ask {
                    id: id(),
                    text: id(),
                },
                Some(Screen::Chat),
            ),
            (SessionsSaid::Unview, None),
        ];
        for (said, reaches) in all {
            assert_eq!(said.screen(), reaches, "{}", said.kind());
            if let Some(screen) = reaches {
                assert_eq!(window(screen), Window::Sessions, "{}", said.kind());
            }
        }
    }

    use std::path::PathBuf;

    use agent_client_protocol_schema::v1::SessionInfoUpdate;
    use srava_session_manager::{Listing as KnownListing, Open, Panel, SessionInfo};

    use super::*;
    use crate::screens::sessions::conversation::exchanges;

    fn info(id: &str, title: Option<&str>, updated: Option<&str>) -> SessionInfo {
        SessionInfo::new(SessionId::new(id), PathBuf::from("/work/one"))
            .title(title.map(str::to_owned))
            .updated_at(updated.map(str::to_owned))
    }

    fn open(id: &str, info: SessionInfoUpdate) -> Open {
        Open {
            id: SessionId::new(id),
            info,
            replay: Vec::new().into(),
        }
    }

    fn listed() -> Panel {
        Panel {
            listing: KnownListing::Listed(
                vec![
                    info("s1", Some("the first"), Some("2026-09-22T10:00:00Z")),
                    info("s2", None, None),
                ],
                false,
            ),
            open: vec![open("s1", SessionInfoUpdate::default())],
            current: Some(SessionId::new("s1")),
            loading: Vec::new(),
            asking: false,
            refused: None,
        }
    }

    fn shown(panel: &Panel, touched: &Touched) -> serde_json::Value {
        serde_json::to_value(SessionsPanel::of(
            panel,
            None,
            &|_| Recent::default(),
            touched,
            false,
        ))
        .expect("serialisable")
    }

    /// The panel, in the spelling the sessions page draws: each row as it
    /// reads, decided before it crosses.
    #[test]
    fn a_panel_crosses_in_the_shape_the_sessions_page_draws() {
        assert_eq!(
            shown(&listed(), &Touched::default()),
            serde_json::json!({
                "listing": { "state": "listed", "more": false },
                "rows": [
                    {
                        "id": "s1",
                        "title": "the first",
                        "cwd": "/work/one",
                        "at": { "kind": "agent", "text": "2026-09-22T10:00:00Z" },
                        "open": true,
                        "current": true,
                        "reply": null,
                        "running": null,
                        "mark": null,
                    },
                    {
                        "id": "s2",
                        "title": "/work/one",
                        "cwd": null,
                        "at": null,
                        "open": false,
                        "current": false,
                        "reply": null,
                        "running": null,
                        "mark": null,
                    },
                ],
                "asking": false,
                "refused": null,
                "conversation": null,
                "peeking": false,
            })
        );
    }

    /// The list's order: a session worked in this run first, then one
    /// opened since the list was asked for, then the agent's listing.
    #[test]
    fn a_session_worked_in_leads_the_list() {
        let mut panel = listed();
        panel.open.push(open("s3", SessionInfoUpdate::default()));
        let mut touched = Touched::default();
        touched.touch(&SessionId::new("s2"), 1_000);
        let json = shown(&panel, &touched);
        let ids: Vec<&str> = json["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .filter_map(|row| row["id"].as_str())
            .collect();
        assert_eq!(ids, ["s2", "s3", "s1"]);
        assert_eq!(
            json["rows"][0]["at"],
            serde_json::json!({ "kind": "instant", "ms": 1_000 })
        );
    }

    /// A loaded session's conversation: its replay, then what was kept of
    /// its turns; written to while its session is open.
    #[test]
    fn a_conversation_crosses_as_its_exchanges_and_where_its_session_stands() {
        use agent_client_protocol_schema::v1::{ContentBlock, ContentChunk, SessionUpdate};

        let mut panel = listed();
        panel.open[0].replay = vec![
            SessionUpdate::UserMessageChunk(ContentChunk::new(ContentBlock::from("what is this"))),
            SessionUpdate::AgentThoughtChunk(ContentChunk::new(ContentBlock::from("hmm"))),
            SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from("A **city**."))),
        ]
        .into();
        let s1 = SessionId::new("s1");
        let all = exchanges(&panel.open[0].replay, &[]);
        let json = serde_json::to_value(Conversation::of(&s1, &panel, &all)).expect("serialisable");
        assert_eq!(
            json,
            serde_json::json!({
                "id": "s1",
                "title": "what is this",
                "agentTitle": "the first",
                "exchanges": [{
                    "asked": "what is this",
                    "blocks": [{"block": "para", "spans": [
                        {"span": "text", "text": "A "},
                        {"span": "strong", "text": "city"},
                        {"span": "text", "text": "."},
                    ]}],
                    "steps": "Reasoning",
                    "thinking": "hmm",
                    "tools": [],
                    "plain": [],
                    "state": {"state": "done"},
                    "mark": null,
                }],
                "standing": "open",
                "placeholder": "Write to this session",
                "note": null,
            })
        );
        panel.loading = vec![SessionId::new("s2")];
        let loading = serde_json::to_value(Conversation::of(&SessionId::new("s2"), &panel, &[]))
            .expect("serialisable");
        assert_eq!(loading["standing"], "loading");
        panel.loading.clear();
        let closed = serde_json::to_value(Conversation::of(&SessionId::new("s2"), &panel, &[]))
            .expect("serialisable");
        assert_eq!(closed["standing"], "closed");
        assert_eq!(closed["note"], CLOSED);
    }

    /// An empty list and a failure are different shapes on the wire, so a
    /// page cannot tell them apart by the length of an array.
    #[test]
    fn carried_an_empty_list_and_a_failure_cross_as_different_states() {
        let mut panel = listed();
        panel.listing = KnownListing::Listed(Vec::new(), false);
        let empty = shown(&panel, &Touched::default());
        panel.listing = KnownListing::Failed("the agent refused".to_owned());
        let failed = shown(&panel, &Touched::default());

        assert_eq!(empty["listing"]["state"], "listed");
        assert_eq!(failed["listing"]["state"], "failed");
        assert_eq!(failed["listing"]["why"], "the agent refused");
    }

    /// A refusal crosses beside the list, so a person can choose again
    /// without asking twice.
    #[test]
    fn carried_a_refusal_crosses_beside_the_list() {
        let mut panel = listed();
        panel.refused = Some("no such session".to_owned());
        let json = shown(&panel, &Touched::default());

        assert_eq!(json["refused"], "no such session");
        assert_eq!(json["rows"].as_array().map(Vec::len), Some(2));
    }

    /// An open session is named by the title the agent last gave it.
    #[test]
    fn an_open_session_is_named_by_its_latest_title() {
        let mut panel = listed();
        panel.open = vec![open(
            "s1",
            SessionInfoUpdate::new().title("renamed".to_owned()),
        )];
        assert_eq!(
            shown(&panel, &Touched::default())["rows"][0]["title"],
            "renamed"
        );
    }

    /// A title the agent cleared is cleared: the listing's older title does not
    /// come back.
    #[test]
    fn an_open_session_whose_title_was_cleared_has_none() {
        let mut panel = listed();
        panel.open = vec![open("s1", SessionInfoUpdate::new().title(None::<String>))];
        let json = shown(&panel, &Touched::default());
        assert_eq!(json["rows"][0]["title"], "/work/one", "where it works");
        assert!(json["rows"][0]["cwd"].is_null(), "said once");
    }

    /// Told in the envelope the page's `receive` switches on.
    #[test]
    fn the_sessions_panel_is_told_in_its_envelope() {
        let told = serde_json::to_value(SessionsTold::Panel(SessionsPanel::of(
            &listed(),
            None,
            &|_| Recent::default(),
            &Touched::default(),
            false,
        )))
        .expect("serialisable");
        assert_eq!(told["kind"], "panel");
        assert_eq!(told["value"]["rows"][0]["current"], true);
    }

    /// Each thing a person can do reaches Session Manager as that action,
    /// by the identifier it was drawn with.
    #[test]
    fn what_a_person_did_is_read_as_their_action() {
        let s1 = || SessionId::new("s1");
        for (json, expected) in [
            (r#"{"kind":"more"}"#, Some(Action::More)),
            (r#"{"kind":"new"}"#, Some(Action::New)),
            (r#"{"kind":"load","id":"s1"}"#, Some(Action::Load(s1()))),
            (r#"{"kind":"ask","id":"s1","text":"hi"}"#, None),
            (r#"{"kind":"choose","id":"s1"}"#, Some(Action::Choose(s1()))),
            (r#"{"kind":"close"}"#, None),
            (r#"{"kind":"ready"}"#, None),
        ] {
            let said: SessionsSaid = serde_json::from_str(json).expect("the shape");
            assert_eq!(said.action(), expected, "{json}");
        }
    }

    /// Field names are the contract with the page. A rename on either side
    /// must fail here rather than quietly doing nothing.
    #[test]
    fn an_unknown_kind_fails_rather_than_being_ignored() {
        assert!(serde_json::from_str::<SessionsSaid>(r#"{"kind":"clicked"}"#).is_err());
        assert!(serde_json::from_str::<SessionsSaid>(r#"{"kind":"choose"}"#).is_err());
        // What the list does not offer is not taken from a page either.
        for gone in ["refresh", "resume", "closeSession"] {
            let json = format!(r#"{{"kind":"{gone}","id":"s1"}}"#);
            assert!(
                serde_json::from_str::<SessionsSaid>(&json).is_err(),
                "{gone}"
            );
        }
        // A message names the session it was written in.
        assert!(serde_json::from_str::<SessionsSaid>(r#"{"kind":"ask","text":"hi"}"#).is_err());
    }

    /// Only a measurement is overtaken. Two choices are two choices.
    #[test]
    fn what_a_person_did_is_never_dropped_as_overtaken() {
        assert!(
            SessionsSaid::Measured {
                width: 1.0,
                height: 1.0
            }
            .latest_wins()
        );
        for said in [
            SessionsSaid::More,
            SessionsSaid::New,
            SessionsSaid::Load {
                id: "s1".to_owned(),
            },
            SessionsSaid::Choose {
                id: "s1".to_owned(),
            },
            SessionsSaid::Close,
        ] {
            assert!(!said.latest_wins(), "{} was droppable", said.kind());
        }
    }
}

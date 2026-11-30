//! The protocol values Surface's tests build: permission requests, and the
//! ids they are asked under. Included by the crate's own tests and by its
//! integration tests, so they live in one place.

use agent_client_protocol_schema::rpc::RequestId;
use agent_client_protocol_schema::v1::{
    PermissionOption, PermissionOptionKind, RequestPermissionRequest, SessionId, ToolCallUpdate,
    ToolCallUpdateFields,
};

// ─── the protocol's own values ───────────────────────────────────────────

pub(crate) fn request(id: &str) -> RequestId {
    RequestId::Str(id.to_owned())
}

/// The ordinary pair: a way to allow and a way to decline.
pub(crate) fn both_ways() -> Vec<PermissionOption> {
    vec![
        PermissionOption::new("allow", "Allow", PermissionOptionKind::AllowOnce),
        PermissionOption::new("reject", "Reject", PermissionOptionKind::RejectOnce),
    ]
}

/// A permission request offering `options`, in the session `"a"` — the one
/// almost every turn test reports live before asking (a permission
/// request is credited by the session it names, so this fixture has to name
/// one; a test whose live session is not `"a"` uses
/// [`permission_offering_in`] instead). What the agent wants permission for
/// still does not matter to anything above; that it asked does.
pub(crate) fn permission_offering(options: Vec<PermissionOption>) -> Box<RequestPermissionRequest> {
    permission_offering_in("a", options)
}

/// The same, naming `session` explicitly.
pub(crate) fn permission_offering_in(
    session: &str,
    options: Vec<PermissionOption>,
) -> Box<RequestPermissionRequest> {
    Box::new(RequestPermissionRequest::new(
        SessionId::new(session),
        ToolCallUpdate::new("a tool call", ToolCallUpdateFields::new()),
        options,
    ))
}

/// A permission request a person can actually decline, in the session `"a"`.
pub(crate) fn permission() -> Box<RequestPermissionRequest> {
    permission_offering(both_ways())
}

/// A request to run `command`, titled `title` — the shape an agent's shell
/// tool arrives in, with the call's own input beside its prose.
pub(crate) fn permission_to_run(
    title: &str,
    command: &str,
    description: Option<&str>,
) -> Box<RequestPermissionRequest> {
    let mut input = serde_json::Map::new();
    input.insert("command".to_owned(), serde_json::Value::from(command));
    if let Some(description) = description {
        input.insert(
            "description".to_owned(),
            serde_json::Value::from(description),
        );
    }
    Box::new(RequestPermissionRequest::new(
        "the one session",
        ToolCallUpdate::new(
            "a tool call",
            ToolCallUpdateFields::new()
                .title(title.to_owned())
                .raw_input(serde_json::Value::Object(input)),
        ),
        both_ways(),
    ))
}

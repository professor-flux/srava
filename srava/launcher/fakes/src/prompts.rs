//! Prompt Builder, reduced to handing on what a test builds.

use srava_prompt_builder::{ContentBlock, Emit, Prompt, Prompts as PromptsPort, SessionId, To};

use crate::Line;

/// Holds one listener and hands it whatever a test says a person built.
#[derive(Debug, Default)]
pub struct Prompts {
    line: Line<Prompt>,
}

impl Prompts {
    pub fn new() -> Self {
        Self::default()
    }

    /// A person built a prompt of `blocks` with the chord.
    pub fn build(&self, blocks: Vec<ContentBlock>) {
        self.line.report(Prompt {
            to: To::Current,
            blocks,
        });
    }

    /// A person wrote `blocks` in `session`'s conversation.
    pub fn write(&self, session: SessionId, blocks: Vec<ContentBlock>) {
        self.line.report(Prompt {
            to: To::Session(session),
            blocks,
        });
    }
}

impl PromptsPort for Prompts {
    fn start(&self, listener: Emit<Prompt>) {
        self.line.connect(listener);
    }
}

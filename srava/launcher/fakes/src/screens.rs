//! The screens `wire` is given, as `Recorder`s of what each was shown.

use srava_prompt_builder::{Moment, Sounds};
use srava_session_manager::{Action as SessionAction, Panel, SessionsScreen};
use srava_settings::{Edit, Emit as SettingsEmit, Page, SettingsScreen};
use srava_turn_view::{Action as QuestionAction, Emit, Question, QuestionScreen, Turn, TurnScreen};

use crate::Recorder;

impl SessionsScreen for Recorder<Panel> {
    fn start(&self, _: Emit<SessionAction>) {}
    fn show(&self, panel: Panel) {
        self.record(panel);
    }
}

impl TurnScreen for Recorder<Vec<Turn>> {
    fn show(&self, turns: Vec<Turn>) {
        self.record(turns);
    }
}

impl QuestionScreen for Recorder<Vec<Question>> {
    fn start(&self, _: Emit<QuestionAction>) {}
    fn show(&self, questions: Vec<Question>) {
        self.record(questions);
    }
}

impl SettingsScreen for Recorder<Page> {
    fn start(&self, _: SettingsEmit<Edit>) {}
    fn show(&self, page: Page) {
        self.record(page);
    }
}

impl Sounds for Recorder<Moment> {
    fn play(&self, moment: Moment) {
        self.record(moment);
    }
}

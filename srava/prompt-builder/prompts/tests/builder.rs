//! The builder against substitutes of its own ports: it carries what the
//! gesture decides, drops nothing it should carry and carries nothing late.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use srava_prompt_builder::*;

/// Keeps every `Emit` it is handed, so a test can report through an old one.
struct Keep<T>(Mutex<Vec<Emit<T>>>);
impl<T> Default for Keep<T> {
    fn default() -> Self {
        Self(Mutex::new(Vec::new()))
    }
}
impl<T> Keep<T> {
    fn push(&self, e: Emit<T>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(e);
    }
    fn nth(&self, n: usize) -> Emit<T> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)[n].clone()
    }
    fn last(&self) -> Emit<T> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .expect("started")
            .clone()
    }
}

/// Every port, substituted by one value that records and reports on command.
#[derive(Default)]
struct Hand {
    chord: Keep<Press>,
    taken: Keep<Taken>,
    heard: Keep<Heard>,
    moved: Keep<Point<DisplayPoints>>,
    typed: Keep<Typed>,
    chatted: Keep<Chat>,
    granted: Keep<Grant>,
    waits: Mutex<Vec<(Duration, Emit<()>)>>,
    crops: Keep<Option<Image>>,
    grants: Mutex<Vec<Permission>>,
    listening: Mutex<Vec<Listening>>,
    fields: Mutex<Vec<Field>>,
    drawings: Mutex<Vec<Drawing>>,
    lacking: Mutex<Vec<Vec<Permission>>>,
    moments: Mutex<Vec<Moment>>,
    stops: AtomicUsize,
    chord_stops: AtomicUsize,
    /// When set, `take` reports this at once, inside the call.
    at_once: Mutex<Option<Taken>>,
    /// When set, run once when a gesture's seal is sounded, inside the call.
    on_sealed: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

fn push<T>(m: &Mutex<Vec<T>>, t: T) {
    m.lock().unwrap_or_else(PoisonError::into_inner).push(t);
}
fn seen<T: Clone>(m: &Mutex<Vec<T>>) -> Vec<T> {
    m.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

impl Chord for Hand {
    fn start(&self, e: Emit<Press>) {
        self.chord.push(e);
    }
    fn stop(&self) {
        self.chord_stops.fetch_add(1, Ordering::SeqCst);
    }
}
impl Capture for Hand {
    fn take(&self, e: Emit<Taken>) {
        let now = self
            .at_once
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        match now {
            Some(taken) => e(taken),
            None => self.taken.push(e),
        }
    }
    fn crop(&self, _: Arc<Image>, _: Region, e: Emit<Option<Image>>) {
        self.crops.push(e);
    }
}
impl Speech for Hand {
    fn start(&self, e: Emit<Heard>) {
        self.heard.push(e);
    }
    fn stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
    }
}
impl Pointer for Hand {
    fn watch(&self, e: Emit<Point<DisplayPoints>>) {
        self.moved.push(e);
    }
    fn stop(&self) {}
}
impl Clock for Hand {
    fn after(&self, d: Duration, then: Emit<()>) {
        push(&self.waits, (d, then));
    }
}
impl Grants for Hand {
    fn open(&self, p: Permission) {
        push(&self.grants, p);
    }
}
impl ListeningScreen for Hand {
    fn show(&self, l: Listening) {
        push(&self.listening, l);
    }
}
impl TypingScreen for Hand {
    fn start(&self, e: Emit<Typed>) {
        self.typed.push(e);
    }
    fn show(&self, f: Field) {
        push(&self.fields, f);
    }
}
impl ChatScreen for Hand {
    fn start(&self, e: Emit<Chat>) {
        self.chatted.push(e);
    }
}
impl PointingScreen for Hand {
    fn show(&self, d: Drawing) {
        push(&self.drawings, d);
    }
}
impl PermissionScreen for Hand {
    fn start(&self, e: Emit<Grant>) {
        self.granted.push(e);
    }
    fn show(&self, l: Vec<Permission>) {
        push(&self.lacking, l);
    }
}
impl Sounds for Hand {
    fn play(&self, m: Moment) {
        push(&self.moments, m);
        if m == Moment::Sealed {
            let then = self
                .on_sealed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            if let Some(then) = then {
                then();
            }
        }
    }
}

type Prompted = Arc<Mutex<Vec<Vec<ContentBlock>>>>;

fn unstarted() -> (Arc<Hand>, Arc<PromptBuilder>) {
    let hand = Arc::new(Hand::default());
    let builder = PromptBuilder::new(
        World {
            chord: hand.clone(),
            capture: hand.clone(),
            speech: hand.clone(),
            pointer: hand.clone(),
            clock: hand.clone(),
            grants: hand.clone(),
        },
        Person {
            listening: hand.clone(),
            typing: hand.clone(),
            chat: hand.clone(),
            pointing: hand.clone(),
            permission: hand.clone(),
            sounds: hand.clone(),
        },
    );
    (hand, builder)
}

fn world() -> (Arc<Hand>, Arc<PromptBuilder>, Prompted) {
    let (hand, builder) = unstarted();
    let prompted = listen(&builder);
    (hand, builder, prompted)
}

fn listen(builder: &PromptBuilder) -> Prompted {
    let prompted: Prompted = Arc::default();
    let sink = Arc::clone(&prompted);
    builder.start(Arc::new(move |prompt: Prompt| push(&sink, prompt.blocks)));
    prompted
}

fn near() -> Point<DisplayPoints> {
    Point::new(100, 100)
}

fn snapshot(tag: u8) -> Box<Snapshot> {
    let image = Arc::new(Image {
        bytes: vec![tag],
        mime: MediaType::new("image/png"),
        size: Size::new(960, 540),
    });
    let screen = Screen {
        id: ScreenId::new("a"),
        frame: Rect::new(Point::new(0, 0), Size::new(1920, 1080)),
        image,
    };
    Box::new(
        Snapshot::new(
            Instant::from_millis(i64::from(tag)),
            NonEmpty::new(screen, Vec::new()),
            Point::new(10, 10),
            None,
            None,
        )
        .expect("inside"),
    )
}

fn first_image(blocks: &[ContentBlock]) -> String {
    blocks
        .iter()
        .find_map(|b| match b {
            ContentBlock::Image(i) => Some(i.data.clone()),
            _ => None,
        })
        .expect("a screen")
}

impl Hand {
    fn press(&self, p: Press) {
        self.chord.last()(p);
    }
    fn a_whole_gesture(&self, tag: u8, said: &str) {
        self.press(Press::Down(Source::Spoken, near()));
        self.taken.last()(Taken::Ready(snapshot(tag)));
        self.heard.last()(Heard::Words(Text::new(said)));
        self.press(Press::Up);
        self.heard.last()(Heard::Final(Some(Text::new(said))));
    }
}

#[test]
fn sealed_a_whole_spoken_gesture_hands_one_prompt_to_the_listener() {
    let (hand, _builder, prompted) = world();
    hand.a_whole_gesture(1, "what is this");
    let prompts = seen(&prompted);
    assert_eq!(prompts.len(), 1);
    let ContentBlock::Text(words) = &prompts[0][0] else {
        panic!("words first")
    };
    assert_eq!(words.text, "what is this");
    assert_eq!(seen(&hand.moments), [Moment::Armed, Moment::Sealed]);
}

#[test]
fn sealed_a_chat_message_is_its_words_alone_for_its_session_and_whitespace_sends_nothing() {
    let (hand, builder) = unstarted();
    let prompted: Arc<Mutex<Vec<Prompt>>> = Arc::default();
    let sink = Arc::clone(&prompted);
    builder.start(Arc::new(move |prompt| push(&sink, prompt)));
    let chat = hand.chatted.last();
    let said = |text: &str| Chat {
        session: SessionId::new("s1"),
        text: Text::new(text),
    };
    chat(said("   "));
    assert!(seen(&prompted).is_empty(), "whitespace is not a message");

    chat(said("and one more thing"));
    let prompts = seen(&prompted);
    assert_eq!(prompts.len(), 1);
    assert_eq!(
        prompts[0].blocks,
        vec![ContentBlock::from("and one more thing")],
        "no screen was captured for it"
    );
    assert_eq!(
        prompts[0].to,
        To::Session(SessionId::new("s1")),
        "for the conversation it was written in"
    );
    assert!(seen(&hand.moments).is_empty(), "no gesture was sounded");
}

#[test]
fn sealed_a_prompt_built_before_start_is_handed_on_once_it_starts() {
    let (hand, builder) = unstarted();
    hand.a_whole_gesture(1, "early");
    let prompted = listen(&builder);
    assert_eq!(
        seen(&prompted).len(),
        1,
        "a prompt built before start was dropped"
    );
}

/// A second `start` replaces the listener: the new one is the only one a
/// prompt sealed afterwards reaches.
#[test]
fn a_second_start_replaces_the_listener() {
    let (hand, builder, first) = world();
    let second = listen(&builder);
    hand.a_whole_gesture(1, "after the second start");
    assert!(
        seen(&first).is_empty(),
        "the replaced listener still heard a prompt"
    );
    assert_eq!(seen(&second).len(), 1, "the new listener heard nothing");
}

#[test]
fn sealed_prompts_held_before_start_leave_in_the_order_sealed() {
    let (hand, builder) = unstarted();
    hand.a_whole_gesture(1, "first");
    hand.a_whole_gesture(2, "second");
    let prompted = listen(&builder);
    let p = seen(&prompted);
    assert_eq!(p.len(), 2);
    assert_eq!(first_image(&p[0]), "AQ==");
    assert_eq!(first_image(&p[1]), "Ag==");
}

/// Prompts started while a sealed prompt is still queued: the held one
/// was sealed first, so it leaves first.
#[test]
fn sealed_prompts_held_when_start_lands_mid_step_leave_in_the_order_sealed() {
    let (hand, builder) = unstarted();
    hand.a_whole_gesture(1, "first");
    let prompted: Prompted = Arc::default();
    let sink = Arc::clone(&prompted);
    let weak = Arc::downgrade(&builder);
    // The second seal sounds before its prompt is handed on, so prompts
    // start with the first held and the second still queued.
    *hand
        .on_sealed
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(Box::new(move || {
        if let Some(builder) = weak.upgrade() {
            builder.start(Arc::new(move |prompt: Prompt| push(&sink, prompt.blocks)));
        }
    }));
    hand.a_whole_gesture(2, "second");
    let p = seen(&prompted);
    assert_eq!(p.len(), 2);
    assert_eq!(first_image(&p[0]), "AQ==", "a later prompt left first");
    assert_eq!(first_image(&p[1]), "Ag==");
}

#[test]
fn moment_a_capture_reported_for_a_replaced_gesture_is_not_taken() {
    let (hand, _builder, prompted) = world();
    hand.press(Press::Down(Source::Spoken, near()));
    hand.press(Press::Down(Source::Spoken, near()));
    hand.taken.nth(0)(Taken::Ready(snapshot(1)));
    hand.taken.nth(1)(Taken::Ready(snapshot(2)));
    hand.heard.last()(Heard::Words(Text::new("this")));
    hand.press(Press::Up);
    hand.heard.last()(Heard::Final(Some(Text::new("this"))));
    let prompts = seen(&prompted);
    assert_eq!(prompts.len(), 1);
    assert_eq!(first_image(&prompts[0]), "Ag==");
}

#[test]
fn moment_words_from_a_replaced_gestures_speech_do_not_reach_the_next() {
    let (hand, _builder, prompted) = world();
    hand.press(Press::Down(Source::Spoken, near()));
    hand.taken.last()(Taken::Ready(snapshot(1)));
    hand.press(Press::Down(Source::Spoken, near()));
    hand.taken.last()(Taken::Ready(snapshot(2)));
    hand.press(Press::Up);
    hand.heard.nth(0)(Heard::Final(Some(Text::new("stale"))));
    assert!(
        seen(&prompted).is_empty(),
        "a replaced gesture's final sealed the next"
    );
}

#[test]
fn determinism_the_same_timeline_through_the_builder_builds_the_same_prompts() {
    let run = || {
        let (hand, _builder, prompted) = world();
        hand.a_whole_gesture(1, "a");
        hand.a_whole_gesture(2, "b");
        (seen(&prompted), seen(&hand.listening), seen(&hand.moments))
    };
    let (first, second) = (run(), run());
    assert_eq!(first.0.len(), 2);
    assert_eq!(first, second);
}

#[test]
fn a_port_that_reports_inside_the_call_that_started_it_does_not_deadlock() {
    let (hand, _builder, prompted) = world();
    *hand.at_once.lock().unwrap_or_else(PoisonError::into_inner) = Some(Taken::Ready(snapshot(1)));
    hand.press(Press::Down(Source::Spoken, near()));
    hand.heard.last()(Heard::Words(Text::new("x")));
    hand.press(Press::Up);
    hand.heard.last()(Heard::Final(Some(Text::new("x"))));
    assert_eq!(seen(&prompted).len(), 1);
}

#[test]
fn a_screen_is_shown_its_first_value_then_only_what_changes() {
    let (hand, _builder, _) = world();
    assert_eq!(seen(&hand.listening), [Listening::Hidden]);
    assert_eq!(seen(&hand.fields), [Field::Closed]);
    hand.press(Press::Down(Source::Spoken, near()));
    hand.taken.last()(Taken::Ready(snapshot(1)));
    let drawings = seen(&hand.drawings).len();
    hand.moved.last()(Point::new(101, 101));
    assert_eq!(
        seen(&hand.drawings).len(),
        drawings,
        "a move within a dot redrew the drawing"
    );
    assert_eq!(
        seen(&hand.listening).len(),
        2,
        "a pointer move re-showed the panel"
    );
}

#[test]
fn the_linger_is_timed_by_the_clock_and_hides_the_panel() {
    let (hand, _builder, _) = world();
    hand.a_whole_gesture(1, "hi");
    let (wait, then) = seen(&hand.waits).pop().expect("a linger");
    assert_eq!(wait, Duration::from_secs(2));
    then(());
    assert_eq!(seen(&hand.listening).last(), Some(&Listening::Hidden));
}

/// A refused capture tells the person each time, even when the card from
/// the last refusal was put away (`prompt-builder/docs/design.md` §2,
/// Nothing empty is sent: "the person is told which").
#[test]
fn sealed_every_refused_capture_shows_what_is_lacking_again() {
    let (hand, _builder, _) = world();
    for _ in 0..2 {
        hand.press(Press::Down(Source::Spoken, near()));
        hand.taken.last()(Taken::Refused);
    }
    let told: Vec<_> = seen(&hand.lacking)
        .into_iter()
        .filter(|lacking| !lacking.is_empty())
        .collect();
    assert_eq!(
        told,
        [vec![Permission::Capture], vec![Permission::Capture]],
        "a second refusal told the person nothing"
    );
}

#[test]
fn moment_what_an_earlier_field_reports_does_not_reach_the_next() {
    let (hand, _builder, prompted) = world();
    hand.press(Press::Down(Source::Written, near()));
    hand.taken.last()(Taken::Ready(snapshot(1)));
    hand.press(Press::Up);
    let first = hand.typed.last();
    hand.press(Press::Down(Source::Written, near()));
    hand.taken.last()(Taken::Ready(snapshot(2)));
    hand.press(Press::Up);
    first(Typed::Sent(Text::new("meant for the first")));
    assert!(
        seen(&prompted).is_empty(),
        "the first field's words sealed the second"
    );
}

#[test]
fn moment_an_earlier_field_giving_up_does_not_close_the_next() {
    let (hand, _builder, _) = world();
    hand.press(Press::Down(Source::Written, near()));
    hand.taken.last()(Taken::Ready(snapshot(1)));
    hand.press(Press::Up);
    let first = hand.typed.last();
    hand.press(Press::Down(Source::Written, near()));
    hand.taken.last()(Taken::Ready(snapshot(2)));
    hand.press(Press::Up);
    first(Typed::GaveUp);
    assert_eq!(
        seen(&hand.fields).last(),
        Some(&Field::Open(Text::default()))
    );
}

#[test]
fn open_settings_reaches_the_grants() {
    let (hand, _builder, _) = world();
    hand.granted.last()(Grant::OpenSettings(Permission::Capture));
    assert_eq!(seen(&hand.grants), [Permission::Capture]);
}

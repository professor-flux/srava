//! The contracts Prompt Builder owns (`prompt-builder/docs/design.md` §1):
//! `Prompts`, which it provides; the ports that meet the world; and the
//! ports that meet a person.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

pub use agent_client_protocol_schema::v1::{ContentBlock, SessionId};

pub use crate::nonempty::NonEmpty;
use crate::nonempty::NonEmptyText;
pub use crate::space::{CapturePixels, DisplayPoints, Mapping, Point, Rect, Size};

/// How a port reports. Nothing waits on a person or a device.
pub type Emit<T> = Arc<dyn Fn(T) + Send + Sync>;

/// What Prompt Builder provides: every prompt it builds, handed to one listener.
pub trait Prompts: Send + Sync {
    fn start(&self, listener: Emit<Prompt>);
}

/// A prompt built, and the session it is for.
#[derive(Clone, PartialEq)]
pub struct Prompt {
    pub to: To,
    pub blocks: Vec<ContentBlock>,
}

/// Where it goes and how many blocks, never the words or the screens.
impl fmt::Debug for Prompt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Prompt")
            .field("to", &self.to)
            .field("blocks", &self.blocks.len())
            .finish()
    }
}

/// The session a prompt is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum To {
    /// Whichever is current when it is handed on: a gesture's, which is made
    /// anywhere on the screen and names no session.
    Current,
    /// The one it was written in: a message from a conversation.
    Session(SessionId),
}

/// The chord's edges.
pub trait Chord: Send + Sync {
    fn start(&self, emit: Emit<Press>);
    /// Stops watching; reports nothing more, not even `Lost`.
    fn stop(&self);
}

/// Every screen, and a part of one cut out.
pub trait Capture: Send + Sync {
    /// Reports exactly once.
    fn take(&self, emit: Emit<Taken>);
    /// Reports exactly once: the region cut out, or `None` if it could not be.
    fn crop(&self, image: Arc<Image>, region: Region, emit: Emit<Option<Image>>);
}

/// The words a person says.
pub trait Speech: Send + Sync {
    fn start(&self, emit: Emit<Heard>);
    /// Never discards: ends with a `Final`, with the words or with none
    /// (`prompt-builder/docs/conventions.md`, Writing).
    fn stop(&self);
}

/// Where the pointer goes, in the screen's points.
pub trait Pointer: Send + Sync {
    fn watch(&self, emit: Emit<Point<DisplayPoints>>);
    fn stop(&self);
}

/// Time passing. Every `after` fires once; none replaces another.
pub trait Clock: Send + Sync {
    fn after(&self, wait: Duration, then: Emit<()>);
}

/// Where the system grants what srava lacks.
pub trait Grants: Send + Sync {
    fn open(&self, permission: Permission);
}

pub trait ListeningScreen: Send + Sync {
    /// The whole value, on every change.
    fn show(&self, listening: Listening);
}

pub trait TypingScreen: Send + Sync {
    fn start(&self, emit: Emit<Typed>);
    /// The whole value, on every change.
    fn show(&self, field: Field);
}

/// Where a person writes to the agent with no chord: in a conversation
/// they are reading, words alone.
pub trait ChatScreen: Send + Sync {
    /// Somewhere to report each message a person sends.
    fn start(&self, emit: Emit<Chat>);
}

/// A message a person wrote, and the session whose conversation they wrote
/// it in.
#[derive(Clone, PartialEq, Eq)]
pub struct Chat {
    pub session: SessionId,
    pub text: Text,
}

/// The session and the length, never the words.
impl fmt::Debug for Chat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Chat")
            .field("session", &self.session)
            .field("text", &self.text)
            .finish()
    }
}

/// Takes no click: every click passes through to what is under it.
pub trait PointingScreen: Send + Sync {
    /// The whole value, on every change.
    fn show(&self, drawing: Drawing);
}

pub trait PermissionScreen: Send + Sync {
    fn start(&self, emit: Emit<Grant>);
    /// Everything srava lacks to build a prompt, on every change; empty is
    /// nothing lacking.
    fn show(&self, lacking: Vec<Permission>);
}

pub trait Sounds: Send + Sync {
    fn play(&self, moment: Moment);
}

/// The chord's edges. `Cancel`: another key joined it. `Lost`: the chord can
/// no longer be watched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// How the person asks, and where the pointer was.
    Down(Source, Point<DisplayPoints>),
    Up,
    Cancel,
    Lost,
}

/// How the person asks, fixed when the chord goes down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Spoken,
    Written,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    Ready(Box<Snapshot>),
    Refused,
    Unavailable,
}

/// Milliseconds in an epoch the capture defines. Nothing here reads a clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instant(i64);

impl Instant {
    pub const fn from_millis(ms: i64) -> Self {
        Self(ms)
    }
    pub const fn as_millis(self) -> i64 {
        self.0
    }
}

/// Whichever identifier the platform uses for a display. Opaque here.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScreenId(String);

impl ScreenId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MediaType(String);

impl MediaType {
    pub fn new(media_type: impl Into<String>) -> Self {
        Self(media_type.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A screen's picture, encoded.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub bytes: Vec<u8>,
    pub mime: MediaType,
    pub size: Size<CapturePixels>,
}

impl Image {
    pub const fn bounds(&self) -> Region {
        Rect::of_size(self.size)
    }
}

/// Its length, never its bytes: it is a person's screen.
impl fmt::Debug for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Image")
            .field("bytes", &self.bytes.len())
            .field("mime", &self.mime)
            .field("size", &self.size)
            .finish()
    }
}

/// A part of a screen's picture, in its pixels.
pub type Region = Rect<CapturePixels>;

/// One display, with its picture taken at the same moment. Shared, so
/// showing it costs a pointer, not a copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub id: ScreenId,
    pub frame: Rect<DisplayPoints>,
    pub image: Arc<Image>,
}

impl Screen {
    /// Between this screen's points and its picture's pixels; `None` for a
    /// degenerate extent.
    pub fn mapping(&self) -> Option<Mapping> {
        Mapping::new(self.frame, self.image.size)
    }
}

/// The frontmost window. Its frame stays in the desktop's points: it may
/// span screens.
#[derive(Clone, PartialEq, Eq)]
pub struct Window {
    pub app_id: String,
    pub title: String,
    pub frame: Rect<DisplayPoints>,
}

/// The title's length, never the title.
impl fmt::Debug for Window {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Window")
            .field("app_id", &self.app_id)
            .field("title", &self.title.chars().count())
            .field("frame", &self.frame)
            .finish()
    }
}

/// What was under the pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Referent {
    /// The system named it.
    Element(Element),
    /// The system guessed a region around the pointer.
    Region(Region),
}

#[derive(Clone, PartialEq, Eq)]
pub struct Element {
    pub role: String,
    pub name: Option<String>,
    pub frame: Region,
}

/// The name's length, never the name: it is whatever is on screen.
impl fmt::Debug for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Element")
            .field("role", &self.role)
            .field("name", &self.name.as_ref().map(|n| n.chars().count()))
            .field("frame", &self.frame)
            .finish()
    }
}

/// Every screen as it was when the chord went down, the pointer's first,
/// with the frontmost window and what was under the pointer. Built only by a
/// capture, stamped with when it began, and never edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    at: Instant,
    screens: NonEmpty<Screen>,
    pointer: Point<CapturePixels>,
    window: Option<Window>,
    under: Option<Referent>,
}

impl Snapshot {
    /// `None` when the pointer is outside the first screen's picture: a
    /// pointer outside the capture it belongs to is never sent
    /// (`prompt-builder/docs/design.md` §2, Inside the capture).
    pub fn new(
        at: Instant,
        screens: NonEmpty<Screen>,
        pointer: Point<CapturePixels>,
        window: Option<Window>,
        under: Option<Referent>,
    ) -> Option<Self> {
        if !screens.first().image.bounds().contains(pointer) {
            return None;
        }
        Some(Self {
            at,
            screens,
            pointer,
            window,
            under,
        })
    }
    pub const fn at(&self) -> Instant {
        self.at
    }
    pub const fn screens(&self) -> &NonEmpty<Screen> {
        &self.screens
    }
    pub const fn pointer_screen(&self) -> &Screen {
        self.screens.first()
    }
    pub const fn pointer(&self) -> Point<CapturePixels> {
        self.pointer
    }
    pub const fn window(&self) -> Option<&Window> {
        self.window.as_ref()
    }
    pub const fn under(&self) -> Option<&Referent> {
        self.under.as_ref()
    }
}

/// What a person typed or said. May be empty; never logged.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Text(String);

impl Text {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&NonEmptyText> for Text {
    fn from(text: &NonEmptyText) -> Self {
        Self(text.as_str().to_owned())
    }
}

/// Its length, never the words.
impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Text({} chars)", self.0.chars().count())
    }
}

/// What speech reports. `Words` is everything so far, whole; each replaces
/// the last. `Final` is the last: nothing more will be heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    Words(Text),
    Final(Option<Text>),
    GaveUp,
    Level(Loudness),
}

/// How loud the room was: a proportion of full scale, 0 for silence and 1
/// for a full-scale signal.
///
/// Never NaN and never outside 0 to 1, by construction — which is what lets
/// it be `Eq` though it holds a float, and so what lets every event and
/// effect that carries it stay `Eq`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness(f32);

/// Sound because `new` makes NaN unrepresentable, and on every other `f32`
/// equality is an equivalence.
impl Eq for Loudness {}

impl Loudness {
    /// A room with nothing in it.
    pub const SILENCE: Self = Self(0.0);

    /// Any reading, made one: a NaN or a negative is silence, and anything
    /// past full scale is full scale.
    pub fn new(reading: f32) -> Self {
        if reading.is_nan() || reading <= 0.0 {
            Self::SILENCE
        } else {
            Self(reading.min(1.0))
        }
    }

    pub const fn get(self) -> f32 {
        self.0
    }
}

/// What the system must grant for srava to see the screens, or the chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    Capture,
    Chord,
}

/// What a person is told about being heard. `near`: where the pointer was
/// when the chord went down; the panel is drawn beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listening {
    Hidden,
    Open {
        words: Option<Text>,
        level: Loudness,
        near: Point<DisplayPoints>,
    },
    /// The gathering has stopped — the chord was released, or `Final`
    /// already arrived while still armed — but nothing is decided yet:
    /// sent, or not.
    Ended {
        words: Option<Text>,
        near: Point<DisplayPoints>,
    },
    Heard {
        words: Text,
        near: Point<DisplayPoints>,
    },
    NothingSaid {
        near: Point<DisplayPoints>,
    },
    /// The last words never came, so nothing was sent.
    NotSent {
        near: Point<DisplayPoints>,
    },
    /// The gesture ended for a reason other than silence or an unresolved
    /// wait: the capture could not be made, or speech gave up while the
    /// chord was still held, or another chord took over.
    Stopped {
        why: Stopped,
        near: Point<DisplayPoints>,
    },
}

/// Why a spoken gesture stopped without sending anything, beyond silence
/// (`Listening::NothingSaid`) or an unresolved wait (`Listening::NotSent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// The screen could not be captured.
    Unavailable,
    /// Speech gave up while the chord was still held.
    GaveUp,
    /// Another chord took over.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    Changed(Text),
    Sent(Text),
    GaveUp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    Closed,
    Open(Text),
}

/// What the person has drawn by moving the pointer while holding the chord,
/// over the screen it is drawn on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drawing {
    Hidden,
    Over(Screen, Vec<Stroke>),
}

/// One unbroken line of a drawing, in the capture's pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stroke(NonEmpty<Point<CapturePixels>>);

impl Stroke {
    pub const fn new(points: NonEmpty<Point<CapturePixels>>) -> Self {
        Self(points)
    }
    pub const fn points(&self) -> &NonEmpty<Point<CapturePixels>> {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    /// The person asks to be taken to where it is granted.
    OpenSettings(Permission),
}

/// A sound: the moment is taken (`Armed`), the prompt is sent (`Sealed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Armed,
    Sealed,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_debugs_without_its_words() {
        let printed = format!("{:?}", Text::new("a private question"));
        assert!(!printed.contains("private"), "{printed}");
    }

    #[test]
    fn a_window_debugs_without_its_title() {
        let window = Window {
            app_id: "app".into(),
            title: "a private document".into(),
            frame: Rect::new(Point::new(0, 0), Size::new(1, 1)),
        };
        assert!(!format!("{window:?}").contains("private"));
    }

    fn screen() -> NonEmpty<Screen> {
        let image = Arc::new(Image {
            bytes: vec![1],
            mime: MediaType::new("image/png"),
            size: Size::new(960, 540),
        });
        let frame = Rect::new(Point::new(0, 0), Size::new(1920, 1080));
        NonEmpty::new(
            Screen {
                id: ScreenId::new("a"),
                frame,
                image,
            },
            Vec::new(),
        )
    }

    #[test]
    fn in_capture_a_pointer_past_the_pictures_edge_makes_no_snapshot() {
        let at = Instant::from_millis(0);
        assert!(Snapshot::new(at, screen(), Point::new(960, 0), None, None).is_none());
        assert!(Snapshot::new(at, screen(), Point::new(959, 539), None, None).is_some());
    }

    #[test]
    fn a_snapshot_and_a_press_debug_without_where_the_pointer_was() {
        let at = Instant::from_millis(0);
        let snapshot =
            Snapshot::new(at, screen(), Point::new(517, 263), None, None).expect("inside");
        let press = Press::Down(Source::Spoken, Point::new(1234, -567));
        for printed in [format!("{snapshot:?}"), format!("{press:?}")] {
            for n in ["517", "263", "1234", "567"] {
                assert!(!printed.contains(n), "{printed}");
            }
        }
    }
}

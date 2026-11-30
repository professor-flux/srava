//! The smallest values each pure part's tests are driven with
//! (`docs/conventions.md`, Tests).

use std::sync::Arc;

use crate::contract::{
    ContentBlock, DisplayPoints, Element, Heard, Image, Instant, MediaType, NonEmpty, Point, Press,
    Rect, Referent, Screen, ScreenId, Size, Snapshot, Source, Taken, Text, Typed, Window,
};
use crate::gesture::{Effect, GestureId, Input, State, step};

pub(crate) const NEAR: Point<DisplayPoints> = Point::new(100, 100);

pub(crate) fn image(tag: u8, w: u32, h: u32) -> Arc<Image> {
    Arc::new(Image {
        bytes: vec![tag],
        mime: MediaType::new("image/png"),
        size: Size::new(w, h),
    })
}

pub(crate) fn screen(id: &str, x: i32, image: Arc<Image>) -> Screen {
    Screen {
        id: ScreenId::new(id),
        frame: Rect::new(Point::new(x, 0), Size::new(1920, 1080)),
        image,
    }
}

fn two_screens(tag: u8) -> NonEmpty<Screen> {
    NonEmpty::new(
        screen("pointer's", 0, image(tag, 960, 540)),
        vec![screen(
            "second",
            1920,
            image(tag.wrapping_add(100), 480, 270),
        )],
    )
}

pub(crate) fn snapshot(tag: u8) -> Snapshot {
    Snapshot::new(
        Instant::from_millis(i64::from(tag)),
        two_screens(tag),
        Point::new(10, 10),
        None,
        None,
    )
    .expect("the pointer is inside the first screen")
}

pub(crate) fn snapshot_over_element(tag: u8) -> Snapshot {
    let element = Element {
        role: "button".into(),
        name: Some("Send".into()),
        frame: Rect::new(Point::new(0, 0), Size::new(10, 10)),
    };
    let window = Window {
        app_id: "app".into(),
        title: "Notes".into(),
        frame: Rect::new(Point::new(0, 0), Size::new(100, 100)),
    };
    Snapshot::new(
        Instant::from_millis(i64::from(tag)),
        two_screens(tag),
        Point::new(10, 10),
        Some(window),
        Some(Referent::Element(element)),
    )
    .expect("the pointer is inside the first screen")
}

pub(crate) fn text(s: &str) -> Text {
    Text::new(s)
}

pub(crate) fn down(source: Source) -> Input {
    Input::Press(Press::Down(source, NEAR))
}
pub(crate) fn up() -> Input {
    Input::Press(Press::Up)
}
pub(crate) fn ready(n: u64, tag: u8) -> Input {
    Input::Taken(GestureId::nth(n), Taken::Ready(Box::new(snapshot(tag))))
}
pub(crate) fn words(n: u64, s: &str) -> Input {
    Input::Heard(GestureId::nth(n), Heard::Words(text(s)))
}
pub(crate) fn last(n: u64, s: Option<&str>) -> Input {
    Input::Heard(GestureId::nth(n), Heard::Final(s.map(text)))
}
pub(crate) fn moved(n: u64, x: i32, y: i32) -> Input {
    Input::Moved(GestureId::nth(n), Point::new(x, y), 0)
}
pub(crate) fn moved_at(n: u64, x: i32, y: i32, tick: u64) -> Input {
    Input::Moved(GestureId::nth(n), Point::new(x, y), tick)
}
pub(crate) fn typed(n: u64, s: &str) -> Input {
    Input::Typed(GestureId::nth(n), Typed::Changed(text(s)))
}
pub(crate) fn sent(n: u64, s: &str) -> Input {
    Input::Typed(GestureId::nth(n), Typed::Sent(text(s)))
}

/// A whole spoken gesture, the `n`th: pressed, captured, spoken, released, final.
pub(crate) fn spoken(n: u64, tag: u8, said: &str) -> Vec<Input> {
    vec![
        down(Source::Spoken),
        ready(n, tag),
        words(n, said),
        up(),
        last(n, Some(said)),
    ]
}

pub(crate) fn run(inputs: impl IntoIterator<Item = Input>) -> (State, Vec<Effect>) {
    let mut state = State::default();
    let effects = inputs
        .into_iter()
        .flat_map(|i| step(&mut state, i))
        .collect();
    (state, effects)
}

pub(crate) fn prompts(effects: &[Effect]) -> Vec<&Vec<ContentBlock>> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Prompt(_, p) => Some(&p.blocks),
            _ => None,
        })
        .collect()
}

/// The first screen's image data in a prompt: which snapshot it was built on.
pub(crate) fn first_screen(blocks: &[ContentBlock]) -> &str {
    blocks
        .iter()
        .find_map(|b| match b {
            ContentBlock::Image(i) => Some(i.data.as_str()),
            _ => None,
        })
        .expect("a prompt carries a screen")
}

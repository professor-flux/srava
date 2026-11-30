use srava_prompt_builder::{Instant, Point, Snapshot};
fn main() {
    let _ = Snapshot::new(Instant::from_millis(0), Vec::new(), Point::new(0, 0), None, None);
}

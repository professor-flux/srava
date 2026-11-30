use srava_prompt_builder::{Instant, Snapshot};
fn main() {
    let _ = Snapshot { at: Instant::from_millis(0) };
}

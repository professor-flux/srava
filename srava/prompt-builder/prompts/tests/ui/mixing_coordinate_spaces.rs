use srava_prompt_builder::{CapturePixels, DisplayPoints, Point, Rect, Size};
fn main() {
    let capture: Rect<CapturePixels> = Rect::new(Point::new(0, 0), Size::new(960, 540));
    let on_the_screen: Point<DisplayPoints> = Point::new(10, 10);
    let _ = capture.contains(on_the_screen);
}

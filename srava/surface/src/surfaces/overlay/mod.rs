//! Prompt Builder's `PointingScreen`, against a real window.
//!
//! The overlay is a sheet that shows nothing and takes no pointer event: it
//! goes up over the screen drawn on, and the drawing Prompt Builder shows is
//! drawn on the page as a trail. Every click passes through to what is under
//! it (`prompt-builder/docs/design.md` §1). Where the pointer went, and which
//! points of it are meant, is Prompt Builder's; this only draws what it is
//! shown, converted from the picture's pixels to the sheet's points.

pub(crate) mod contract;

use std::sync::{Arc, Mutex, PoisonError};

use self::contract::OverlayTold;
use crate::bridge::page::Page;
use crate::screens::overlay::{Mark, drawn_on_sheet, unsent};
use crate::window::spec::Spec;
use crate::window::surface::Surface;

/// What the overlay window is: its label, its page, and its title.
pub(crate) const SPEC: Spec = Spec {
    label: crate::table::Window::Overlay.label(),
    page: "overlay.html",
    title: "srava — mark",
};

/// The sheet a drawing is shown on. It shows nothing else.
pub struct OverlayCanvas {
    surface: Arc<Surface>,
    /// The overlay's page, told only what the overlay can be told.
    page: Page<OverlayTold>,
    /// The sheet as Prompt Builder put it up, or `None` when it is down.
    pointing: Mutex<Option<Sheet>>,
}

/// Reports only whether the sheet is up: everything else it holds is where
/// a person pointed.
impl std::fmt::Debug for OverlayCanvas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverlayCanvas")
            .field(
                "up",
                &self
                    .pointing
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .is_some(),
            )
            .finish_non_exhaustive()
    }
}

/// A sheet up over one screen, and how much of the drawing on it the page
/// has been told.
#[derive(Debug)]
struct Sheet {
    frame: srava_prompt_builder::Rect<srava_prompt_builder::DisplayPoints>,
    image: srava_prompt_builder::Size<srava_prompt_builder::CapturePixels>,
    /// Points the page has drawn, counted across every stroke.
    sent: usize,
}

impl OverlayCanvas {
    pub(crate) fn new(surface: Arc<Surface>) -> Self {
        Self {
            page: Page::new(Arc::clone(&surface)),
            surface,
            pointing: Mutex::new(None),
        }
    }

    /// Sends the latest of each kind again, for a page that has just loaded.
    pub(crate) fn resend(&self) {
        self.page.resend();
    }
}

/// Prompt Builder's `PointingScreen`: the sheet up over the screen drawn on,
/// and the drawing as a trail on it. It takes no click, as the old sheet
/// does not (`prompt-builder/docs/design.md` §1).
impl srava_prompt_builder::PointingScreen for OverlayCanvas {
    fn show(&self, drawing: srava_prompt_builder::Drawing) {
        let mut pointing = self.pointing.lock().unwrap_or_else(PoisonError::into_inner);
        match drawing {
            srava_prompt_builder::Drawing::Hidden => {
                if pointing.take().is_some() {
                    self.page.send(OverlayTold::Withdraw);
                    self.surface.hide();
                }
            }
            srava_prompt_builder::Drawing::Over(screen, strokes) => {
                if pointing
                    .as_ref()
                    .is_none_or(|sheet| sheet.frame != screen.frame)
                {
                    // Both platforms `Surface::cover_desktop` exists for
                    // (`surface/src/window/surface.rs`); no third remains.
                    #[cfg(any(target_os = "macos", target_os = "linux"))]
                    {
                        let corner = screen.frame.origin();
                        self.surface.cover_desktop((
                            f64::from(corner.x()),
                            f64::from(corner.y()),
                            f64::from(screen.frame.size().width()),
                            f64::from(screen.frame.size().height()),
                        ));
                    }
                    self.page.send(OverlayTold::Watch);
                    self.surface.show();
                    *pointing = Some(Sheet {
                        frame: screen.frame,
                        image: screen.image.size,
                        sent: 0,
                    });
                }
                if let Some(sheet) = pointing.as_mut() {
                    for mark in unsent(&strokes, sheet.sent) {
                        match mark {
                            Mark::Lift => self.page.send(OverlayTold::Lift),
                            Mark::Point(at) => {
                                self.page.send(OverlayTold::Point(drawn_on_sheet(
                                    sheet.frame,
                                    sheet.image,
                                    at,
                                )));
                                sheet.sent += 1;
                            }
                        }
                    }
                }
            }
        }
    }
}

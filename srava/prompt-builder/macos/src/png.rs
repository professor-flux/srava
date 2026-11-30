//! The size of a PNG, read from its header.
//!
//! The helper downscales, so the size that came back is the size that
//! resulted — not the size that was asked for. It is read from the bytes
//! rather than assumed, because a `Mapping` built from the requested size
//! would be wrong by whatever rounding the encoder applied, and every stroke
//! and pointer would then convert against a scale nothing on the machine
//! agrees with.
//!
//! A decoder is not a dependency worth taking for eight bytes.

use srava_prompt_builder::{CapturePixels, Size};

/// The eight-byte signature every PNG begins with.
const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// Width and height, from the IHDR chunk that a PNG must open with.
///
/// `None` for anything that is not a PNG, or one whose header is truncated —
/// which is what an empty or half-written capture looks like from here.
pub(crate) fn dimensions(bytes: &[u8]) -> Option<Size<CapturePixels>> {
    // 8 signature + 4 length + 4 type + 8 of IHDR's own data.
    if bytes.len() < 24 || bytes[..8] != SIGNATURE {
        return None;
    }
    // IHDR is required to be the first chunk, so its type sits at 12..16.
    if &bytes[12..16] != b"IHDR" {
        return None;
    }

    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 {
        // A zero extent has no mapping, and a capture of nothing is not a
        // capture. Refusing here names the adapter that produced it.
        return None;
    }
    Some(Size::new(width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG header and nothing after it, which is all this reads.
    fn header(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::from(SIGNATURE);
        bytes.extend_from_slice(&13u32.to_be_bytes()); // IHDR length
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes
    }

    #[test]
    fn the_size_comes_from_the_header() {
        assert_eq!(
            dimensions(&header(1280, 832)),
            Some(Size::new(1280, 832)),
            "the measured size of a real downscaled Retina capture"
        );
    }

    #[test]
    fn something_that_is_not_a_png_has_no_size() {
        assert!(dimensions(b"not a png at all, not even close").is_none());
    }

    /// What an empty capture looks like from here — the exact failure
    /// `screencapture` produces while still exiting 0.
    #[test]
    fn nothing_at_all_has_no_size() {
        assert!(dimensions(&[]).is_none());
    }

    #[test]
    fn a_truncated_header_has_no_size() {
        let mut bytes = header(100, 100);
        bytes.truncate(20);
        assert!(dimensions(&bytes).is_none());
    }

    #[test]
    fn a_zero_extent_is_refused_rather_than_carried() {
        assert!(dimensions(&header(0, 100)).is_none());
        assert!(dimensions(&header(100, 0)).is_none());
    }

    /// The signature is checked, not just the length: a JPEG of the right
    /// size would otherwise be read as a PNG whose dimensions are noise.
    #[test]
    fn a_file_of_the_right_length_but_the_wrong_kind_has_no_size() {
        let mut bytes = vec![0xff, 0xd8, 0xff, 0xe0];
        bytes.resize(64, 0);
        assert!(dimensions(&bytes).is_none());
    }
}

//! Speech, behind Prompt Builder's `Speech` (`prompt-builder/docs/design.md`
//! §1): a microphone, transcribed on-device while a chord is held.
//!
//! One implementation on every platform, which is why a platform crate
//! holds only a chord, a pointer and a capture. A shared engine makes
//! `Words` mean the same thing everywhere.
//!
//! What speech is lives here; what it is heard through does not. The
//! microphone and the model are `srava-speech`'s, behind the `Microphone` and
//! `Transcriber` traits this crate defines, so nothing here builds native code.
//!
//! Obligations nothing above can enforce:
//!
//! - Accumulate before reporting. Each `Words` carries everything heard so
//!   far, never the newest fragment alone.
//! - `stop` means stop acquiring, never discard: it ends with a `Final`.
//! - Open only when told to. Something that gathered continuously would be a
//!   recording device, whatever it did with the result.

#![forbid(unsafe_code)]

pub mod spoken;

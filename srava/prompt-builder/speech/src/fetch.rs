//! The model file: where it lives, how it arrives, and whether it is intact.
//!
//! Fetched on first use rather than shipped, because 141 MiB in the binary is
//! paid by everyone including the people who never speak. Verified by size and
//! digest before it is loaded, because a truncated download is otherwise a
//! corrupt model that fails obscurely on every later gesture — a failure a
//! person cannot diagnose and cannot fix.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use thiserror::Error;
use tracing::info;

/// The model srava uses. English-only and the smallest that is accurate
/// enough for a spoken question.
const MODEL_FILE: &str = "ggml-base.en.bin";

/// Where it is fetched from.
///
/// Pinned to a revision rather than a branch: `MODEL_SHA256` below names
/// exact bytes, and a URL that can change under it would make every fetch
/// download, fail verification, delete, and download again — forever.
const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.en.bin";

/// The published size of `ggml-base.en.bin`.
pub(crate) const MODEL_BYTES: usize = 147_964_211;

/// The published SHA-256 of `ggml-base.en.bin`.
pub(crate) const MODEL_SHA256: &str =
    "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002";

#[derive(Debug, Error)]
pub enum FetchError {
    /// Nowhere private to keep it: no platform cache directory.
    #[error("there is no cache directory to keep the model in")]
    NoCacheDir,
    #[error("the model directory could not be used")]
    Io(#[from] std::io::Error),
    #[error("the model file is {got} bytes; it should be {expected}")]
    WrongSize { got: usize, expected: usize },
    #[error("the model file does not match its published digest (got {got})")]
    WrongDigest { got: String },
    #[error("the model could not be downloaded")]
    Download(#[source] Box<ureq::Error>),
}

/// Where the model is kept.
///
/// The platform cache directory (`dirs::cache_dir`: `~/Library/Caches` on
/// macOS, an absolute `XDG_CACHE_HOME` or `~/.cache` elsewhere), so it
/// survives an upgrade and is not backed up as though it were a person's own
/// data. Never the shared temporary directory: a file anyone can put there is
/// a file whisper.cpp would parse.
///
/// # Errors
///
/// [`FetchError::NoCacheDir`] when the platform names none.
pub fn model_path() -> Result<PathBuf, FetchError> {
    let base = dirs::cache_dir().ok_or(FetchError::NoCacheDir)?;
    Ok(base.join("srava").join("models").join(MODEL_FILE))
}

/// Whether `bytes` are the model they claim to be — the rule `store` applies
/// as the bytes stream past, stated over a slice so it can be tested small.
#[cfg(test)]
fn verify(bytes: &[u8]) -> Result<(), FetchError> {
    MODEL.verify(bytes)
}

/// What a file must be to be the model: how long, and what it hashes to.
///
/// The two criteria as one value rather than two constants read separately.
/// `verify`'s digest branch is reachable only by 141 MiB of input, so the
/// digest it applies cannot be observed from a small test — naming the pair
/// makes the wiring a thing a test can read instead of a thing it must
/// allocate the whole model to infer.
struct Criteria {
    bytes: usize,
    digest: &'static str,
}

/// The published `ggml-base.en.bin`, and what [`verify`] measures against.
const MODEL: Criteria = Criteria {
    bytes: MODEL_BYTES,
    digest: MODEL_SHA256,
};

impl Criteria {
    /// Whether `bytes` are what these criteria describe.
    #[cfg(test)]
    fn verify(&self, bytes: &[u8]) -> Result<(), FetchError> {
        self.verify_measured(bytes.len(), &sha256(bytes))
    }

    /// Whether a stream of `len` bytes hashing to `digest` is what these
    /// criteria describe. The size first, so a refusal names the number a
    /// person can act on.
    fn verify_measured(&self, len: usize, digest: &str) -> Result<(), FetchError> {
        if len != self.bytes {
            return Err(FetchError::WrongSize {
                got: len,
                expected: self.bytes,
            });
        }
        if digest != self.digest {
            return Err(FetchError::WrongDigest {
                got: digest.to_owned(),
            });
        }
        Ok(())
    }
}

/// The model's path, downloading it first if it is not already there.
///
/// # Errors
///
/// [`FetchError`] when the file cannot be written, downloaded, or verified.
pub fn ensure_model() -> Result<PathBuf, FetchError> {
    let path = model_path()?;
    if path.exists() {
        // The size is checked first, from the file's metadata. Reading and
        // hashing 141 MiB costs about a second on every single launch, and
        // the digest only tells us something new when the bytes have
        // actually changed — which a differing length already reveals for
        // every realistic corruption: a truncated download, a partial
        // write, a different model put here by hand. A file of the right
        // length whose contents differ fails at load, as `Corrupt`.
        match std::fs::metadata(&path) {
            Ok(meta) if meta.len() == MODEL_BYTES as u64 => return Ok(path),
            Ok(meta) => {
                info!(
                    got = meta.len(),
                    expected = MODEL_BYTES,
                    "the cached model is the wrong size and is being replaced"
                );
            }
            Err(e) => {
                info!(error = %e, "the cached model could not be read and is being replaced");
            }
        }
        // A file that is present but wrong is worse than one that is absent:
        // it would fail on every gesture. Remove it and fetch again.
        let _ = std::fs::remove_file(&path);
    }

    info!(url = MODEL_URL, "fetching the transcription model");
    let body = request(MODEL_URL)?;
    store(body, &path, &MODEL)?;
    Ok(path)
}

/// How long the whole fetch may take before it is abandoned.
///
/// `ureq`'s default is no overall deadline at all, which on a captive
/// portal or a stalled connection means srava waits forever with nothing
/// on screen. Ten minutes is generous for 141 MiB on a slow link and still
/// finite, which is the property that matters.
const FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_mins(10);

fn request(url: &str) -> Result<impl Read, FetchError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(FETCH_TIMEOUT))
        .build()
        .into();
    let response = agent
        .get(url)
        .call()
        .map_err(|e| FetchError::Download(Box::new(e)))?;
    Ok(response.into_body().into_reader())
}

/// Writes `body` to `path` if, and only if, it is what `criteria` describe.
///
/// Streamed: hashed and written as it arrives, never held whole, and never
/// read past one byte beyond the stated size — a server that keeps sending
/// is refused for its size rather than allowed to fill the disk. Written to
/// a file of this process's own beside the target, flushed to the disk, then
/// renamed over it, so an interrupted write or a power cut never leaves a
/// half-file a later run would read as the model, and two launches never
/// write the same file.
fn store(body: impl Read, path: &Path, criteria: &Criteria) -> Result<(), FetchError> {
    let parent = path.parent().ok_or(FetchError::NoCacheDir)?;
    std::fs::create_dir_all(parent)?;
    clear_abandoned(path);

    let temporary = path.with_extension(format!("partial.{}", std::process::id()));
    let written = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let limit = u64::try_from(criteria.bytes)
            .unwrap_or(u64::MAX)
            .saturating_add(1);
        let mut body = body.take(limit);
        let mut hasher = Sha256::new();
        let mut len = 0;
        let mut buffer = vec![0; 64 * 1024];
        loop {
            let read = body.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            file.write_all(&buffer[..read])?;
            len += read;
        }
        criteria.verify_measured(len, &hex(&hasher.finalize()))?;
        file.sync_all()?;
        Ok::<(), FetchError>(())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(e);
    }

    std::fs::rename(&temporary, path)?;
    // The rename is durable only once the directory holding it is. Unix only:
    // Windows cannot open a directory as a file, and its rename needs no
    // directory sync.
    #[cfg(unix)]
    std::fs::File::open(parent)?.sync_all()?;
    Ok(())
}

/// Removes what earlier downloads left when they were killed part-way: each
/// is up to the model's size, named for a process that is gone, and nothing
/// else would ever remove it. Only one srava runs at a time, so none of them
/// is in progress. Best-effort: a leftover that cannot be removed costs disk,
/// not the download.
fn clear_abandoned(path: &Path) {
    let (Some(parent), Some(prefix)) = (
        path.parent(),
        path.with_extension("partial.")
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
    ) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Lowercase hex of a digest, the form the pinned hashes are written in.
fn hex(digest: &[u8]) -> String {
    use std::fmt::Write as _;
    digest.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[cfg(test)]
fn sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex(&hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Criteria a fixture can satisfy, for checking the rule itself. The
    /// digest is the model's only so that a size refusal is reached before
    /// it ever matters.
    fn small() -> Criteria {
        Criteria {
            bytes: 1024,
            digest: MODEL_SHA256,
        }
    }

    #[test]
    fn the_model_lives_under_a_cache_directory_named_for_srava() {
        let path = model_path().expect("a cache directory on a machine running tests");
        let shown = path.display().to_string();
        assert!(
            shown.contains("srava"),
            "not srava's own directory: {shown}"
        );
        assert!(
            shown.ends_with("ggml-base.en.bin"),
            "not the model file: {shown}"
        );
    }

    /// The failure this verification exists to catch: a truncated download
    /// that would otherwise become a corrupt model failing obscurely on every
    /// later gesture.
    #[test]
    fn a_truncated_download_is_refused() {
        let short = vec![0u8; 1024];
        assert!(matches!(
            verify(&short),
            Err(FetchError::WrongSize { got: 1024, .. })
        ));
    }

    /// The failure that motivated switching the size check from `<` to `!=`:
    /// a file larger than the model must be refused for its size, not hashed
    /// in full only to be refused for its digest.
    ///
    /// Stated against small criteria rather than the model's, because "longer
    /// than expected" is a claim about the comparison, not about 141 MiB —
    /// and a literal over-long model is 141 MiB of zeroed pages to say it.
    /// `verify` below pins the comparison to the model's own size.
    #[test]
    fn a_file_longer_than_the_model_is_refused() {
        let long = vec![0u8; 1025];
        assert!(matches!(
            small().verify(&long),
            Err(FetchError::WrongSize {
                got: 1025,
                expected: 1024
            })
        ));
    }

    /// Right length, wrong bytes — the case the digest exists for, and the
    /// only branch a size check cannot reach.
    ///
    /// The length is the fixture's, not the model's: the digest is reached
    /// only by input of exactly the stated size, so checking this against the
    /// model would mean allocating and hashing 141 MiB in a debug build to
    /// learn what 4 bytes prove just as well.
    #[test]
    fn a_file_of_the_right_size_but_the_wrong_content_is_refused() {
        let wrong = b"srav";
        let criteria = Criteria {
            bytes: wrong.len(),
            digest: MODEL_SHA256,
        };
        assert!(matches!(
            criteria.verify(wrong),
            Err(FetchError::WrongDigest { .. })
        ));
    }

    /// The whole rule, end to end: bytes of the stated length whose digest is
    /// the stated one are accepted. Nothing else here reaches `Ok`, so
    /// without this the two refusals above would pass against a rule that
    /// refused everything.
    #[test]
    fn a_file_matching_its_criteria_is_accepted() {
        // The SHA-256 of the four bytes `srav`, written out rather than
        // computed: a test that hashes its own fixture and compares to that
        // hash agrees with itself whatever `sha256` does.
        let criteria = Criteria {
            bytes: 4,
            digest: "f3d7889bcb3b3e2ca9205511da5753b086c22a810347c66f2151419d136d8d25",
        };
        assert!(criteria.verify(b"srav").is_ok());
    }

    /// `verify` measures against the model's own size, and says so in the
    /// refusal — which is the number a person is shown when a download is
    /// short.
    #[test]
    fn the_model_is_verified_against_its_own_published_size() {
        let short = vec![0u8; 1024];
        assert!(matches!(
            verify(&short),
            Err(FetchError::WrongSize {
                expected: MODEL_BYTES,
                ..
            })
        ));
    }

    /// `verify` applies the model's own digest, not merely some digest.
    ///
    /// The size constant is pinned by the refusal above, which carries it in
    /// `WrongSize`. The digest is carried nowhere a small input can reach:
    /// its branch needs 141 MiB to enter, so a `verify` forwarding the wrong
    /// constant would refuse every real model and no test here would see it.
    /// `MODEL` is what closes that — the pair is a value, so the wiring can
    /// be read without hashing anything.
    #[test]
    fn the_model_is_verified_against_its_own_published_digest() {
        assert_eq!(MODEL.digest, MODEL_SHA256);
        assert_eq!(MODEL.bytes, MODEL_BYTES);
    }

    #[test]
    fn the_digest_is_a_sha256_of_the_expected_shape() {
        assert_eq!(MODEL_SHA256.len(), 64, "a SHA-256 is 64 hex characters");
        assert!(MODEL_SHA256.chars().all(|c| c.is_ascii_hexdigit()));
    }

    /// A download that matches is stored at the path, and nothing is left
    /// beside it.
    #[test]
    fn a_matching_download_is_stored_and_leaves_nothing_beside_it() {
        let dir = scratch("stored");
        let path = dir.join("model.bin");
        let criteria = Criteria {
            bytes: 4,
            digest: "f3d7889bcb3b3e2ca9205511da5753b086c22a810347c66f2151419d136d8d25",
        };
        store(&b"srav"[..], &path, &criteria).expect("a matching download");
        assert_eq!(std::fs::read(&path).expect("the stored model"), b"srav");
        assert_eq!(std::fs::read_dir(&dir).expect("the directory").count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A download that does not match is refused, and neither it nor a
    /// partial file is left where a later run would find it.
    #[test]
    fn a_download_that_does_not_match_leaves_nothing_behind() {
        let dir = scratch("refused");
        let path = dir.join("model.bin");
        let criteria = Criteria {
            bytes: 4,
            digest: MODEL_SHA256,
        };
        assert!(matches!(
            store(&b"srav"[..], &path, &criteria),
            Err(FetchError::WrongDigest { .. })
        ));
        assert!(matches!(
            store(&b"srava, and more"[..], &path, &criteria),
            Err(FetchError::WrongSize {
                got: 5,
                expected: 4
            })
        ));
        assert_eq!(std::fs::read_dir(&dir).expect("the directory").count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a download killed part-way left is cleared by the next one, and
    /// nothing that is not one of those is touched.
    #[test]
    fn an_abandoned_partial_download_is_cleared() {
        let dir = scratch("abandoned");
        let path = dir.join("model.bin");
        std::fs::write(dir.join("model.partial.99999"), b"half").expect("a leftover");
        std::fs::write(dir.join("other.bin"), b"kept").expect("a neighbour");
        let criteria = Criteria {
            bytes: 4,
            digest: "f3d7889bcb3b3e2ca9205511da5753b086c22a810347c66f2151419d136d8d25",
        };
        store(&b"srav"[..], &path, &criteria).expect("a matching download");
        let mut left: Vec<_> = std::fs::read_dir(&dir)
            .expect("the directory")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["model.bin", "other.bin"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("srava-fetch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        dir
    }

    /// Checked against a published vector, so a broken digest implementation
    /// cannot pass by agreeing with itself.
    #[test]
    fn the_digest_matches_a_known_vector() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}

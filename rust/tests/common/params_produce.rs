//! §08-produce#4's engineering sentence for the catalogue: five values with no `P.` id in §10, listed under the
//! bare `produce.` prefix. Nothing here owns a number.

use naivepost::bodies::{sd_waits, SdWait};
use naivepost::produce_embed::POSTER_QSCALE;
use naivepost::produce_render::{MP4_START_FLAGS, MP4_STREAM_FLAGS, SEEK_FLAG};
use naivepost::produce_runs::{JPEG_QUALITIES, JPEG_RETRY_LIMIT};
use naivepost::services::Kind;

/// §4's "export ladder", best first; the rungs whose failure the export reports are marked.
pub fn export_ladder() -> String {
    let tried = JPEG_RETRY_LIMIT;
    JPEG_QUALITIES
        .iter()
        .enumerate()
        .map(|(index, rung)| {
            if index < tried {
                rung.to_string()
            } else {
                format!("{rung}*")
            }
        })
        .collect::<Vec<String>>()
        .join("/")
        + &format!(" (* = beyond the {tried} reported)")
}

/// §4's "poster quality": the `-q:v` rung `tool:ffmpeg.encode` is sent to meet §F5.5's "JPEG 90".
pub fn poster_quality() -> String {
    format!("-q:v {POSTER_QSCALE}")
}

/// The poll shows its interval too, since that gap is as much §5's number as the timeout is.
pub fn sd_timeouts() -> String {
    // Named in the order §10 writes them: capabilities, submit, poll (with its gap), cancel.
    let waits: [(Kind, &str); 4] = [
        (Kind::Capabilities, "capabilities"),
        (Kind::SubmitImage, "submit"),
        (Kind::PollImage, "poll"),
        (Kind::CancelImage, "cancel"),
    ];
    waits
        .into_iter()
        .filter_map(|(kind, label)| sd_waits(kind).map(|wait| spell_wait(label, &wait)))
        .collect::<Vec<String>>()
        .join(", ")
}

fn spell_wait(label: &str, wait: &SdWait) -> String {
    match wait.interval {
        Some(gap) => format!(
            "{label} {}s every {}s",
            wait.timeout.as_secs(),
            gap.as_secs()
        ),
        None => format!("{label} {}s", wait.timeout.as_secs()),
    }
}

/// §4's "input ordering": the seek goes before the input, so a clip 40 minutes in does not decode 40 minutes.
pub fn seek_rule() -> String {
    format!("{SEEK_FLAG} before -i")
}

/// §4's "faststart flags": the mp4-only tail of the mux (mkv and webm carry neither).
pub fn mp4_flags() -> String {
    MP4_STREAM_FLAGS
        .iter()
        .chain(MP4_START_FLAGS.iter())
        .copied()
        .collect::<Vec<&str>>()
        .join(" ")
}

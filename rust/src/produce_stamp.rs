//! F5.3 What "up to date" means (`spec/08-produce.md` §F5.3): one hash of everything the render reads, kept in
//! `produce/final.stamp`, so a ▶ over an unchanged project skips the encode.

use std::fs;
use std::path::{Path, PathBuf};

use crate::cut::Seg;
use crate::layout::Tree;
use crate::narrate_tts;
use crate::narration;
use crate::narration::Entry;
use crate::project::{self, Produce};

pub const STAMP_FILE: &str = "final.stamp";

pub use crate::produce_render::stamp_written;

pub fn wav_of(tree: &Tree, line: &Entry, voice: Option<&str>, roll: i32) -> Option<PathBuf> {
    if line.text.trim().is_empty() {
        return None;
    }
    let mut salted = line.clone();
    salted.roll = roll;
    Some(narrate_tts::take_path(
        tree,
        &narration::key_for(&salted, voice),
    ))
}

#[derive(Debug)]
pub struct Input<'a> {
    /// Hashed in full; the output path is not a setting.
    pub settings: &'a Produce,
    pub segs: &'a [Seg],
    /// In the record's order: a re-order is a change.
    pub lines: &'a [Entry],
    pub sources: &'a [project::Source],
    pub aspect: &'a str,
    pub voice: &'a str,
    pub fx: &'a [crate::cut::Fx],
    /// `Materials::src_shape`: decides the frame box when the cut names no aspect.
    pub shape: (i32, i32),
    /// Each recording's picture row (with the cut's hand shift): the render cuts and seeks by them.
    pub rows: &'a std::collections::BTreeMap<String, i32>,
    pub shift: &'a std::collections::BTreeMap<String, f64>,
    pub placed: &'a std::collections::BTreeMap<String, f64>,
}

impl<'a> Input<'a> {
    /// Every line at its own take ([`wav_of`] at `line.roll`), so the plan and the gate stamp alike.
    pub fn stamp_rolled(&self, tree: &Tree, voice: Option<&str>) -> String {
        self.stamp_of(|line| wav_of(tree, line, voice, line.roll), disk_facts)
    }

    pub fn stamp_of(
        &self,
        wav: impl Fn(&Entry) -> Option<PathBuf>,
        file_facts: impl Fn(&Path) -> (u64, u64),
    ) -> String {
        hash_text(&self.parts_of(wav, file_facts).join("\n"))
    }

    pub fn parts_of(
        &self,
        wav: impl Fn(&Entry) -> Option<PathBuf>,
        file_facts: impl Fn(&Path) -> (u64, u64),
    ) -> Vec<String> {
        self.parts_named(wav, file_facts)
            .into_iter()
            .map(|(name, hash)| format!("{name}={hash}"))
            .collect()
    }

    pub fn parts_named(
        &self,
        wav: impl Fn(&Entry) -> Option<PathBuf>,
        file_facts: impl Fn(&Path) -> (u64, u64),
    ) -> Vec<(&'static str, String)> {
        let mut parts = vec![
            ("settings", hash_text(&settings_text(self.settings))),
            ("segments", hash_text(&segments_text(self.segs))),
            (
                "lines",
                hash_text(&lines_text(self.lines, &wav, &file_facts)),
            ),
            (
                "sources",
                hash_text(&sources_text(self.sources, &file_facts)),
            ),
            ("aspect", hash_text(self.aspect)),
            ("voice", hash_text(self.voice)),
            ("narration", hash_text("on")),
            // After the flowchart's seven: what the diagram folds into "the segments". Order is fixed, like the seven.
            ("effects", hash_text(&effects_text(self.fx))),
            // The hash of no beds, so a video made when bed lanes existed stays up to date.
            ("beds", hash_text("")),
            (
                "frame",
                hash_text(&format!("{}x{}", self.shape.0, self.shape.1)),
            ),
        ];
        // Said only when there is anything to say, so a one-camera project's stamp is unchanged.
        if !self.rows.is_empty() || !self.shift.is_empty() || !self.placed.is_empty() {
            parts.push((
                "cameras",
                hash_text(&cameras_text(self.rows, self.shift, self.placed)),
            ));
        }
        parts
    }
}

fn settings_text(settings: &Produce) -> String {
    let mut text = String::new();
    text.push_str(&format!("container={:?}\n", settings.container));
    text.push_str(&format!("codec={:?}\n", settings.codec));
    text.push_str(&format!("preset={:?}\n", settings.preset));
    text.push_str(&format!("resolution={:?}\n", settings.resolution));
    text.push_str(&format!("frame_rate={:?}\n", settings.frame_rate));
    // The old `vfr=false` line stays, so a video rendered with the VFR tick off keeps its stamp.
    text.push_str("vfr=false\n");
    // A video made before frame-exact clips drifted from the cut (08 §5), so it is not up to date.
    text.push_str("clips=frame-exact\n");
    // A video made before took every scene from the first camera (08 §5 S5), so it is not up to date.
    text.push_str("cameras=by-row\n");
    text.push_str(&format!("mono={}\n", settings.mono));
    text.push_str(&format!("audio_kbps={}\n", settings.audio_kbps));
    text.push_str(&format!("subtitles={:?}\n", settings.subtitles));
    let mut languages = settings.translate.clone();
    languages.sort();
    text.push_str(&format!("translate={}\n", languages.join(",")));
    // P.policy.gameVolume: hashed even when hidden, since it changes the mix.
    text.push_str(&format!("game_volume={:.6}\n", settings.game_volume));
    text.push_str(&format!("crf={}\n", settings.crf));
    text.push_str(&format!("blurred_edges={}\n", settings.blurred_edges));
    text
}

fn segments_text(segs: &[Seg]) -> String {
    let mut text = String::new();
    for seg in segs {
        text.push_str(&format!(
            "{}\t{}\t{}\t{:.6}\t{:.6}\t{}\t{}\t{}",
            seg.s, seg.e, seg.ins, seg.dur, seg.rate, seg.mute, seg.lane, seg.ss
        ));
        if seg.cam != 0 {
            text.push_str(&format!("\tcam={}", seg.cam));
        }
        text.push('\n');
    }
    text
}

fn cameras_text(
    rows: &std::collections::BTreeMap<String, i32>,
    shift: &std::collections::BTreeMap<String, f64>,
    placed: &std::collections::BTreeMap<String, f64>,
) -> String {
    let mut text = String::new();
    for (base, row) in rows {
        text.push_str(&format!("row\t{base}\t{row}\n"));
    }
    for (base, by) in shift {
        text.push_str(&format!("shift\t{base}\t{by:.6}\n"));
    }
    for (base, at) in placed {
        text.push_str(&format!("placed\t{base}\t{at:.6}\n"));
    }
    text
}

/// A line never spoken ("no wav") is not a zero-byte wav, so a failed synthesis never looks up to date.
fn lines_text(
    lines: &[Entry],
    wav: &impl Fn(&Entry) -> Option<PathBuf>,
    file_facts: &impl Fn(&Path) -> (u64, u64),
) -> String {
    let mut text = String::new();
    for line in lines {
        let sound = match wav(line) {
            Some(path) => {
                let (size, mtime) = file_facts(&path);
                format!("{size}+{mtime}")
            }
            None => "no wav".to_string(),
        };
        text.push_str(&format!("{}\t{}\t{}\t{sound}\n", line.s, line.e, line.text));
    }
    text
}

/// Every field of every effect, even those one kind reads: guessing which matter lets a change slip past the hash.
fn effects_text(fx: &[crate::cut::Fx]) -> String {
    let mut text = String::new();
    for effect in fx {
        text.push_str(&format!(
            "{}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\t{}\t{}\t{:?}\t{:?}\t{:?}\t{:?}\t{:.6}\t{}\t{:.6}\t{}\t{}\t{}\t{}\n",
            effect.kind, effect.t, effect.dur, effect.trans, effect.tout, effect.ease, effect.stay,
            effect.cx, effect.cy, effect.hf, effect.wf, effect.rate, effect.snd, effect.gain,
            // The empty field where a volume's lane was, so an older stamp still matches.
            effect.text, effect.src, effect.cam, ""
        ));
    }
    text
}

fn sources_text(sources: &[project::Source], file_facts: &impl Fn(&Path) -> (u64, u64)) -> String {
    let mut text = String::new();
    for source in sources.iter().filter(|source| source.footage) {
        let (size, mtime) = file_facts(Path::new(&source.path));
        text.push_str(&format!("{}\t{size}+{mtime}\n", source.path));
    }
    text
}

pub fn hash_text(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn disk_facts(path: &Path) -> (u64, u64) {
    let Ok(meta) = fs::metadata(path) else {
        return (0, 0);
    };
    let seconds = meta
        .modified()
        .ok()
        .and_then(|when| when.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |span| span.as_secs());
    (meta.len(), seconds)
}

pub fn gate_stamp(
    tree: &Tree,
    settings: &Produce,
    cut: &crate::cut::Cut,
    sources: &[project::Source],
    voice: Option<&str>,
    shape: (i32, i32),
) -> String {
    let entries = crate::narration::load(tree).unwrap_or_default().entries;
    let input = Input {
        settings,
        segs: &cut.segs,
        lines: &entries,
        sources,
        aspect: &cut.aspect,
        voice: voice.unwrap_or(""),
        fx: &cut.fx,
        shape,
        rows: &cut.rows,
        shift: &cut.shift,
        placed: &cut.placed,
    };
    input.stamp_rolled(tree, voice)
}

pub fn read_stamp(tree: &Tree) -> Option<String> {
    let text = fs::read_to_string(tree.final_stamp()).ok()?;
    let hash = text.trim().to_string();
    (!hash.is_empty()).then_some(hash)
}

/// F5.2 S10, only through [`crate::produce_render::stamp_written`]; the folder may not exist yet.
pub fn write_stamp(tree: &Tree, hash: &str) -> Result<(), String> {
    let path = tree.final_stamp();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    }
    fs::write(&path, format!("{hash}\n")).map_err(|why| format!("{}: {why}", path.display()))
}

pub fn skip_encode(stored: Option<&str>, current: &str) -> bool {
    stored == Some(current)
}

pub fn wrote_stamp_log(hash: &str) -> String {
    format!(">>> {STAMP_FILE}: {hash}")
}

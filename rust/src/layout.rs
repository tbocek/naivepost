//! The project's folder layout: spec/01-project-and-files.md §1.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub const PROJECT_SUFFIX: &str = ".naivepost";

const FILE_MODE: u32 = 0o644;

#[derive(Debug, Clone)]
pub struct Tree {
    dir: PathBuf,
}

impl Tree {
    /// A name ending in `.naivepost` is the whole test: no marker file, no stored location.
    pub fn new(dir: impl Into<PathBuf>) -> Result<Tree, String> {
        let dir = dir.into();
        let is_project = dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.len() > PROJECT_SUFFIX.len() && n.ends_with(PROJECT_SUFFIX));
        if is_project {
            Ok(Tree { dir })
        } else {
            Err(format!(
                "{}: a project is a folder ending in {PROJECT_SUFFIX}",
                dir.display()
            ))
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// `<name>` in `<name>.naivepost`.
    pub fn name(&self) -> Option<&str> {
        self.dir
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(PROJECT_SUFFIX))
    }

    /// Copies of added files, when "copy into project" is on.
    pub fn sources_dir(&self) -> PathBuf {
        self.dir.join("sources")
    }

    pub fn copy_part(&self, name: &str) -> PathBuf {
        self.sources_dir().join(format!("{name}.part"))
    }

    pub fn stems_dir(&self) -> PathBuf {
        self.dir.join("stems")
    }

    pub fn split_voice(&self, base: &str) -> PathBuf {
        self.stems_dir().join(format!("{base}.split-voice.wav"))
    }

    /// The no-voice half keeps the source's own container (`.wav` or `.mkv`).
    pub fn split_novoice(&self, base: &str, container: &str) -> PathBuf {
        self.stems_dir()
            .join(format!("{base}.split-novoice.{container}"))
    }

    /// `KEY=VALUE` lines; its existence says the sources were read.
    pub fn meta_env(&self) -> PathBuf {
        self.prepare_dir().join("inputs/meta.env")
    }

    pub fn prepare_dir(&self) -> PathBuf {
        self.dir.join("prepare")
    }

    pub fn input_dir(&self, source: &str) -> PathBuf {
        self.prepare_dir().join("inputs").join(source)
    }

    fn input_file(&self, source: &str, file: &str) -> PathBuf {
        self.input_dir(source).join(file)
    }

    pub fn voice16k_wav(&self, source: &str) -> PathBuf {
        self.input_file(source, "voice16k.wav")
    }

    pub fn transcript_txt(&self, source: &str) -> PathBuf {
        self.input_file(source, "transcript.txt")
    }

    pub fn transcript_tsv(&self, source: &str) -> PathBuf {
        self.input_file(source, "transcript.tsv")
    }

    pub fn transcript_srt(&self, source: &str) -> PathBuf {
        self.input_file(source, "transcript.srt")
    }

    pub fn words_json(&self, source: &str) -> PathBuf {
        self.input_file(source, "words.json")
    }

    pub fn asrchunks_json(&self, source: &str) -> PathBuf {
        self.input_file(source, "asrchunks.json")
    }

    pub fn words_aligned_json(&self, source: &str) -> PathBuf {
        self.input_file(source, "words.aligned.json")
    }

    pub fn turns_json(&self, source: &str) -> PathBuf {
        self.input_file(source, "turns.json")
    }

    pub fn asr_scratch(&self, source: &str) -> PathBuf {
        self.input_dir(source).join("asr")
    }

    pub fn align_scratch(&self, source: &str) -> PathBuf {
        self.input_dir(source).join("align")
    }

    pub fn diar_scratch(&self, source: &str) -> PathBuf {
        self.input_dir(source).join("diar")
    }

    /// `<YYYY-MM-DD_HH-MM-SS.mmm>.jpg` on the 250 ms grid, plus scenes.tsv and the `.frames` marker.
    pub fn frames_dir(&self, source: &str) -> PathBuf {
        self.prepare_dir().join("inputs/frames").join(source)
    }

    /// `<grid>|<scene threshold>` — §6.
    pub fn frames_marker(&self, source: &str) -> PathBuf {
        self.frames_dir(source).join(".frames")
    }

    /// `time\tscore`, one row per scene change (§6).
    pub fn scenes_tsv(&self, source: &str) -> PathBuf {
        self.frames_dir(source).join("scenes.tsv")
    }

    pub fn describe_dir(&self, source: &str) -> PathBuf {
        self.prepare_dir().join("describe").join(source)
    }

    pub fn events_tsv(&self, source: &str) -> PathBuf {
        self.describe_dir(source).join("events.tsv")
    }

    pub fn describe_state(&self, source: &str) -> PathBuf {
        self.describe_dir(source).join("state.txt")
    }

    /// The frames actually sent, scaled by Describe (F1.7).
    pub fn llm_frames_dir(&self, source: &str) -> PathBuf {
        self.describe_dir(source).join(".llmframes")
    }

    pub fn llm_dir(&self) -> PathBuf {
        self.dir().join(crate::exchanges::LLM_DIR)
    }

    fn transcript_dir(&self) -> PathBuf {
        self.prepare_dir().join("transcript")
    }

    pub fn session_tsv(&self) -> PathBuf {
        self.transcript_dir().join("session.tsv")
    }

    /// The timeline as sent to the cut model.
    pub fn session_txt(&self) -> PathBuf {
        self.transcript_dir().join("session.txt")
    }

    /// video, audio, offset seconds
    pub fn offsets_tsv(&self) -> PathBuf {
        self.transcript_dir().join("offsets.tsv")
    }

    pub fn transcript_source_dir(&self, source: &str) -> PathBuf {
        self.transcript_dir().join(source)
    }

    pub fn transcript_fixed_tsv(&self, source: &str) -> PathBuf {
        self.transcript_source_dir(source)
            .join("transcript.fixed.tsv")
    }

    /// F1.8 S4a: `start\theard\twritten`.
    pub fn script_spelling_tsv(&self, source: &str) -> PathBuf {
        self.transcript_source_dir(source)
            .join("script_spelling.tsv")
    }

    /// The recorder's, which is commentary rather than somebody's speech (§1).
    pub fn commentary_fixed_tsv(&self, source: &str) -> PathBuf {
        self.transcript_source_dir(source)
            .join("commentary.fixed.tsv")
    }

    pub fn subtitles_srt(&self, source: &str) -> PathBuf {
        self.transcript_source_dir(source).join("subtitles.srt")
    }

    pub fn retakes_tsv(&self) -> PathBuf {
        self.transcript_dir().join("retakes.tsv")
    }

    /// F1.13's one session word list every later pass reads.
    pub fn session_word_list_json(&self) -> PathBuf {
        self.prepare_dir().join("word_list.json")
    }

    pub fn final_txt(&self) -> PathBuf {
        self.transcript_dir().join("final.txt")
    }

    pub fn cache_llm(&self, step: &str, sha256: &str) -> PathBuf {
        self.dir.join("cache/llm").join(step).join(sha256)
    }

    pub fn svg_raster_dir(&self) -> PathBuf {
        self.dir.join("cache/svg")
    }

    pub fn wave(&self, lane: &str) -> PathBuf {
        self.dir.join("cache/waves").join(format!("{lane}.wave"))
    }

    pub fn edges_dir(&self) -> PathBuf {
        self.dir.join("cache/edges")
    }

    pub fn cut_json(&self) -> PathBuf {
        self.dir.join("cut/cut.json")
    }

    pub fn narration_json(&self) -> PathBuf {
        self.narrate_dir().join("narration.json")
    }

    /// One generation back.
    pub fn narration_prev_json(&self) -> PathBuf {
        self.narrate_dir().join("narration.prev.json")
    }

    fn narrate_dir(&self) -> PathBuf {
        self.dir.join("narrate")
    }

    pub fn voice_txt(&self) -> PathBuf {
        self.narrate_dir().join("voice.txt")
    }

    /// In pixels a second.
    pub fn zoom_txt(&self) -> PathBuf {
        self.dir.join("cut").join("zoom.txt")
    }

    pub fn pitch_txt(&self) -> PathBuf {
        self.narrate_dir().join("pitch.txt")
    }

    pub fn takes_json(&self) -> PathBuf {
        self.narrate_dir().join("takes.json")
    }

    pub fn voice_ref_base_wav(&self) -> PathBuf {
        self.narrate_dir().join("voice_ref_base.wav")
    }

    pub fn reference_dir(&self) -> PathBuf {
        self.narrate_dir().join("reference")
    }

    pub fn voice_ref_wav(&self) -> PathBuf {
        self.narrate_dir().join("voice_ref.wav")
    }

    /// Spoken lines, named by the first 16 hex digits of what was spoken.
    pub fn tts_wav(&self, hex16: &str) -> PathBuf {
        self.narrate_dir().join("tts").join(format!("{hex16}.wav"))
    }

    pub fn sample_wav(&self, voice: &str, hex12: &str) -> PathBuf {
        self.narrate_dir()
            .join("samples")
            .join(format!("{voice}_{hex12}.wav"))
    }

    /// Per-clip encodes, burn cues, filled cards, baked animations, final.srt.
    pub fn clips_dir(&self) -> PathBuf {
        self.produce_dir().join("clips")
    }

    pub fn produce_dir(&self) -> PathBuf {
        self.dir.join("produce")
    }

    pub fn final_video(&self, container: &str) -> PathBuf {
        self.produce_dir().join(format!("final.{container}"))
    }

    pub fn final_stamp(&self) -> PathBuf {
        self.produce_dir().join("final.stamp")
    }

    pub fn final_srt(&self, code: Option<&str>) -> PathBuf {
        self.produce_dir().join(match code {
            Some(code) => format!("final.{code}.srt"),
            None => "final.srt".to_string(),
        })
    }

    pub fn final_vtt(&self, code: Option<&str>) -> PathBuf {
        self.produce_dir().join(match code {
            Some(code) => format!("final.{code}.vtt"),
            None => "final.vtt".to_string(),
        })
    }

    pub fn export_jpg(&self) -> PathBuf {
        let project = self.name().unwrap_or("naivepost");
        self.produce_dir()
            .join(crate::produce_runs::export_default(project))
    }

    pub fn final_jpg(&self) -> PathBuf {
        self.produce_dir().join("final.jpg")
    }

    pub fn final_html(&self) -> PathBuf {
        self.produce_dir().join("final.html")
    }

    fn publish_new_dir(&self) -> PathBuf {
        self.produce_dir().join("publish")
    }

    fn publish_legacy_dir(&self) -> PathBuf {
        self.dir.join("publish")
    }

    /// The new place once it exists, else the legacy one.
    pub fn publish_dir(&self) -> PathBuf {
        let now = self.publish_new_dir();
        if now.exists() {
            now
        } else {
            self.publish_legacy_dir()
        }
    }

    pub fn publish_json(&self) -> PathBuf {
        self.publish_dir().join("publish.json")
    }

    pub fn thumbnail_png(&self) -> PathBuf {
        self.publish_dir().join("thumbnail.png")
    }

    pub fn thumbnail_plain_png(&self) -> PathBuf {
        self.publish_dir().join("thumbnail-plain.png")
    }

    pub fn thumbnail_stamp(&self) -> PathBuf {
        self.publish_dir().join("thumbnail.stamp")
    }

    pub fn description_txt(&self) -> PathBuf {
        self.publish_dir().join("description.txt")
    }

    /// Appended to, never rewritten.
    pub fn requests_tsv(&self) -> PathBuf {
        self.dir.join("requests.tsv")
    }

    /// At 0644.
    pub fn write_file(&self, rel: &Path, bytes: &[u8]) -> Result<(), String> {
        let path = self.dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
        }
        fs::write(&path, bytes).map_err(|err| format!("{}: {err}", path.display()))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(FILE_MODE))
            .map_err(|err| format!("{}: {err}", path.display()))
    }
}

/// Shared by every project under the root.
pub fn assets_dir(root: &Path) -> PathBuf {
    root.join("assets")
}

/// The open project's `assets/`, for both Insert and ▨ Image (F2.12 S2, F3.5 S1).
pub fn open_assets_dir() -> PathBuf {
    assets_dir(&crate::startup::open_dir())
}

/// The one path rule, read side.
pub fn resolve(root: &Path, project: &Path, written: &str) -> PathBuf {
    if let Some(rel) = written.strip_prefix("project:") {
        project.join(rel)
    } else if written.starts_with('/') {
        PathBuf::from(written)
    } else {
        root.join(written)
    }
}

/// Write side: inside the project `project:<rel>`, under the application root root-relative, else absolute.
pub fn write_path(root: &Path, project: &Path, path: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(project) {
        format!("project:{}", slashes(rel))
    } else if let Ok(rel) = path.strip_prefix(root) {
        slashes(rel)
    } else {
        path.to_string_lossy().into_owned()
    }
}

fn slashes(rel: &Path) -> String {
    rel.to_string_lossy().replace('\\', "/")
}

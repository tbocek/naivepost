//! §11-flow-index §4 Model calls at a glance: the table's five rows, each checked against the module that counts it.

use crate::common::CallOf;
use naivepost::{
    cut_captions, llm_cache,
    model_calls::{self, Call, Stage},
    narrate_pass, prepare, produce_subtitles,
    project::{CutMode, MarkingPass},
    roles, shell,
};

/// The model-to-job mapping §2's tables are keyed on; `policy`, `tts` and `sd.cpp` have no LLM job.
fn job_of(model: &str) -> Option<roles::Job> {
    Some(match model {
        "describe" => roles::Job::Describe,
        "fix" => roles::Job::CleanTranscript,
        "retake" => roles::Job::Retakes,
        "textedit" => roles::Job::Joins,
        "cut" => roles::Job::ModelCut,
        "captions" | "speed" | "effects" => roles::Job::ClipRules,
        "narrate" => roles::Job::Narrate,
        "translate" => roles::Job::Subtitles,
        "youtube" => roles::Job::UploadText,
        _ => return None,
    })
}

#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s1_prepare_describe_fix_and_one_marking_pass() {
    let s = model_calls::prepare(40, 100, MarkingPass::Retakes, 0);
    assert_eq!(s.stage, Stage::Prepare);

    // describe ×(frames/4) — P.machine.describeFramesPerReq.
    let describe = s
        .of("describe")
        .expect("Prepare always describes its footage");
    assert_eq!(describe.calls, 10, "40 frames / 4 a call");
    assert_eq!(
        describe.calls,
        roles::vision_batches(40),
        "same divisor as the request builder"
    );
    assert!(describe.cached, "§4 marks the whole Prepare row cached");

    // fix ×(lines/25) — P.machine.fixBlockLines.
    let fix = s
        .of("fix")
        .expect("the fixer runs on every session with lines");
    assert_eq!(fix.calls, 4, "100 lines / 25 a block");
    assert_eq!(fix.calls, prepare::fixer_calls(100));
    assert!(fix.cached);

    // retake ×3 — P.machine.retakeRuns, the pooled identical runs.
    let retake = s
        .of("retake")
        .expect("markingPass retakes asks for retakes");
    assert_eq!(retake.calls, 3);
    assert_eq!(retake.calls, roles::RETAKE_RUNS_POOLED as usize);
    assert!(retake.cached);
    assert!(
        s.of("textedit").is_none(),
        "the table says \"or\": one marking pass, not both"
    );

    let joined = model_calls::prepare(8, 50, MarkingPass::Joins, 7);
    assert_eq!(joined.of("textedit").expect("joins runs textedit").calls, 7);
    assert!(
        joined.of("retake").is_none(),
        "no retake call under the joins pass"
    );
    assert!(joined.of("describe").is_some() && joined.of("fix").is_some());

    let unmarked = model_calls::prepare(8, 50, MarkingPass::None, 9);
    assert!(unmarked.of("retake").is_none() && unmarked.of("textedit").is_none());
    assert_eq!(
        unmarked.asked(),
        roles::vision_batches(8) + prepare::fixer_calls(50)
    );

    assert_eq!(
        s.asked(),
        describe.calls + fix.calls + retake.calls,
        "asked() is the bill the rows add up to"
    );
}

#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s2_cut_is_gated_by_cutmode_and_three_switches() {
    let all = model_calls::cut(23, CutMode::Model, true, true, true);

    // cut ×1 (+web) — only under P.policy.cutMode = model.
    let cut = all.of("cut").expect("cutMode model asks the cut model");
    assert_eq!(cut.calls, 1);
    assert!(cut.web, "§2 gives the cut the web tools");

    // captions ×(clips/5) — P.machine.captionBatch.
    let captions = all.of("captions").expect("captionsPass on");
    assert_eq!(
        captions.calls, 5,
        "23 clips in batches of 5, the short tail still a batch"
    );
    assert_eq!(captions.calls, cut_captions::batches(23).len());
    assert!(
        !captions.cached,
        "the caption pass is not one of cache/llm's five jobs"
    );

    assert_eq!(all.of("speed").expect("speedPass on").calls, 1);
    assert_eq!(all.of("effects").expect("decorationsPass on").calls, 1);

    // P.policy.cutMode = words: the cut model is not asked, but each pass is still its own switch.
    let words = model_calls::cut(23, CutMode::Words, true, true, true);
    assert!(words.of("cut").is_none(), "cutMode model only");
    assert_eq!(words.asked(), all.asked() - 1);
    assert!(
        words.of("captions").is_some()
            && words.of("speed").is_some()
            && words.of("effects").is_some()
    );

    // Turning one pass off drops exactly its row; the captions batch for 23 clips is five calls, counted per call.
    let baseline = all.asked();
    for (gone, index) in [("captions", 0usize), ("speed", 1), ("effects", 2)] {
        let switches = [index != 0, index != 1, index != 2];
        let off = model_calls::cut(23, CutMode::Model, switches[0], switches[1], switches[2]);
        assert!(off.of(gone).is_none(), "{gone} asked with its switch off");
        let dropped = match gone {
            "captions" => captions.calls,
            _ => 1,
        };
        assert_eq!(
            off.asked(),
            baseline - dropped,
            "one switch off costs {gone}'s calls"
        );
        assert_eq!(
            off.calls.len(),
            all.calls.len() - 1,
            "and one row out of the bill"
        );
    }

    let bare = model_calls::cut(23, CutMode::Model, false, false, false);
    assert_eq!(bare.asked(), 1);
    assert_eq!(
        model_calls::cut(23, CutMode::Words, false, false, false).asked(),
        0
    );
}

#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s3_narrate_writes_once_and_speaks_per_line() {
    let s = model_calls::narrate(9);

    // narrate ×1 (+web), not cached: the brief is rewritten whenever the prompt or the cut moves.
    let write = s.of("narrate").expect("Narrate writes");
    assert_eq!(write.calls, 1);
    assert!(write.web);
    assert_eq!(write.cached, narrate_pass::served_from_cache());
    assert!(!write.cached, "the reply cache never serves narration");

    // TTS ×(lines), cached under the frozen take key, so an unchanged line costs nothing to speak twice.
    let voice = s.of("tts").expect("every line is spoken");
    assert_eq!(voice.calls, 9);
    assert!(voice.cached, "cache/tts holds the takes");
    assert!(!voice.web, "audio.cpp gets no web tools");

    assert_eq!(s.asked(), 10, "one writer plus nine voices");
    assert_eq!(model_calls::narrate(0).asked(), 1);
}

#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s4_produce_upload_thumbnail_and_translate() {
    let s = model_calls::produce("a title card over a black frame", false, 320, 2);

    let upload = s.of("youtube").expect("Produce writes the upload text");
    assert_eq!(upload.calls, 1);
    assert!(upload.web);
    assert!(
        !upload.cached,
        "the upload text is not one of cache/llm's five jobs"
    );

    assert_eq!(
        s.of("sd.cpp")
            .expect("an instruction and no named frame draws one")
            .calls,
        1
    );

    // translate ×(languages × batches) — P.machine.translateBatch, 150 cues a request.
    let translate = s.of("translate").expect("two languages translate");
    assert_eq!(
        translate.calls, 6,
        "320 cues = 3 batches, times 2 languages"
    );
    assert_eq!(
        translate.calls,
        produce_subtitles::batches(320).len() * 2,
        "the product §4 spells out, from the batching that exists"
    );
    assert!(
        translate.cached,
        "translation is one of cache/llm's five jobs"
    );

    // A named frame needs no server: cutting it out of the source is not a model call.
    let framed = model_calls::produce("a title card over a black frame", true, 320, 2);
    assert!(framed.of("sd.cpp").is_none());
    assert!(!roles::thumbnail_wanted(
        "a title card over a black frame",
        true
    ));

    assert!(model_calls::produce("", false, 320, 2)
        .of("sd.cpp")
        .is_none());

    let none = model_calls::produce("x", false, 320, 0);
    assert_eq!(none.of("translate").map(|c| c.calls), Some(0));
    assert!(
        !none.one_line().contains("translate"),
        "a zero-count call renders nothing"
    );
}

#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s5_setup_is_the_new_policy_call_once() {
    // F0.7: runs on the next ▶ after the User Context changed, one derivation per change.
    let s = model_calls::setup();
    assert_eq!(s.stage, Stage::Setup);
    assert_eq!(s.calls.len(), 1, "exactly one model, asked once");
    let policy = &s.calls[0];
    assert_eq!(policy.model, "policy");
    assert_eq!(policy.calls, 1);
    assert!(
        !policy.web,
        "the policy call reads the context, not the web"
    );
    assert!(
        !policy.cached,
        "not one of cache/llm's five jobs: the tracker is what bounds it: one per changed context"
    );
    assert_eq!(s.asked(), 1);

    // Setup is a step, not a tab: nothing in the shell's four pages corresponds to it.
    assert_eq!(shell::Page::all().len(), 4);
    for page in shell::Page::all() {
        assert_ne!(page.label(), Stage::Setup.label(), "no tab is called Setup");
    }
    assert_eq!(
        [
            Stage::Prepare,
            Stage::Cut,
            Stage::Narrate,
            Stage::Produce,
            Stage::Setup
        ]
        .map(Stage::label),
        ["Prepare", "Cut", "Narrate", "Produce", "Setup"]
    );
}

#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s6_flags_agree_with_the_job_tables() {
    let steps = [
        model_calls::prepare(40, 100, MarkingPass::Retakes, 7),
        model_calls::prepare(40, 100, MarkingPass::Joins, 7),
        model_calls::cut(23, CutMode::Model, true, true, true),
        model_calls::narrate(9),
        model_calls::produce("draw it", false, 320, 2),
    ];
    let mut seen = Vec::new();
    for step in &steps {
        for call in &step.calls {
            if let Some(job) = job_of(call.model) {
                assert_eq!(
                    call.web,
                    roles::web_tools(job),
                    "{}'s web flag vs §2",
                    call.model
                );
                assert_eq!(
                    call.cached,
                    llm_cache::uses_cache(job),
                    "{}'s cached flag vs cache/llm's five jobs",
                    call.model
                );
                seen.push(call.model);
            } else {
                // `policy` is not one of §2's jobs; `tts`/`sd.cpp` are audio.cpp and sd.cpp, not the LLM.
                assert!(
                    matches!(call.model, "policy" | "tts" | "sd.cpp"),
                    "{} has no job mapping and should not be here",
                    call.model
                );
            }
        }
    }
    // Every mapped model showed up somewhere, so the check above was not vacuous.
    for model in [
        "describe",
        "fix",
        "retake",
        "textedit",
        "cut",
        "captions",
        "speed",
        "effects",
        "narrate",
        "translate",
        "youtube",
    ] {
        assert!(
            seen.contains(&model),
            "{model} never appeared to be checked"
        );
    }
}

#[test]
fn sec_11_flow_index_4_model_calls_at_a_glance_s6_a_call_is_counted_in_the_notation() {
    let plain = Call {
        model: "speed",
        calls: 1,
        web: false,
        cached: false,
    };
    // The cache is said once per step by the summary's own line, never as a "· cached" per call.
    assert_eq!(plain.counted(), "speed \u{d7}1");
    let web = Call {
        model: "cut",
        calls: 1,
        web: true,
        cached: false,
    };
    assert_eq!(web.counted(), "cut \u{d7}1 (+web)");
    let both = Call {
        model: "describe",
        calls: 10,
        web: false,
        cached: true,
    };
    assert_eq!(both.counted(), "describe \u{d7}10");
    assert_eq!(
        model_calls::produce("x", false, 320, 0).one_line(),
        "youtube \u{d7}1 (+web) \u{b7} sd.cpp \u{d7}1",
        "the zero-count translate row drops out of the joined line"
    );
    assert_eq!(
        model_calls::cut(23, CutMode::Words, false, false, false).one_line(),
        ""
    );
}

//! §02-services §3.1, the tool catalogue's shared layer: what every job is offered, the two shapes a result
//! comes back in, and how long a call may keep asking.

use naivepost::roles::Job;
use naivepost::tools::{self, Tool};

const JOBS: [Job; 9] = [
    Job::Describe,
    Job::CleanTranscript,
    Job::Joins,
    Job::Retakes,
    Job::ModelCut,
    Job::ClipRules,
    Job::Narrate,
    Job::UploadText,
    Job::Subtitles,
];

fn every_offered() -> Vec<Tool> {
    let mut all: Vec<Tool> = Vec::new();
    for tool in JOBS
        .iter()
        .flat_map(|job| tools::offered(*job))
        .chain(tools::policy_tools())
        .chain(tools::text_gate_tools())
        .chain(tools::who_tools())
        .chain(tools::plan_tools(&naivepost::plan_proto::Step::Revise(String::new())))
        .chain(tools::plan_tools(&naivepost::plan_proto::Step::Broll(0)))
    {
        if !all.contains(&tool) {
            all.push(tool);
        }
    }
    all
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s1_the_names_are_the_spec_spelling() {
    let names = [
        // 3.1 shared
        "get_context",
        "get_lines",
        "get_events",
        "web_search",
        "web_read",
        "get_frames",
        "finish",
        // 3.2 describe
        "describe_frames",
        // (`speech_around` is answered by name when called anyway, §3.2, but offered to no job.)
        // 3.3 fix
        "fix_line",
        // 3.4 retake marking
        "mark_abandoned",
        "unmark",
        // 3.5 text edit
        "remove_at_join",
        // 3.6 cut
        "add_segment",
        "remove_segment",
        "set_speed",
        "cut_status",
        "finish_cut",
        // 3.7 captions / speed / decorations
        "add_caption",
        "set_clip_speed",
        "add_effect",
        // 3.8 narration
        "write_line",
        "leave_silent",
        "list_emotions",
        "describe_insert",
        // 3.9 upload text and thumbnail
        "set_title",
        "set_description",
        "pick_frame",
        "set_thumbnail_instruction",
        // 3.10 translate
        "translate_lines",
        // 3.11 policy derivation
        "set_policy",
        // 3.12 text gate
        "judge_text",
        // 3.13 who is who
        "name_speakers",
        // 3.14 plan
        "read_source",
        "note_source",
        "set_outline",
        "set_script",
        "write_card",
    ];
    assert_eq!(names.len(), 37);

    // The array above and the offered tools are the same set: no name twice, none missing.
    let all = names
        .iter()
        .map(|name| {
            every_offered()
                .into_iter()
                .find(|tool| tool.name() == *name)
                .unwrap_or_else(|| panic!("{name} is in the spec's tables but not in Tool"))
        })
        .collect::<Vec<_>>();
    assert_eq!(all.len(), names.len());
    for name in names {
        assert_eq!(
            all.iter().filter(|tool| tool.name() == name).count(),
            1,
            "{name} offered more than once"
        );
    }
    assert_eq!(every_offered().len(), names.len());
    for tool in every_offered() {
        assert!(
            names.contains(&tool.name()),
            "{} is not one of §3's tools",
            tool.name()
        );
    }
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s1_tools_are_offered_per_job() {
    // §3.5: the text edit answers the words it removes, quoted, through its one call.
    assert_eq!(
        tools::offered(Job::Joins),
        vec![tools::Tool::RemoveAtJoin],
        "the text edit's one tool"
    );
    // §3.3: the transcript fix answers by one `fix_line` call a line.
    assert_eq!(
        tools::offered(Job::CleanTranscript),
        vec![tools::Tool::FixLine],
        "the transcript fix's one tool"
    );
    // §3.2: describe answers a batch by one `describe_frames` call.
    assert_eq!(
        tools::offered(Job::Describe),
        vec![tools::Tool::DescribeFrames],
        "describe's one tool"
    );

    // Each section's own tools arrive on exactly one job (§3.9's shared state on its two) and nowhere else.
    let exclusive = [
        (Tool::DescribeFrames, &[Job::Describe][..]),
        (Tool::FixLine, &[Job::CleanTranscript]),
        (Tool::MarkAbandoned, &[Job::Retakes]),
        (Tool::Unmark, &[Job::Retakes]),
        (Tool::AddSegment, &[Job::ModelCut]),
        (Tool::RemoveSegment, &[Job::ModelCut]),
        (Tool::SetSpeed, &[Job::ModelCut]),
        (Tool::CutStatus, &[Job::ModelCut]),
        (Tool::FinishCut, &[Job::ModelCut]),
        (Tool::AddCaption, &[Job::ClipRules]),
        (Tool::SetClipSpeed, &[Job::ClipRules]),
        (Tool::AddEffect, &[Job::ClipRules]),
        (Tool::WriteLine, &[Job::Narrate]),
        (Tool::LeaveSilent, &[Job::Narrate]),
        (Tool::ListEmotions, &[Job::Narrate]),
        (Tool::DescribeInsert, &[Job::Narrate]),
        (Tool::SetTitle, &[Job::UploadText]),
        (Tool::SetDescription, &[Job::UploadText]),
        (Tool::PickFrame, &[Job::UploadText]),
        (Tool::SetThumbnailInstruction, &[Job::UploadText]),
        (Tool::TranslateLines, &[Job::Subtitles]),
    ];
    for (tool, owners) in exclusive {
        for which in JOBS {
            let offered = tools::offered(which).contains(&tool);
            assert_eq!(
                offered,
                owners.contains(&which),
                "{} on {which:?}: offered {offered}, expected {}",
                tool.name(),
                owners.contains(&which)
            );
        }
    }

    // One way to end a cut, not two.
    let cut = tools::offered(Job::ModelCut);
    assert!(cut.contains(&Tool::FinishCut));
    assert!(
        !cut.contains(&Tool::Finish),
        "the cut has finish_cut instead"
    );
    for which in JOBS {
        // A join, a fix block, a batch of frames and one of subtitle lines are one ask each, the call the whole
        // answer: no rounds to end.
        if matches!(
            which,
            Job::ModelCut | Job::Joins | Job::CleanTranscript | Job::Describe | Job::Subtitles
        ) {
            continue;
        }
        let list = tools::offered(which);
        if !list.is_empty() {
            assert!(
                list.contains(&Tool::Finish),
                "{which:?} has no way to finish"
            );
        }
    }

    for which in JOBS {
        let list = tools::offered(which);
        for tool in &list {
            assert_eq!(
                list.iter().filter(|t| *t == tool).count(),
                1,
                "{} twice on {which:?}",
                tool.name()
            );
        }
    }
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s1_the_web_follows_the_web_tools_column() {
    for which in JOBS {
        let list = tools::offered(which);
        assert_eq!(
            list.contains(&Tool::WebSearch),
            matches!(which, Job::ModelCut | Job::Narrate | Job::UploadText),
            "web_search on {which:?}"
        );
        assert_eq!(
            list.contains(&Tool::WebRead),
            list.contains(&Tool::WebSearch),
            "{which:?}"
        );
    }
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s1_eight_rounds_then_no_answer() {
    assert_eq!(tools::TOOL_ROUNDS, 8);
    for round in 1..=8 {
        assert!(
            !tools::rounds_exhausted(round),
            "round {round} is inside the budget"
        );
    }
    assert!(tools::rounds_exhausted(9));
    assert!(tools::rounds_exhausted(u32::MAX));

    // A stalled run reads as a budget rather than a hang.
    let line = tools::exhausted_log("cut");
    assert!(line.starts_with("!!! "), "{line}");
    assert!(line.contains("cut"), "{line}");
    assert!(line.contains("8"), "{line}");
    assert_eq!(tools::exhausted_log("narrate").matches('8').count(), 1);
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s1_the_finish_nudge_happens_once() {
    assert!(!tools::asked_to_finish(0));
    assert!(tools::asked_to_finish(1));
    // Silent twice: already taken as finished.
    assert!(!tools::asked_to_finish(2));
    assert!(!tools::asked_to_finish(9));
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s1_a_problem_is_one_actionable_sentence() {
    let body = tools::error("frame 9 is not in this batch");
    assert_eq!(body, r#"{"error":"frame 9 is not in this batch"}"#);

    // Valid JSON whatever the sentence holds.
    let tricky = tools::error("the field \"again\" is missing -- send 0 for never picked up");
    let parsed: serde_json::Value = serde_json::from_str(&tricky).expect("still valid JSON");
    assert_eq!(
        parsed["error"].as_str().unwrap(),
        "the field \"again\" is missing -- send 0 for never picked up"
    );
    let multiline = tools::error("line 3\nhas a break");
    let parsed: serde_json::Value = serde_json::from_str(&multiline).expect("still valid JSON");
    assert!(parsed["error"].as_str().unwrap().contains('\n'));

    // Exactly one key: no code, no severity for the model to interpret.
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed.as_object().unwrap().len(), 1);

    #[derive(serde::Serialize)]
    struct Placed {
        frame: u32,
        at: f64,
    }
    let ok = tools::ok(&Placed { frame: 3, at: 12.5 });
    assert_eq!(ok, r#"{"frame":3,"at":12.5}"#);
}

/// One budget for the ladder.
#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s1_the_web_caps_are_small_on_purpose() {
    // A page past these bounds buys nothing a snippet would not.
    assert_eq!(tools::WEB_SEARCH_MAX_HITS, 8);
    assert_eq!(tools::WEB_READ_MAX_BYTES, 6000);
    assert_eq!(tools::WEB_CALL_SECONDS, 45);

    // Three queries share the one budget, rather than holding a step open for minutes.
    let (seconds, queries) = tools::web_ladder_budget();
    assert_eq!((seconds, queries), (45, 3));
}

/// How a moment is quoted back to the model, its own wrong number included.
#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s1_seconds_are_read_as_mm_ss() {
    assert_eq!(tools::mm_ss(0.0), "00:00");
    assert_eq!(
        tools::mm_ss(59.4),
        "00:59",
        "the fraction is not a rounding question"
    );
    assert_eq!(tools::mm_ss(60.0), "01:00");
    // Past an hour the minutes keep counting: 02:05 would read as two minutes past something.
    assert_eq!(tools::mm_ss(3725.0), "62:05");
    assert_eq!(tools::mm_ss(-3.0), "00:00");
}

/// §3.11 runs once per project (F0.7), so it belongs to no job.
#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s1_policy_derivation_is_offered_alone() {
    let list = tools::policy_tools();
    let names: Vec<&str> = list.iter().map(|tool| tool.name()).collect();
    assert_eq!(names, vec!["get_context", "set_policy"]);

    // It sets the fields that decide which jobs run, so offering it inside one would let a job re-shape the run.
    for which in JOBS {
        assert!(
            !tools::offered(which).contains(&Tool::SetPolicy),
            "set_policy leaked into {which:?}"
        );
    }
}

/// Leaked once so the borrowed slice outlives any one test.
fn policy_pairs() -> &'static [(&'static str, String)] {
    let built: Vec<(&'static str, String)> = vec![("markingPass", "retakes".to_string())];
    Box::leak(built.into_boxed_slice())
}

fn reads_context<'a>(
    lines: &'a [naivepost::textfmt::Line],
    events: &'a [naivepost::textfmt::FrameEvent],
) -> naivepost::tool_reads::Context<'a> {
    static FRAMES: [f64; 3] = [10.0, 12.5, 15.0];
    naivepost::tool_reads::Context {
        user_context: "hand-cut demo, no music",
        job: Job::CleanTranscript,
        policy: policy_pairs(),
        lines,
        events,
        frames: &FRAMES,
    }
}

fn call(name: &str, args: serde_json::Value) -> naivepost::exchanges::ToolCall {
    naivepost::exchanges::ToolCall {
        name: name.to_string(),
        args: args.to_string(),
        result: String::new(),
    }
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s2_get_lines_answers_with_the_stamped_rows()
{
    let lines = [
        naivepost::textfmt::Line {
            start: 0.0,
            end: 1.5,
            speaker: "S1".into(),
            text: "first row".into(),
        },
        naivepost::textfmt::Line {
            start: 1.5,
            end: 62.25,
            speaker: "S1".into(),
            text: "second row".into(),
        },
        naivepost::textfmt::Line {
            start: 62.25,
            end: 64.0,
            speaker: "S2".into(),
            text: "third row".into(),
        },
    ];
    let ctx = reads_context(&lines, &[]);
    let answer = naivepost::tool_reads::dispatch(
        &ctx,
        &call("get_lines", serde_json::json!({"from": 1, "to": 2})),
    )
    .expect("get_lines is a shared read and must be answered");
    let body: serde_json::Value = serde_json::from_str(&answer).expect("ok shape");
    assert_eq!(body["from"], 1.0);
    assert_eq!(body["to"], 2.0);
    let rows = body["lines"].as_array().expect("a list of rows");
    assert_eq!(
        rows.len(),
        2,
        "line numbers are 1-based over the rows the request numbered"
    );
    // Stamped as the request stamps them (mm:ss both ends), so a number read back means the second shown.
    assert_eq!(rows[0], "00:00-00:01\tS1\tfirst row");
    assert_eq!(rows[1], "00:01-01:02\tS1\tsecond row");

    // A quoted number is a spelling, not a wrong argument.
    let quoted = naivepost::tool_reads::dispatch(
        &ctx,
        &call("get_lines", serde_json::json!({"from": "2", "to": "4"})),
    )
    .expect("answered");
    let body: serde_json::Value = serde_json::from_str(&quoted).unwrap();
    assert_eq!(
        body["lines"].as_array().unwrap().len(),
        2,
        "rows 2 and 3, clamped to what exists"
    );

    // Missing arguments come back as one actionable sentence (§3).
    let missing = naivepost::tool_reads::dispatch(&ctx, &call("get_lines", serde_json::json!({})))
        .expect("answered");
    assert!(
        missing.contains("\"error\""),
        "bad args are an error sentence: {missing}"
    );
    assert!(
        missing.contains("from") && missing.contains("to"),
        "it names what to send: {missing}"
    );
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s2_get_events_keeps_rows_that_overlap_the_range(
) {
    let events = [
        naivepost::textfmt::FrameEvent {
            start: 0.0,
            end: 5.0,
            text: "editor open".into(),
        },
        naivepost::textfmt::FrameEvent {
            start: 5.0,
            end: 12.0,
            text: "clip dragged in".into(),
        },
        naivepost::textfmt::FrameEvent {
            start: 20.0,
            end: 24.0,
            text: "export dialog".into(),
        },
    ];
    let ctx = reads_context(&[], &events);
    let answer = naivepost::tool_reads::dispatch(
        &ctx,
        &call("get_events", serde_json::json!({"from": 4.0, "to": 6.0})),
    )
    .expect("get_events is a shared read and must be answered");
    let body: serde_json::Value = serde_json::from_str(&answer).unwrap();
    let rows = body["events"].as_array().unwrap();
    // Overlap, not containment, as `fix_transcripts::context_text` applies.
    assert_eq!(
        rows.len(),
        2,
        "the two rows whose span touches 4-6 s: {rows:?}"
    );
    assert!(rows[0].as_str().unwrap().contains("editor open"));
    assert!(rows[1].as_str().unwrap().contains("clip dragged in"));
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s2_get_context_echoes_the_context_and_this_jobs_policy(
) {
    let ctx = reads_context(&[], &[]);
    let answer = naivepost::tool_reads::dispatch(&ctx, &call("get_context", serde_json::json!({})))
        .expect("get_context is a shared read and must be answered");
    let body: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(body["userContext"], "hand-cut demo, no music");
    assert_eq!(
        body["policy"]["markingPass"], "retakes",
        "only the fields this job reads"
    );
    assert!(
        body["job"].is_string(),
        "the job says which rules these answers are under"
    );
}

#[test]
fn sec_02_services_3_tool_catalogue_rewrite_directive_b_s2_finish_is_left_to_the_job_that_owns_its_check_list(
) {
    let ctx = reads_context(&[], &[]);
    // Every job finishes with its own check list, so a generic ok here would pre-empt them.
    assert!(
        naivepost::tool_reads::dispatch(&ctx, &call("finish", serde_json::json!({}))).is_none(),
        "finish belongs to the caller's job tools"
    );
    assert!(
        naivepost::tool_reads::dispatch(&ctx, &call("fix_line", serde_json::json!({"n": 1})))
            .is_none(),
        "a job's own tool is not the shared layer's to answer"
    );
}

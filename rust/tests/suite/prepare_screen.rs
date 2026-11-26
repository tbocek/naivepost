//! §04-prepare#1-screen as plain logic: the Prepare page's two readouts and the controls it no longer carries.

use std::fs;
use std::path::PathBuf;

use naivepost::bench;
use naivepost::layout::Tree;
use naivepost::prepare;
use naivepost::project::{Project, Source};
use naivepost::shell::{Page, Shell};

/// One footage row and one listened-only recording, stored `project:` + root-relative (§01).
const LECTURE: &str = "project:sources/lecture.mkv";
const MIC: &str = "project:sources/mic.wav";

/// `Shell` has no constructor (the window owns one), so it is built from `Default` with the page set.
fn shell_on(page: Page) -> Shell {
    Shell {
        page,
        help_page: page,
        ..Shell::default()
    }
}

fn prepare_shell() -> Shell {
    shell_on(Page::Prepare)
}

/// Its own `.naivepost` tree per test, since the counts read files off disk; the pid keeps runs apart.
fn scratch(tag: &str) -> (PathBuf, Tree) {
    let root = std::env::temp_dir().join(format!("naivepost-prep-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let dir = root.join(format!("{tag}.naivepost"));
    fs::create_dir_all(&dir).expect("project folder");
    let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
    (root, tree)
}

fn source(path: &str, footage: bool) -> Source {
    Source {
        path: path.to_string(),
        footage,
        narrator: 0,
        sepvoice: false,
        tracks: vec![],
        sound_off: false,
        sound_from: Vec::new(),
        group: String::new(),
        clip: false,
    }
}

/// `prepare::count`'s lane (file name minus extension), repeated because it is private.
fn lane_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(at) if at > 0 => name[..at].to_string(),
        _ => name.to_string(),
    }
}

/// `n` frame files where F1.6's 250 ms grid extraction leaves them.
fn seed_frames(tree: &Tree, path: &str, n: usize) {
    let dir = tree.frames_dir(&lane_of(path));
    fs::create_dir_all(&dir).expect("frames dir");
    for i in 0..n {
        fs::write(
            dir.join(format!("2026-09-16_18-43-0{}.000.jpg", i % 10)),
            b"jpg",
        )
        .expect("frame file");
    }
}

/// `n` lines plus a trailing blank, so the blank proves the reader counts lines, not newlines.
fn seed_transcript(tree: &Tree, path: &str, n: usize) {
    let file = tree.transcript_tsv(&lane_of(path));
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).expect("transcript parent");
    }
    let mut text = String::new();
    for i in 0..n {
        text.push_str(&format!("word{i}\t0.0\t1.0\n"));
    }
    text.push('\n');
    fs::write(&file, text).expect("transcript");
}

/// §1 badge 6: the row predicts work, not files, so both arrow pairs are needed.
#[test]
fn sec_04_prepare_1_screen_s_inputs_readout_names_both_arms() {
    let counts = prepare::Counts {
        frames: 9,
        lines: 26,
    };
    assert_eq!(
        prepare::inputs_readout(&counts),
        "9 frames \u{2192} 3 vision \u{b7} 26 lines \u{2192} 2 fixer",
        "the exact sentence §1 spells, arrows included"
    );
    // Through the shell, which is what the label draws.
    let shell = prepare_shell();
    assert_eq!(
        shell.inputs(None, &Project::default(), &Default::default(), &Default::default()),
        prepare::NO_INPUTS,
        "with no folder open the row says where to add sources — §6 replaced \"nothing read yet\", which named nothing"
    );
}

#[test]
fn sec_04_prepare_1_screen_s_inputs_divisors_are_the_named_parameters() {
    assert_eq!(naivepost::roles::vision_batches(4), 1);
    assert_eq!(naivepost::roles::vision_batches(8), 2);
    assert_eq!(
        naivepost::roles::vision_batches(9),
        3,
        "// P.machine.describeFramesPerReq"
    );

    assert_eq!(prepare::FIX_BLOCK_LINES, 25);
    assert_eq!(prepare::fixer_calls(25), 1);
    assert_eq!(prepare::fixer_calls(50), 2);
    assert_eq!(prepare::fixer_calls(51), 3, "// P.machine.fixBlockLines");
}

/// A file that is only listened to has no frames; every source contributes transcript lines.
#[test]
fn sec_04_prepare_1_screen_s_count_puts_frames_only_on_footage() {
    let (_keep, tree) = scratch("count");
    seed_frames(&tree, LECTURE, 9);
    seed_transcript(&tree, LECTURE, 26);
    seed_frames(&tree, MIC, 40);
    seed_transcript(&tree, MIC, 10);

    let project = Project {
        sources: vec![source(LECTURE, true), source(MIC, false)],
        ..Default::default()
    };

    let counts = prepare::count(&tree, &project);
    assert_eq!(
        counts,
        prepare::Counts {
            frames: 9,
            lines: 36
        },
        "the audio-only row's 40 frames are not counted, its lines are"
    );
}

/// §1 badge 6's per-file tooltip: a source with nothing counted still gets its line.
#[test]
fn sec_04_prepare_1_screen_s_inputs_tip_is_one_line_per_source_in_order() {
    let (_keep, tree) = scratch("tip");
    seed_frames(&tree, LECTURE, 9);
    seed_transcript(&tree, LECTURE, 26);

    let project = Project {
        sources: vec![source(LECTURE, true), source(MIC, false)],
        ..Default::default()
    };

    let tip = prepare::inputs_tip(&tree, &project);
    let lines: Vec<&str> = tip.lines().collect();
    assert_eq!(lines.len(), 2, "one line per source, got {lines:?}");
    assert!(
        lines[0].starts_with("lecture.mkv: "),
        "the first line names the first source by FILE NAME, not by the `project:`-prefixed path it is stored as: {:?}",
        lines[0]
    );
    assert!(
        lines[0].contains("9 frames") && lines[0].contains("26 lines"),
        "and carries that file's own counts: {:?}",
        lines[0]
    );
    assert!(
        lines[1].starts_with("mic.wav: "),
        "the second source keeps the project's order: {:?}",
        lines[1]
    );
    assert!(
        lines[1].contains("0 frames"),
        "an uncounted file still shows, as a zero rather than as missing: {:?}",
        lines[1]
    );

    // And the shell hands that tooltip to the page only for Prepare.
    let shell = prepare_shell();
    assert_eq!(
        shell.inputs_tip(Some(&tree), &project),
        Some(tip.clone()),
        "Prepare's readout tooltip is the per-file list"
    );
    let cut_shell = shell_on(Page::Cut);
    assert_eq!(
        cut_shell.inputs_tip(Some(&tree), &project),
        None,
        "no other page has a per-file inputs tooltip"
    );
    assert_eq!(
        shell.inputs_tip(None, &project),
        Some(prepare::NO_INPUTS_TIP.to_string()),
        "with no folder the tooltip says what was counted, which is nothing"
    );
}

/// §1 badge **7**: "Outputs: one folder button for `prepare/`, label 'Prepare:' + count".
#[test]
fn sec_04_prepare_1_screen_s_outputs_label_and_three_subfolder_tooltip() {
    let (_keep, tree) = scratch("outputs");
    let shell = prepare_shell();
    assert_eq!(
        shell.outputs(None),
        "",
        "no folder open means no count, not a zero"
    );
    assert_eq!(
        shell.outputs(Some(&tree)),
        prepare::NO_OUTPUTS,
        "a page that has written nothing says so plainly rather than claiming \"Prepare: 0\", which would read as a run that produced nothing on purpose"
    );

    seed_frames(&tree, LECTURE, 9);
    seed_transcript(&tree, LECTURE, 26);
    let total = prepare::outputs_count(&tree);
    assert!(
        total >= 10,
        "the count covers the whole prepare/ tree: {total}"
    );
    // Round-tripped through the row's own helpers, not a literal the test invented.
    let (bytes, newest) = prepare::outputs_size(&tree);
    assert_eq!(
        shell.outputs(Some(&tree)),
        format!(
            "{} {}",
            prepare::OUTPUTS_LABEL,
            prepare::outputs_readout(total, bytes, newest).0
        ),
        "the row prints the spec's label followed by the count and its size"
    );
    assert!(
        shell
            .outputs(Some(&tree))
            .starts_with(prepare::OUTPUTS_LABEL),
        "label first, as §1 writes it"
    );

    for sub in [
        "prepare/inputs/",
        "prepare/describe/",
        "prepare/transcript/",
    ] {
        assert!(
            prepare::OUTPUTS_TIP.contains(sub),
            "the tooltip must name {sub}, it says: {:?}",
            prepare::OUTPUTS_TIP
        );
    }
    // The label is built from the same constant, so a reworded tooltip cannot drop a subfolder.
    assert_eq!(
        prepare::NO_OUTPUTS,
        "nothing yet",
        "an Outputs row over a folder that never ran says so plainly"
    );
}

#[test]
fn sec_04_prepare_1_screen_s_outputs_folder_is_what_was_counted() {
    let (_keep, tree) = scratch("samefolder");
    seed_frames(&tree, LECTURE, 3);
    let shell = prepare_shell();
    let counted = prepare::outputs_count(&tree);
    let pointed = shell.output_dir(&tree);
    assert_eq!(pointed, tree.prepare_dir(), "the button points at prepare/");
    assert!(
        pointed.join("inputs").is_dir() || counted == 0,
        "the folder the button opens is the folder the count walked"
    );
}

/// Style comes off the User Context (F0.7); frames keep their size and are scaled only for the model (F1.7).
#[test]
fn sec_04_prepare_1_screen_s_no_style_and_no_frame_size_control() {
    let banned = [
        "Style",
        "style",
        "Frame size",
        "frame size",
        "Original",
        "480p",
        "720p",
    ];
    for row in bench::ROWS.iter() {
        for word in banned {
            assert!(
                !row.title.contains(word),
                "the bench must not offer {word}: rows are {:?}",
                bench::ROWS.iter().map(|r| r.title).collect::<Vec<_>>()
            );
        }
    }
    assert_eq!(
        bench::ROWS.len(),
        13,
        "row 0 + twelve prompts in pipeline order"
    );
    assert_eq!(bench::ROWS[0].title, "User Context");
    assert!(bench::is_context(&bench::ROWS[0]));
    // Language comes from the User Context too (P.policy.language), English when it does not say.
    assert_eq!(Project::default().policy.language.value, "en");
}

/// A source stored `project:` + root-relative resolves inside the project, so counts mean this session's files.
#[test]
fn sec_04_prepare_1_screen_s_counts_ignore_paths_that_are_not_there() {
    let (_keep, tree) = scratch("missing");
    let project = Project {
        sources: vec![source("project:gone.mkv", true)],
        ..Default::default()
    };
    let counts = prepare::count(&tree, &project);
    assert_eq!(
        counts,
        prepare::Counts::default(),
        "a file that is not there counts as nothing rather than as an error"
    );
    let tip = prepare::inputs_tip(&tree, &project);
    assert!(
        tip.starts_with("project:gone.mkv: "),
        "an uncounted file still gets its line in the tooltip; `base_name` keeps the stored \
`project:` prefix because a lane name is derived from the same string (see `prepare::lane`), so \
what this pins is that a missing file shows as zeros rather than vanishing: {tip:?}"
    );
}

/// Before Open, a "0 files" or "newest just now" would be claims about a folder the app has never seen.
#[test]
fn sec_04_prepare_6_details_confirmed_against_the_code_verification_pass_readouts_say_no_sources_and_no_age_without_a_project(
) {
    let shell = prepare_shell();
    let project = Project::default();
    assert_eq!(
        shell.inputs(None, &project, &Default::default(), &Default::default()),
        prepare::NO_INPUTS,
        "the row names the remedy, not a zero"
    );
    assert_eq!(
        shell.inputs_tip(None, &project),
        Some(prepare::NO_INPUTS_TIP.to_string()),
        "and its tooltip says what the arithmetic covered"
    );
    assert_eq!(shell.outputs(None), "", "no folder open, no sentence");
    assert_eq!(shell.outputs_tip(None), None, "and no tooltip either");
    let (_keep, tree) = scratch("empty-readout");
    assert_eq!(
        shell.outputs(Some(&tree)),
        prepare::NO_OUTPUTS,
        "\"nothing yet\", not \"Prepare: 0 files, 0 B\""
    );
    assert_eq!(
        shell.outputs_tip(Some(&tree)),
        None,
        "an empty folder has no newest file, so no \"newest <ago>\" is invented"
    );
    // The age is Prepare's alone: only Prepare's walk looks at stamps.
    let cut_shell = shell_on(Page::Cut);
    assert_eq!(
        cut_shell.outputs_tip(Some(&tree)),
        None,
        "Cut has no age to show"
    );
}

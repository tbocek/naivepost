//! §06-effects §5 cards — the render's caller for cards, s9–s15: one insert path in, a finished picture out
//! (holes filled or the card redrawn, an animated card baked to one static SVG per frame at the bake fps).

use std::path::{Path, PathBuf};

use naivepost::cut::Seg;
use naivepost::cut_cards as cards;
use naivepost::cut_insert;
use naivepost::layout::Tree;
use naivepost::produce_cards;
use naivepost::produce_exec as exec;
use naivepost::produce_render as render;
use naivepost::produce_translate;
use naivepost::project::Produce;

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("np-06e5-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn card_file(tag: &str, name: &str, doc: &str) -> PathBuf {
    let dir = temp_root(tag);
    let path = dir.join(name);
    std::fs::write(&path, doc).unwrap();
    path
}

/// A plain 1920×1080 card around `body`.
fn canvas(body: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\"\
         viewBox=\"0 0 1920 1080\"><rect width=\"1920\" height=\"1080\" fill=\"#0d1117\"/>{body}</svg>"
    )
}

/// §8: a shipped card is redrawn from its generator with the path's arguments merged over its defaults.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s9_a_stamped_card_is_redrawn_by_its_card() {
    let shipped = cards::badge_svg("S", "S tier");
    assert_eq!(
        cards::stamped(&shipped),
        Some(("badge", "letter=S&caption=S tier")),
        "a shipped card records the arguments it was drawn with: {shipped}"
    );

    let plain = produce_cards::draw("assets/s.svg", &shipped);
    assert_eq!(plain.arrived, cards::drawn_by("badge", None));
    assert_eq!(plain.arrived, "drawn by the built-in badge card");
    assert!(
        plain.logs.contains(&plain.arrived.clone()),
        "{:?}",
        plain.logs
    );
    assert!(plain.drawn.contains(">S</text>"), "{}", plain.drawn);
    assert!(
        !plain.drawn.contains("{{"),
        "a redrawn card has no holes left"
    );

    let asked = produce_cards::draw("assets/s.svg?caption=Champion%20run", &shipped);
    assert!(
        asked
            .arrived
            .starts_with("drawn by the built-in badge card, except that "),
        "{asked:?}"
    );
    assert!(asked.arrived.contains("caption"), "{}", asked.arrived);
    assert!(asked.drawn.contains("Champion run"), "{}", asked.drawn);
    assert!(
        !asked.drawn.contains("S tier"),
        "the shipped caption is gone: {}",
        asked.drawn
    );
    assert!(!asked.drawn.contains("{{"), "{}", asked.drawn);

    let merged = produce_cards::merge_args(
        "letter=S&caption=S tier",
        &[("caption".to_string(), "Best of 2026".into())],
    );
    assert_eq!(merged[0], ("letter".to_string(), "S".to_string()));
    assert_eq!(
        merged[1],
        ("caption".to_string(), "Best of 2026".to_string())
    );
    assert_eq!(
        produce_cards::changed_note("letter=S", &[]),
        None,
        "nothing typed is nothing to except"
    );
}

/// §5 + §8: the scope answers a hole, else its fallback; a comment's hole is left alone; values are XML-escaped.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s10_an_unstamped_card_is_filled_in() {
    let doc = canvas(
        "<!-- Input: title | Title | big --><!-- a hole in a comment: {{note}} -->\
         <text x=\"100\" y=\"200\">{{title}}</text>\
         <text x=\"100\" y=\"300\">{{who|nobody}}</text>",
    );
    let args = vec![
        ("title".to_string(), "Ranks & records".to_string()),
        ("extra".to_string(), "unused".to_string()),
    ];
    let filled = produce_cards::draw("assets/mine.svg", &doc);
    let joined = cards::fill(&doc, &args);

    assert_eq!(
        filled.arrived,
        cards::FILLED_IN,
        "\"filled in\", not \"drawn by\""
    );
    assert!(
        joined.contains("Ranks &amp; records"),
        "the value arrives XML-escaped: {joined}"
    );
    assert!(
        joined.contains(">nobody<"),
        "an unanswered hole takes its fallback: {joined}"
    );
    assert!(!joined.contains("{{title}}"), "{joined}");
    assert!(
        joined.contains("{{note}}"),
        "a hole inside a comment stays a comment: {joined}"
    );
    let arrived = produce_cards::arrive("assets/mine.svg", &doc);
    assert!(
        arrived.logs.iter().any(|line| line == cards::FILLED_IN),
        "{:?}",
        arrived.logs
    );
}

/// §8: parameters the picture has nowhere for are said (`cut_cards::IGNORED`), not swallowed.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s11_parameters_with_nowhere_to_go_are_ignored() {
    let doc = canvas("<text x=\"100\" y=\"200\">hand-drawn, no holes</text>");
    let card = produce_cards::draw("assets/plain.svg?title=Anything", &doc);
    assert_eq!(card.arrived, cards::IGNORED);
    assert!(
        card.logs.iter().any(|line| line == cards::IGNORED),
        "{:?}",
        card.logs
    );
    assert_eq!(
        card.drawn, doc,
        "nothing was written into a picture with no holes"
    );

    // No arguments: nothing to ignore, so the note is "filled in".
    let quiet = produce_cards::draw("assets/plain.svg", &doc);
    assert_eq!(quiet.arrived, cards::FILLED_IN);
}

/// §8: a card must be self-contained; of three cases only an absolute href stops the bake.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s12_a_card_carries_its_own_images_and_fonts() {
    let inline = canvas(
        "<image href=\"data:image/png;base64,iVBORw0KGgo=\" x=\"0\" y=\"0\"/>\
         <animate attributeName=\"opacity\" values=\"0;1\" keyTimes=\"0;1\" dur=\"2s\" fill=\"freeze\"/>",
    );
    let ok = produce_cards::arrive("assets/data.svg", &inline);
    assert!(
        ok.baked(),
        "a self-contained animated card bakes: {:?}",
        ok.logs
    );
    assert!(
        ok.logs.iter().all(|line| !line.starts_with("!!!")),
        "{:?}",
        ok.logs
    );

    // An empty href is how an attribute says "no image here": left alone.
    let empty = canvas("<image href=\"\" x=\"0\" y=\"0\"/>");
    assert_eq!(cards::absolute_href(&empty), None);

    let linked = canvas("<image href=\"/home/dev/logo.png\" x=\"0\" y=\"0\"/>");
    let refused = produce_cards::arrive("assets/linked.svg", &linked);
    assert!(!refused.baked(), "a refused card is not baked");
    let refusal = refused
        .logs
        .iter()
        .find(|line| line.starts_with("!!!"))
        .expect("the refusal is logged");
    assert!(refusal.contains("/home/dev/logo.png"), "{refusal}");
    assert_eq!(
        refused.logs.first().map(String::as_str),
        Some(refusal.as_str()),
        "it comes first: {:?}",
        refused.logs
    );
    assert_eq!(
        refused.still.as_deref(),
        Some("linked-filled.svg"),
        "and the clip still gets one file"
    );

    let webfont =
        canvas("<style>@font-face { font-family: X }</style><text x=\"1\" y=\"2\">hi</text>");
    let faced = produce_cards::arrive("assets/font.svg", &webfont);
    assert!(
        faced
            .logs
            .iter()
            .any(|line| line.contains("@font-face") && line.starts_with(">>>")),
        "{:?}",
        faced.logs
    );
    assert!(
        !faced.logs.iter().any(|line| line.starts_with("!!!")),
        "a font is not a refusal: {:?}",
        faced.logs
    );
}

/// §5: a 2 s animation bakes static frames, each carrying what [`cards::value_at`] answers at its second.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s13_an_animated_card_bakes_one_static_svg_per_frame() {
    let doc = canvas(
        "<text x=\"100\" y=\"200\" opacity=\"0\">Hello<animate attributeName=\"opacity\" values=\"0;1\"\
         keyTimes=\"0;1\" dur=\"2s\" fill=\"freeze\"/></text>",
    );
    let card = produce_cards::arrive("assets/titled.svg", &doc);

    assert_eq!(card.length, Some(2.0), "{:?}", card.length);
    let times = cards::bake_times(2.0);
    // The bake adds a finished frame at the animation's end, so a 2 s card lands its frozen value.
    assert_eq!(times.len(), 50, "2 s at 25 fps");
    assert_eq!(
        card.frames.len(),
        times.len() + 1,
        "one frame per moment, plus the finished one"
    );
    assert_eq!(card.frame_dir(), "titled.frames", "{}", card.frame_dir());
    assert_eq!(card.still, None, "a baked card has no single static file");

    assert_eq!(card.frames.first().unwrap().0, "f00000.svg");
    assert_eq!(
        card.frames.last().unwrap().0,
        format!("f{:05}.svg", card.frames.len() - 1)
    );
    assert_eq!(produce_cards::frame_name(7), "f00007.svg");

    let anim = cards::parse_anim(
        "<animate attributeName=\"opacity\" values=\"0;1\" keyTimes=\"0;1\" dur=\"2s\" fill=\"freeze\"/>",
    )
    .unwrap();
    let first = &card.frames[0].1;
    let middle = &card.frames[25].1;
    // Read fresh: `frames` grew after the earlier bindings were taken.
    let last = card.frames.last().cloned().unwrap();
    assert!(
        first.contains("opacity=\"0\""),
        "frame 0 reads the start: {first}"
    );
    let expected = cards::value_at(&anim, times[25]).unwrap();
    assert!(
        middle.contains(&format!("opacity=\"{expected}\"")),
        "frame 25 should read {expected}: {middle}"
    );
    let _ = first;

    for (name, text) in &card.frames {
        assert!(
            !text.contains("<animate"),
            "{name} still carries an animation tag"
        );
        assert!(!text.contains("</text><animate"), "{name}");
        assert!(text.contains("<svg"), "{name} is still a document");
    }
    // `bake_times(2.0)` stops at 1.96 s, so the frozen value is carried by the last frame, once.
    assert_eq!(
        last.1.matches("opacity=").count(),
        1,
        "one opacity per frame: {}",
        last.1
    );
    assert!(
        last.1.contains("opacity=\"1\""),
        "freeze holds the end: {}",
        last.1
    );
    assert!(
        produce_cards::frame_pattern(Path::new("/tmp/x/a.frames")).ends_with("a.frames/f%05d.svg")
    );
}

/// §5's CSS subset, plus §8's sentence for a CSS animation whose @keyframes are missing.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s14_css_animations_bake_and_a_missing_keyframe_is_a_still() {
    let doc = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\">\
               <style>.fade { animation: fade 2s ease-in-out 0s 1 forwards }\
               @keyframes fade { from { opacity: 0 } to { opacity: 1 } }</style>\
               <rect class=\"fade\" width=\"10\" height=\"10\"/></svg>";
    let rules = produce_cards::css_rules(doc);
    assert_eq!(rules.len(), 1, "{rules:?}");
    assert_eq!(rules[0].selector, ".fade");
    assert_eq!(rules[0].property, "opacity");
    assert_eq!(rules[0].keyframes.as_deref(), Some("fade"));
    assert_eq!(rules[0].steps.len(), 2);
    assert_eq!(rules[0].easing, cards::easing("ease-in-out").unwrap());
    assert!(rules[0].style_at(1.0).unwrap().contains("opacity:"));
    let shaped = rules[0].style_at(1.0).unwrap();
    let value: f64 = shaped.split(':').nth(1).unwrap().trim().parse().unwrap();
    assert!(
        (0.35..0.5).contains(&value),
        "ease-in-out at half time: {shaped}"
    );
    assert_eq!(
        rules[0].style_at(3.0).as_deref(),
        Some("opacity:1"),
        "forwards holds the last step"
    );

    let card = produce_cards::arrive("assets/css.svg", doc);
    assert_eq!(card.length, Some(2.0), "{:?}", card.length);
    assert_eq!(card.frames.len(), cards::bake_times(2.0).len() + 1);
    assert!(
        card.frames[40].1.contains("style=\"opacity:"),
        "{}",
        card.frames[40].1
    );
    for (_, text) in &card.frames {
        // The sheet is dropped from every frame, or the renderer would animate the baked picture a second time.
        assert!(
            !text.contains("@keyframes"),
            "a frame is a picture, not a stylesheet: {text}"
        );
        assert!(!text.contains("<style"), "and no stylesheet at all: {text}");
    }

    let lost = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\">\
                <style>.fade { animation: vanished 2s linear forwards } .other { opacity: 0.5 }</style>\
                <rect class=\"fade\" width=\"10\" height=\"10\"/></svg>";
    assert_eq!(
        produce_cards::css_rules(lost).len(),
        1,
        "a rule whose @keyframes are missing is still a rule, so the reason can be said"
    );
    let card = produce_cards::arrive("assets/assets/lost.css.svg", lost);
    assert_eq!(
        card.frames.len(),
        0,
        "nothing to interpolate means no frames"
    );
    assert_eq!(card.length, None, "and so no length of its own");
    assert!(
        card.logs
            .iter()
            .any(|line| line == "lost.css.svg: a CSS animation with no @keyframes in the file \u{2014} drawn as a still"),
        "{:?}",
        card.logs
    );

    // Outside the granted properties the bake refuses rather than approximating: the card is a still.
    let outside = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1920\" height=\"1080\">\
                   <style>.bar { animation: grow 2s linear forwards }\
                   @keyframes grow { from { stroke-width: 1 } to { stroke-width: 8 } }</style>\
                   <rect class=\"bar\" width=\"10\" height=\"10\"/></svg>";
    assert!(!cards::css_supported("stroke-width: 3"));
    assert_eq!(
        produce_cards::css_rules(outside).len(),
        1,
        "the rule is read; its property is not one §5 grants"
    );
    assert_eq!(
        produce_cards::css_rules(outside)[0].property,
        "",
        "nothing in those keyframes is a granted property, so there is nothing to ramp"
    );
    let still = produce_cards::arrive("assets/outside.svg", outside);
    assert!(
        still.frames.is_empty(),
        "the unsupported half is not approximated"
    );
}

/// §5 + §8: the card's length reaches the form ([`produce_cards::offer_seconds`]) and the encode (`card`).
#[test]
fn sec_06_effects_5_cards_svg_inserts_s15_the_length_reaches_the_form_and_the_encode() {
    let timed_doc = canvas(
        "<text x=\"100\" y=\"200\" opacity=\"0\">Hi<animate attributeName=\"opacity\" values=\"0;1\"\
         keyTimes=\"0;1\" dur=\"2s\" fill=\"freeze\"/></text>",
    );
    let endless_doc = canvas(
        "<text x=\"100\" y=\"200\" opacity=\"0\">Spin<animate attributeName=\"opacity\" values=\"0;1\"\
         keyTimes=\"0;1\" dur=\"2s\" repeatCount=\"indefinite\"/></text>",
    );
    let still_doc = canvas("<text x=\"100\" y=\"200\">A still</text>");

    let timed = card_file("len-timed", "timed.svg", &timed_doc);
    let endless = card_file("len-endless", "endless.svg", &endless_doc);
    let still = card_file("len-still", "still.svg", &still_doc);

    // None for a still or an endless card, where the caller falls back to P.policy.insertDefaultSeconds.
    assert_eq!(
        produce_cards::offer_seconds(&timed.to_string_lossy()),
        Some(2.0)
    );
    assert_eq!(
        produce_cards::offer_seconds(&endless.to_string_lossy()),
        None
    );
    assert_eq!(produce_cards::offer_seconds(&still.to_string_lossy()), None);
    assert_eq!(
        cut_insert::default_length(produce_cards::offer_seconds(&endless.to_string_lossy())),
        4.0,
        "an endlessly repeating card takes the default insert length"
    );

    let endless_card = produce_cards::arrive("assets/endless.svg", &endless_doc);
    assert_eq!(endless_card.length, None);
    // An endless card is drawn as one static picture the encode loops for its slot (§8).
    assert!(
        !endless_card.baked(),
        "no strip, one looped picture: {:?}",
        endless_card.logs
    );
    assert_eq!(endless_card.still.as_deref(), Some("endless-filled.svg"));
    let staged = stage_for(&endless, &endless_doc);
    assert!(staged.loops, "{staged:?}");
    assert_eq!(staged.inputs[0].0, "svg");
    let argv = encode(&staged, true);
    assert!(
        argv.contains(&"-stream_loop".to_string()) && argv.contains(&"-1".to_string()),
        "{argv:?}"
    );
    // A looped still keeps its own rate (`-loop 1 -framerate 30`); the bake fps belongs to a baked strip.
    assert!(
        argv.iter().any(|a| a == "-loop"),
        "a single picture is still looped as a still: {argv:?}"
    );

    let timed_staged = stage_for(&timed, &timed_doc);
    assert!(!timed_staged.loops, "{timed_staged:?}");
    let timed_argv = encode(&timed_staged, false);
    assert!(
        !timed_argv.contains(&"-stream_loop".to_string()),
        "{timed_argv:?}"
    );

    let still_staged = stage_for(&still, &still_doc);
    assert_eq!(still_staged.inputs[0].0, "svg");
    assert_eq!(
        still_staged.files[0]
            .0
            .file_name()
            .unwrap()
            .to_string_lossy(),
        "still-filled.svg"
    );
    assert!(!still_staged.files[0].1.contains("{{"));
    let still_argv = encode(&still_staged, false);
    assert!(
        still_argv.iter().any(|a| a == "-loop"),
        "a still is looped as it always was: {still_argv:?}"
    );
}

/// Stages one card the way `produce_exec::plan` does.
fn stage_for(path: &Path, _doc: &str) -> produce_cards::Staged {
    let clip = render::Clip {
        no: 1,
        seg_s: 0.0,
        on_screen: 4.0,
        rate: 1.0,
        frame: (1920, 1080),
        src: (1920, 1080),
        source: path.to_string_lossy().to_string(),
        scratch: temp_root("scratch"),
        ..Default::default()
    };
    produce_cards::stage(&clip, Some(&path.to_string_lossy())).expect("an SVG card stages")
}

fn encode(staged: &produce_cards::Staged, loops: bool) -> Vec<String> {
    let clip = render::Clip {
        no: 1,
        on_screen: 4.0,
        rate: 1.0,
        frame: (1920, 1080),
        ..Default::default()
    };
    let settings: Produce = Default::default();
    let inputs: Vec<(&str, Option<&str>)> = staged
        .inputs
        .iter()
        .map(|(kind, path)| (kind.as_str(), Some(path.as_str())))
        .collect();
    render::encode_command_with(
        &clip,
        &settings,
        &inputs,
        None,
        Path::new("out.mp4"),
        loops,
        clip.seg_s,
    )
}

/// The plan logs a card's §8 note and writes its frames before building the command that reads them.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s15b_the_plan_stages_the_card_before_it_encodes_it() {
    let doc = canvas(
        "<text x=\"100\" y=\"200\" opacity=\"0\">Board<animate attributeName=\"opacity\" values=\"0;1\"\
         keyTimes=\"0;1\" dur=\"2s\" fill=\"freeze\"/></text>",
    );
    let root = temp_root("plan");
    let project = root.join("demo.naivepost");
    std::fs::create_dir_all(&project).unwrap();
    let tree = Tree::new(&project).unwrap();
    let card_path = root.join("board.svg");
    std::fs::write(&card_path, &doc).unwrap();

    let cut = naivepost::cut::Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 0.0,
            dur: 4.0,
            cam: 0,
            ins: card_path.to_string_lossy().to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    // Named `fn`s: `Materials` holds `&dyn Fn` over a higher-ranked lifetime, which only an item signature infers.
    fn always_exists(_: &str) -> bool {
        true
    }
    fn no_wav(_: &naivepost::narration::Entry) -> Option<PathBuf> {
        None
    }
    fn no_words(_: &render::Clip) -> Vec<naivepost::produce_subtitles::Word> {
        Vec::new()
    }
    fn fx_none(_seg: &Seg) -> Vec<naivepost::cut::Fx> {
        Vec::new()
    }
    let exists: &dyn Fn(&str) -> bool = &always_exists;
    let wav_of: &dyn Fn(&naivepost::narration::Entry) -> Option<PathBuf> = &no_wav;
    let words: &dyn Fn(&render::Clip) -> Vec<naivepost::produce_subtitles::Word> = &no_words;
    let fx_for: &dyn Fn(&Seg) -> Vec<naivepost::cut::Fx> = &fx_none;
    fn sources_none() -> Vec<naivepost::project::Source> {
        Vec::new()
    }
    let sources: &dyn Fn() -> Vec<naivepost::project::Source> = &sources_none;
    fn translate_pass(
        _text: &str,
        numbers: &[usize],
    ) -> Result<std::collections::BTreeMap<usize, String>, String> {
        Ok(numbers.iter().map(|n| (*n, format!("t {n}"))).collect())
    }
    let translate: &produce_translate::Ask = &translate_pass;
    let source_file =
        |clip: &render::Clip| Some((card_path.to_string_lossy().to_string(), clip.seg_s));
    let mats = exec::Materials {
        exists: &exists,
        fx_for: &fx_for,
        src_shape: (1920, 1080),
        wav_of: &wav_of,
        source_file: &source_file,
        on_recording: true,
        footage_left: &naivepost::produce_render::unknown_footage,
        filmed_runs: &[],
        base_of: &|_seg| String::new(),
        wav_seconds: &|_entry| None,
        cues: exec::Cues::default(),
        sources: &sources,
        words: &words,
        translate,
        probe: &|_file| None,
    };
    let run = exec_run(&cut, &tree);
    let plan = exec::plan(&run, &tree, &mats);

    assert!(
        plan.plan_logs.iter().any(|line| line == cards::FILLED_IN),
        "{:?}",
        plan.plan_logs
    );
    let frames = tree.clips_dir().join("board.frames");
    let written: Vec<&(std::path::PathBuf, String)> = plan
        .scratch_files
        .iter()
        .filter(|(path, _)| path.starts_with(&frames))
        .collect();
    assert_eq!(
        written.len(),
        cards::bake_times(2.0).len() + 1,
        "one static SVG per frame in {}",
        frames.display()
    );
    let first = &written
        .iter()
        .find(|(path, _)| path.ends_with("f00000.svg"))
        .expect("the first frame")
        .1;
    assert!(
        !first.contains("<animate"),
        "a written frame is a finished picture: {first}"
    );
    assert!(
        plan.encodes[0]
            .command
            .argv
            .iter()
            .any(|a| a.ends_with("f%05d.svg")),
        "{:?}",
        plan.encodes[0].command.argv
    );
    let argv = &plan.encodes[0].command.argv;
    let rate = argv
        .iter()
        .position(|a| a == "-framerate")
        .expect("the strip carries its rate");
    assert_eq!(argv[rate + 1], produce_cards::bake_fps_arg(), "{argv:?}");
    assert_eq!(argv[rate + 1], "25", "P.card.bakeFps: {argv:?}");
    // §5 frame-exact: the length goes on the output after every input; before `-i` it would trim the filters' source.
    let limit = argv
        .iter()
        .position(|a| a == "-frames:v")
        .expect("the insert is trimmed to its slot");
    let clip = &plan.clips[0];
    assert_eq!(argv[limit + 1], clip.frames.to_string(), "{argv:?}");
    assert!(
        (clip.frames as f64 / clip.fps - 4.0).abs() <= 0.5 / clip.fps,
        "{} frames at {}",
        clip.frames,
        clip.fps
    );
    assert!(
        limit > argv.iter().position(|a| a.ends_with("f%05d.svg")).unwrap(),
        "the limit follows the input it trims: {argv:?}"
    );
}

/// §8's loop, encode half: `-stream_loop -1` and the `-t` that makes it safe are decided in [`exec::plan`].
#[test]
fn sec_06_effects_5_cards_svg_inserts_s15c_the_run_loops_a_card_with_no_own_length() {
    let doc = canvas(
        "<text x=\"100\" y=\"200\" opacity=\"0\">Spin<animate attributeName=\"opacity\" values=\"0;1\"\
         keyTimes=\"0;1\" dur=\"2s\" repeatCount=\"indefinite\"/></text>",
    );
    let root = temp_root("plan-loop");
    let project = root.join("demo.naivepost");
    std::fs::create_dir_all(&project).unwrap();
    let tree = Tree::new(&project).unwrap();
    let card_path = root.join("spin.svg");
    std::fs::write(&card_path, &doc).unwrap();
    assert_eq!(
        produce_cards::offer_seconds(&card_path.to_string_lossy()),
        None
    );
    let seconds =
        cut_insert::default_length(produce_cards::offer_seconds(&card_path.to_string_lossy()));
    assert_eq!(seconds, cut_insert::DEFAULT_SECONDS);

    let cut = naivepost::cut::Cut {
        segs: vec![Seg {
            s: 0.0,
            e: 0.0,
            dur: seconds,
            cam: 0,
            ins: card_path.to_string_lossy().to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    fn always_exists(_: &str) -> bool {
        true
    }
    fn no_wav(_: &naivepost::narration::Entry) -> Option<PathBuf> {
        None
    }
    fn no_words(_: &render::Clip) -> Vec<naivepost::produce_subtitles::Word> {
        Vec::new()
    }
    fn fx_none(_seg: &Seg) -> Vec<naivepost::cut::Fx> {
        Vec::new()
    }
    let exists: &dyn Fn(&str) -> bool = &always_exists;
    let wav_of: &dyn Fn(&naivepost::narration::Entry) -> Option<PathBuf> = &no_wav;
    let words: &dyn Fn(&render::Clip) -> Vec<naivepost::produce_subtitles::Word> = &no_words;
    let fx_for: &dyn Fn(&Seg) -> Vec<naivepost::cut::Fx> = &fx_none;
    fn sources_none() -> Vec<naivepost::project::Source> {
        Vec::new()
    }
    let sources: &dyn Fn() -> Vec<naivepost::project::Source> = &sources_none;
    fn translate_pass(
        _text: &str,
        numbers: &[usize],
    ) -> Result<std::collections::BTreeMap<usize, String>, String> {
        Ok(numbers.iter().map(|n| (*n, format!("t {n}"))).collect())
    }
    let translate: &produce_translate::Ask = &translate_pass;
    let source_file =
        |clip: &render::Clip| Some((card_path.to_string_lossy().to_string(), clip.seg_s));
    let mats = exec::Materials {
        exists: &exists,
        fx_for: &fx_for,
        src_shape: (1920, 1080),
        wav_of: &wav_of,
        source_file: &source_file,
        on_recording: true,
        footage_left: &naivepost::produce_render::unknown_footage,
        filmed_runs: &[],
        base_of: &|_seg| String::new(),
        wav_seconds: &|_entry| None,
        cues: exec::Cues::default(),
        sources: &sources,
        words: &words,
        translate,
        probe: &|_file| None,
    };
    let plan = exec::plan(&exec_run(&cut, &tree), &tree, &mats);

    assert!(
        plan.plan_logs.iter().any(|line| line == cards::FILLED_IN),
        "{:?}",
        plan.plan_logs
    );
    let argv = &plan.encodes[0].command.argv;
    let loops = argv
        .iter()
        .position(|a| a == "-loop" || a == "-stream_loop")
        .expect("an endless card loops");
    assert!(
        argv[loops + 1] == "1" || argv[loops + 1] == "-1",
        "{argv:?}"
    );
    // Looping is only safe because the output's frame limit trims it to the cut's seconds.
    let limit = argv
        .iter()
        .position(|a| a == "-frames:v")
        .expect("the loop is trimmed to the slot");
    let clip = &plan.clips[0];
    assert_eq!(argv[limit + 1], clip.frames.to_string(), "{argv:?}");
    assert!(
        (clip.frames as f64 / clip.fps - seconds).abs() <= 0.5 / clip.fps,
        "{} frames at {}",
        clip.frames,
        clip.fps
    );
}

fn exec_run(cut: &naivepost::cut::Cut, tree: &Tree) -> naivepost::produce_flow::Run {
    crate::common::produce_run(
        Some(cut.clone()),
        tree,
        Vec::new(),
        Produce::default(),
        &naivepost::project::Project::default(),
        None,
        "1".to_string(),
    )
}

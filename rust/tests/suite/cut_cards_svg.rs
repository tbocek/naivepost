//! §06-effects#5-cards-svg-inserts against [`naivepost::cut_cards`], its prose read as S1..S7. Nothing renders a
//! frame; lerped values are compared with a tolerance.

use naivepost::cut_cards as cards;
use naivepost::cut_insert;

/// S1: `?key=value&…`, escaping % & = ? only; the order is the card's own, so a form must not sort the pairs.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s1_a_path_carries_its_arguments_in_order() {
    let path = cards::split_path("project:assets/tier.svg?S=Dust II&A=Ace");
    assert_eq!(path.file, "project:assets/tier.svg");
    assert_eq!(
        path.args,
        vec![
            ("S".to_string(), "Dust II".to_string()),
            ("A".to_string(), "Ace".to_string())
        ]
    );

    // A key with no `=` is an argument with nothing in it — the card's fallback says what it means.
    let bare = cards::split_path("card.svg?keep");
    assert_eq!(bare.args, vec![("keep".to_string(), String::new())]);

    assert_eq!(cards::esc("100% & = ?"), "100%25 %26 %3D %3F");
    assert_eq!(cards::unesc("100%25 %26 %3D %3F"), "100% & = ?");
    assert_eq!(cards::esc("a,b: c/d"), "a,b: c/d");

    // A value holding all four survives a write and a read.
    let tricky = cards::Path {
        file: "project:assets/badge.svg".into(),
        args: vec![("title".into(), "100% & ? = done".into())],
    };
    let written = cards::join_path(&tricky);
    assert_eq!(cards::split_path(&written), tricky, "{written}");
}

/// S2: `<!-- Input: key[flags] | Label | hint -->` fields come in declaration order.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s2_a_document_declares_its_inputs() {
    let doc = "<svg>\
        <!-- Input: title | Title | big and short -->\
        <!-- Input: logo[logo] | Logo -->\
        <!-- Input: board[keep,logo] | Board -->\
        <!-- Input: note[nonsense] -->\
        </svg>";
    let found = naivepost::cut_insert::card_fields(doc.as_bytes());
    assert_eq!(found.len(), 4);

    assert_eq!(found[0].key, "title");
    assert_eq!(found[0].label, "Title");
    assert_eq!(found[0].hint, "big and short");
    assert!(!found[0].keep && !found[0].logo);

    assert_eq!(found[1].key, "logo");
    assert!(found[1].logo, "the flag is what makes it a file chooser");
    assert_eq!(found[1].hint, "", "a declaration may stop after the label");

    assert!(found[2].keep && found[2].logo, "both flags combine");

    // An unknown flag is ignored rather than fatal: a card written for a newer build still fills in.
    assert_eq!(found[3].key, "note");
    assert!(!found[3].keep && !found[3].logo);
    assert_eq!(
        found[3].label, "note",
        "with no label of its own the key is the label"
    );

    let names: Vec<&str> = found.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(names, ["title", "logo", "board", "note"]);
}

/// S3: `{{name}}` / `{{name|fallback}}` holes are filled outside comments only, so a card's own notes survive.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s3_holes_are_filled_or_left_outside_comments() {
    let doc = "<svg><!-- {{hidden}} --><text>{{title}}</text><text>{{name|Anonymous}}</text></svg>";

    let names: Vec<String> = cards::holes(doc).into_iter().map(|h| h.name).collect();
    assert_eq!(names, ["title", "name"], "the comment is documentation");

    let scope = [("title".to_string(), "Dust II".to_string())];
    let filled = cards::fill(doc, &scope);
    assert!(filled.contains(">Dust II<"), "{filled}");
    assert!(
        filled.contains(">Anonymous<"),
        "the fallback speaks when the scope is silent"
    );
    assert!(filled.contains("<!-- {{hidden}} -->"), "{filled}");

    // A hole with neither answer writes nothing, never its own name.
    let bare = cards::fill("<text>{{caption}}</text>", &[]);
    assert_eq!(bare, "<text></text>");

    // A value with an ampersand is text, not markup — escaped on the way in so the file still parses.
    let escaped = cards::fill(
        "<text>{{title}}</text>",
        &[("title".to_string(), "Tom & Jerry <3".into())],
    );
    assert!(escaped.contains("Tom &amp; Jerry &lt;3"), "{escaped}");
    assert!(!escaped.contains("{{"));
}

/// S4: a shipped card holds 2.2 s still at the end, and an arrival is hidden until it lands.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s4_a_shipped_card_ends_still() {
    let badge = naivepost::produce_cards::arrive("assets/s.svg", &cards::badge_svg("S", "top"));
    assert_eq!(badge.length, Some(1.0 + 2.2));

    let board =
        naivepost::produce_cards::arrive("assets/tier.svg?new=Rust,Go", &cards::tier_svg(&[], &[]));
    assert_eq!(board.length, Some(2.0 + 0.5 + 2.2), "Go lands at 2.5 s");
    let first = &board.frames[0].1;
    let last = &board.frames.last().expect("a baked board").1;
    let root = |frame: &str| frame[..frame.find('>').unwrap()].to_string();
    assert!(!root(first).contains("opacity"), "{first}");
    assert!(first.contains("opacity=\"0\">Rust<"), "{first}");
    assert!(last.contains("opacity=\"1\">Rust<"), "{last}");
    assert!(last.contains("opacity=\"1\">Go<"), "{last}");
}

/// S5: the seeds go into assets/ on first use, never overwriting, badges first (the board embeds them).
#[test]
fn sec_06_effects_5_cards_svg_inserts_s5_the_seeds_are_badges_then_the_board_then_the_guide() {
    let seeds = cards::seeds();
    let names: Vec<&str> = seeds.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        [
            "s.svg",
            "a.svg",
            "b.svg",
            "c.svg",
            "d.svg",
            "f.svg",
            "tier.svg",
            cut_insert::CARD_GUIDE_FILE
        ]
    );
    let mut sorted = names.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), names.len(), "no file is written twice");
    assert_eq!(names[7], cut_insert::CARD_GUIDE_FILE);
    assert!(!seeds[7].1.is_empty(), "the guide has to say something");

    // "Never overwriting" is the existing writer's rule, proved through it.
    let dir = std::env::temp_dir().join(format!("naivepost-cards-{}", std::process::id()));
    let theirs = "mine, not the seed\n";
    std::fs::create_dir_all(&dir).expect("a temp folder");
    std::fs::write(dir.join("s.svg"), theirs).expect("a file to keep");

    let first = cut_insert::seed_cards(&dir, &seeds);
    assert_eq!(
        first.len(),
        seeds.len() - 1,
        "the badge already there is not written: {first:?}"
    );
    assert!(!first.contains(&"s.svg".to_string()));

    let second = cut_insert::seed_cards(&dir, &seeds);
    assert!(
        second.is_empty(),
        "a second open writes nothing: {second:?}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("s.svg")).expect("read it back"),
        theirs,
        "a card someone restyled stays theirs"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// S7: the bake reads SMIL (animate/set/animateTransform; values/keyTimes; repeat; freeze; additive) and a CSS subset.
#[test]
fn sec_06_effects_5_cards_svg_inserts_s7_the_bake_reads_smil_and_css() {
    let anim = cards::parse_anim(
        "<animate attributeName=\"x\" values=\"0;10\" keyTimes=\"0;1\" dur=\"2s\" begin=\"1s\"/>",
    )
    .expect("an animate tag is an animation");

    assert_eq!(cards::value_at(&anim, 0.5), None);
    let half = cards::value_at(&anim, 2.0).expect("inside the run");
    assert!((half.parse::<f64>().unwrap() - 5.0).abs() < 1e-6, "{half}");
    // Past the end with no `fill="freeze"`, the file's own value returns.
    assert_eq!(cards::value_at(&anim, 3.5), None);

    let held = cards::parse_anim(
        "<animate attributeName=\"x\" values=\"0;10\" keyTimes=\"0;1\" dur=\"2s\" fill=\"freeze\"/>",
    )
    .expect("an animate tag");
    assert_eq!(cards::value_at(&held, 4.0).as_deref(), Some("10"));

    // A repeat wraps the clock.
    let twice = cards::parse_anim(
        "<animate attributeName=\"x\" values=\"0;10\" keyTimes=\"0;1\" dur=\"2s\" repeatCount=\"2\"/>",
    )
    .expect("an animate tag");
    let wrapped = cards::value_at(&twice, 2.5).expect("the second run");
    assert!(
        (wrapped.parse::<f64>().unwrap() - 2.5).abs() < 1e-6,
        "{wrapped}"
    );
    assert_eq!(cards::value_at(&twice, 4.5), None);

    let forever = cards::parse_anim(
        "<animate attributeName=\"x\" values=\"0;10\" keyTimes=\"0;1\" dur=\"2s\" repeatCount=\"indefinite\"/>",
    )
    .expect("an animate tag");
    assert!(cards::value_at(&forever, 1000.0).is_some());

    // `additive="sum"` is carried: SMIL composes transforms by adding.
    let sum = cards::parse_anim(
        "<animateTransform attributeName=\"transform\" type=\"translate\" values=\"0;10\" keyTimes=\"0;1\" dur=\"2s\" additive=\"sum\"/>",
    )
    .expect("a transform animates too");
    assert!(sum.additive && sum.attr == "transform");

    // `set` holds from its begin, and with no `dur` and no freeze, nothing past it.
    let set = cards::parse_anim("<set attributeName=\"visibility\" to=\"visible\" begin=\"1s\"/>")
        .expect("a set is an animation");
    assert_eq!(set.values, vec!["visible".to_string()]);
    assert_eq!(cards::value_at(&set, 2.0), Some("visible".to_string()));
    assert_eq!(cards::value_at(&set, 0.5), None, "before it begins");

    assert!(cards::parse_anim("<rect width=\"10\" height=\"10\"/>").is_none());

    assert_eq!(cards::parse_value("12"), Some(cards::Value::Number(12.0)));
    assert_eq!(
        cards::parse_value("48px"),
        Some(cards::Value::Length(48.0, "px".into()))
    );
    assert_eq!(
        cards::parse_value("50%"),
        Some(cards::Value::Length(50.0, "%".into()))
    );
    assert_eq!(
        cards::parse_value("#0a0a0a"),
        Some(cards::Value::Colour([10, 10, 10]))
    );
    // A three-digit hex is the same colour doubled.
    assert_eq!(
        cards::parse_value("#fff"),
        Some(cards::Value::Colour([255, 255, 255]))
    );
    assert_eq!(cards::parse_value("translate(4)"), None);

    let ok = "opacity: 0; transform: translateX(4px); fill: #fff; animation: 2s ease-in 0.5s 1 forwards fade";
    assert!(cards::css_supported(ok), "{ok}");
    assert_eq!(cards::css_declares("opacity: 0; fill: red").len(), 2);
    // Outside the subset the bake refuses rather than approximating the file someone opened.
    assert!(!cards::css_supported("stroke-width: 3"));
    assert!(!cards::css_supported("filter: blur(2px)"));

    assert!(cards::selector_simple("rect"));
    assert!(cards::selector_simple(".row"));
    assert!(cards::selector_simple("#board, .row"));
    assert!(!cards::selector_simple(".a > .b"));
    assert!(!cards::selector_simple(".a .b"));
    assert!(!cards::selector_simple(".a:hover"));

    for name in ["linear", "ease", "ease-in", "ease-out", "ease-in-out"] {
        let (x1, y1, x2, y2) = cards::easing(name).expect("a standard easing");
        assert!(
            (0.0..=1.0).contains(&x1) && (0.0..=1.0).contains(&x2),
            "{name}"
        );
        assert!(
            (0.0..=1.0).contains(&y1) && (0.0..=1.0).contains(&y2),
            "{name}"
        );
    }
    assert_eq!(cards::easing("steps(4)"), None);
}

/// S7 (`to frames at the render fps (default 25). Card length = last moving moment, offered as the insert's length`).
#[test]
fn sec_06_effects_5_cards_svg_inserts_s8_the_card_is_as_long_as_it_moves() {
    assert_eq!(cards::BAKE_FPS, 25.0); // card.bakeFps
    assert_eq!(
        cards::bake_times(2.0),
        cut_insert::frame_times(2.0, 25.0),
        "{}",
        cards::bake_times(2.0).len()
    );
    assert!(cards::bake_times(0.0).is_empty());

    let anim = |begin: f64, dur: f64, repeat: f64| cards::Anim {
        attr: "opacity".into(),
        values: vec!["0".into(), "1".into()],
        key_times: vec![0.0, 1.0],
        begin,
        dur,
        repeat,
        freeze: true,
        additive: false,
    };

    // The LAST moving moment, not the sum: two animations that overlap end once, and the later one decides.
    assert_eq!(
        cards::card_length(&[anim(0.0, 2.0, 1.0), anim(1.0, 4.0, 1.0)]),
        Some(5.0)
    );
    // A repeat runs the clock out: begin + dur × repeat.
    assert_eq!(cards::card_length(&[anim(0.5, 2.0, 2.0)]), Some(4.5));

    // Repeating forever has no own length, so the insert takes the default.
    let endless = cards::card_length(&[anim(0.0, 2.0, f64::INFINITY)]);
    assert_eq!(endless, None);
    assert!(endless.is_none());
    assert_eq!(cut_insert::DEFAULT_SECONDS, 4.0);

    assert_eq!(cards::card_length(&[]), None);
}

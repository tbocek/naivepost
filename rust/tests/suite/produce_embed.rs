//! §08-produce F5.5 The `<video>` tag — the four lines a page needs, its poster, which `.vtt` files become
//! `<track>`s in what order, and the two notes the log owes a person who opened the folder in a browser.

use std::path::Path;

use crate::common;
use naivepost::produce_embed as embed;
use naivepost::project::{Codec, Container};
use naivepost::roles::Language;

fn track(code: &str, name: &str, file: &str) -> embed::Track {
    embed::Track {
        code: code.to_string(),
        name: name.to_string(),
        file: file.to_string(),
    }
}

fn language(code: &str, name: &str) -> Language {
    Language {
        code: code.to_string(),
        tag: code.to_uppercase(),
        name: name.to_string(),
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| name.to_string()).collect()
}

/// The own-language sidecar: §A's fixed stem with no code, spelled from `produce_render::final_srt_name`.
fn own_vtt() -> String {
    naivepost::produce_render::final_srt_name().replace(".srt", ".vtt")
}

fn own_file() -> &'static str {
    // §A's `final` with the vtt extension; an assert checks it against the module that owns the name.
    "final.vtt"
}

#[test]
fn f5_5_s1_the_tag_is_the_one_you_paste_in() {
    // §F5.5's body, character for character: a bare video tag, one `<track>` per language indented two spaces.
    let tracks = [
        track("en", "English", "final.vtt"),
        track("de", "German", "final.de.vtt"),
    ];
    assert_eq!(
        embed::tag("final.mp4", Some("final.jpg"), &tracks),
        "<video poster=\"final.jpg\" controls src=\"final.mp4\" preload=\"none\">\n  \
         <track src=\"final.vtt\" srclang=\"en\" default>\n  \
         <track src=\"final.de.vtt\" srclang=\"de\">\n</video>\n"
    );

    let body = embed::tag("final.mp4", Some("final.jpg"), &tracks);
    for attribute in ["poster=", "controls", "src=", "preload=\"none\""] {
        assert!(
            body.contains(attribute),
            "{attribute} missing from:\n{body}"
        );
    }
    assert!(
        !body.contains("autoplay") && !body.contains("loop"),
        "a page's own choices: {body}"
    );

    // *Bare*: a track carries src, srclang and default; a browser labels it from srclang, so no label= or kind=.
    assert!(!body.contains("label="), "{body}");
    assert!(!body.contains("kind="), "{body}");
    assert!(
        !body.contains("/>"),
        "the spec's tracks are not self-closed: {body}"
    );
}

#[test]
fn f5_5_s2_only_the_first_track_is_default() {
    let three = [
        track("en", "English", "final.vtt"),
        track("de", "German", "final.de.vtt"),
        track("sv", "Swedish", "final.sv.vtt"),
    ];
    let body = embed::tag("final.mp4", Some("final.jpg"), &three);
    // Two defaults draw two caption sets over each other in some players: exactly one, the leading own language.
    assert_eq!(body.matches(" default>").count(), 1, "{body}");
    assert!(
        body.contains("<track src=\"final.vtt\" srclang=\"en\" default>"),
        "{body}"
    );
    assert!(
        body.contains("<track src=\"final.sv.vtt\" srclang=\"sv\">\n</video>"),
        "{body}"
    );

    let one = embed::tag("final.mp4", None, &[track("en", "English", "final.vtt")]);
    assert_eq!(one.matches("<track").count(), 1);
    assert!(one.contains("default>"), "{one}");
    let none = embed::tag("final.webm", Some("final.jpg"), &[]);
    assert!(!none.contains("<track"), "{none}");
    assert_eq!(
        none,
        "<video poster=\"final.jpg\" controls src=\"final.webm\" preload=\"none\">\n</video>\n"
    );
}

#[test]
fn f5_5_s3_the_poster_is_optional_and_named_by_base_name() {
    // No poster is legal (the thumbnail may not be drawn yet): no `poster=` rather than a broken image request.
    let body = embed::tag("final.mp4", None, &[]);
    assert_eq!(
        body,
        "<video controls src=\"final.mp4\" preload=\"none\">\n</video>\n"
    );
    assert!(!body.contains("poster"), "{body}");

    // The tag lives beside the video, so every name in it is a base name.
    let tracks = [track("en", "English", "final.vtt")];
    let body = embed::tag("final.mp4", Some("final.jpg"), &tracks);
    let named: Vec<&str> = body
        .lines()
        .filter(|line| line.contains("<track") || line.contains("<video"))
        .collect();
    assert_eq!(named.len(), 2, "one video line and one track: {body}");
    for line in named {
        assert!(
            !line.contains("produce/"),
            "a path would pin the folder: {line}"
        );
        assert!(!line.contains('/'), "{line}");
    }

    let (root, tree) = common::tree_in("s3");
    let (video, poster, html) = embed::paths(&tree, Container::Mp4);
    assert_eq!(video, tree.final_video("mp4"));
    assert_eq!(poster, tree.final_jpg());
    assert_eq!(html, tree.final_html());
    assert_eq!(poster.file_name().unwrap(), "final.jpg");
    assert_eq!(html.file_name().unwrap(), "final.html");
    assert_eq!(
        poster.parent(),
        video.parent(),
        "the poster sits beside the video"
    );
    assert_eq!(html.parent(), video.parent(), "and so does the tag");

    let (webm, _, _) = embed::paths(&tree, Container::Webm);
    assert_eq!(webm, tree.final_video("webm"));
    assert_eq!(webm.file_name().unwrap(), "final.webm");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f5_5_s4_tracks_come_from_the_files_on_disk() {
    let known = [
        language("en", "English"),
        language("de", "German"),
        language("sv", "Swedish"),
    ];
    let found = embed::tracks(
        &names(&[
            "final.de.vtt",
            "final.sv.vtt",
            own_file(),
            // An .srt is the desktop player's file: a <track> would fetch it and fail to parse it.
            "final.srt",
            "final.de.srt",
            // Another video's sidecar, sitting in the same folder.
            "other.vtt",
            "notes.txt",
        ]),
        "en",
        &known,
    );
    let codes: Vec<(&str, &str, &str)> = found
        .iter()
        .map(|track| {
            (
                track.code.as_str(),
                track.name.as_str(),
                track.file.as_str(),
            )
        })
        .collect();

    // Own language first, named by the session; translations after, by name (the menu shows names).
    assert_eq!(
        codes,
        vec![
            ("en", "English", "final.vtt"),
            ("de", "German", "final.de.vtt"),
            ("sv", "Swedish", "final.sv.vtt"),
        ]
    );

    // An unknown code still gets a track, labelled with itself, including the session's own language.
    let bare = [language("de", "German"), language("sv", "Swedish")];
    let odd = embed::tracks(&names(&[own_file(), "final.pl.vtt"]), "en", &bare);
    assert_eq!(odd[1].code, "pl");
    assert_eq!(odd[1].name, "pl", "a code is better than an empty label");

    assert!(embed::tracks(&[], "en", &known).is_empty());
    assert!(embed::tracks(&names(&["final.srt"]), "en", &known).is_empty());
    assert!(embed::tracks(&names(&["other.vtt"]), "en", &known).is_empty());

    // An unreadable folder lists empty, so a ▶ that skipped the encode still writes its tag.
    assert!(embed::list_vtt(Path::new("/no/such/produce")).is_empty());

    let (root, tree) = common::tree_in("s4");
    let html = tree.final_html();
    let dir = html.parent().unwrap();
    std::fs::create_dir_all(dir).unwrap();
    assert_eq!(
        own_vtt(),
        own_file(),
        "the stem §A fixes is what this reads"
    );
    for name in [own_file(), "final.de.vtt", "final.sv.vtt", "final.srt"] {
        std::fs::write(dir.join(name), "WEBVTT\n\n").unwrap();
    }
    let listed = embed::list_vtt(dir);
    // The listing is alphabetical; `tracks` decides which language comes first.
    assert_eq!(listed, names(&["final.de.vtt", "final.sv.vtt", own_file()]));
    let on_disk = embed::tracks(&listed, "en", &known);
    assert_eq!(on_disk[0].file, own_file());
    assert_eq!(on_disk[0].code, "en");
    std::fs::create_dir(dir.join("final.fr.vtt")).unwrap();
    assert!(!embed::list_vtt(dir).contains(&"final.fr.vtt".to_string()));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f5_5_s5_the_poster_is_the_thumbnail_as_a_jpeg() {
    // §F5.5's "JPEG 90" is met by ffmpeg's ladder rung; this app carries no JPEG encoder (tool:ffmpeg.encode).
    assert_eq!(embed::POSTER_QSCALE, "2");

    let argv = embed::poster_command(
        Path::new("/p/produce/publish/thumbnail.png"),
        Path::new("/p/produce/final.jpg"),
    );
    assert_eq!(
        argv[0], "ffmpeg",
        "the encoder is ffmpeg, invoked as an argv list"
    );
    // An argv list, never one string for a shell to re-split.
    assert!(
        argv.iter().all(|part| !part.contains(' ')),
        "one argument per part: {argv:?}"
    );
    assert!(!argv.join("").contains(";"), "{argv:?}");
    let at = |flag: &str| argv.iter().position(|a| a == flag).unwrap();
    assert_eq!(argv[at("-i") + 1], "/p/produce/publish/thumbnail.png");
    assert_eq!(argv[at("-q:v") + 1], embed::POSTER_QSCALE);
    assert_eq!(*argv.last().unwrap(), "/p/produce/final.jpg".to_string());

    let (root, tree) = common::tree_in("s5");
    let (video, poster, _) = embed::paths(&tree, Container::Mp4);
    let argv = embed::poster_command(&tree.thumbnail_png(), &poster);
    assert!(argv.contains(&tree.thumbnail_png().display().to_string()));
    assert!(argv.contains(&poster.display().to_string()));
    assert_eq!(poster.with_extension("mp4"), video);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn f5_5_s6_the_notes_the_log_has_to_make() {
    // mp4 + h264 and webm + vp9 say nothing: a note that fires on the good case stops being read.
    assert!(embed::web_unplayable(Container::Mp4, Codec::H264).is_none());
    assert!(embed::web_unplayable(Container::Webm, Codec::Vp9).is_none());

    let mkv =
        embed::web_unplayable(Container::Mkv, Codec::H264).expect("an mkv is offered to a page");
    assert!(mkv.contains("Matroska"), "{mkv}");
    assert!(
        mkv.contains("mp4") && mkv.contains("webm"),
        "it names what to render instead: {mkv}"
    );

    let h265 =
        embed::web_unplayable(Container::Mp4, Codec::H265).expect("h265 is offered to a page");
    assert!(h265.contains("Firefox") && h265.contains("h264"), "{h265}");
    assert!(embed::web_unplayable(Container::Webm, Codec::H265).is_some());

    // Subtitles need http, not file://; said only when there is a track.
    let none: [embed::Track; 0] = [];
    assert_eq!(embed::note_http(&none), None);
    let note =
        embed::note_http(&[track("en", "English", "final.vtt")]).expect("a page needs this said");
    assert!(note.contains("http") && note.contains("file://"), "{note}");
    assert_eq!(note, embed::needs_http_log());

    assert_eq!(
        embed::wrote_tag_log("produce/final.html"),
        ">>> the <video> tag for it: produce/final.html"
    );
    assert!(
        embed::no_poster_log(embed::no_poster_reason()).contains("poster"),
        "the poster is what failed"
    );
    assert!(embed::unwritable_log("produce/final.html").contains("produce/final.html"));

    // The render's verdict is the run's: a failed tag never turns a good run bad, nor a bad one good (`true` = failed).
    assert!(
        !embed::render_verdict(false, false),
        "a good render is not a failure"
    );
    assert!(
        embed::render_verdict(true, false),
        "a failed render is a failed run"
    );
    assert!(
        !embed::render_verdict(false, true),
        "an unwritable tag is not a failed render"
    );
    assert!(
        embed::render_verdict(true, true),
        "nor does it rescue one that failed anyway"
    );
}

#[test]
fn f5_5_s7_escaping_and_paths() {
    // A raw quote in a filename would otherwise end its attribute and split the tag.
    let tracks = [track("e&n", "English", "a\"b.vtt")];
    let body = embed::tag("tom & jerry<mkv>.mp4", Some("q\"q.jpg"), &tracks);
    assert!(
        body.contains("src=\"tom &amp; jerry&lt;mkv&gt;.mp4\""),
        "{body}"
    );
    assert!(body.contains("poster=\"q&quot;q.jpg\""), "{body}");
    assert!(body.contains("src=\"a&quot;b.vtt\""), "{body}");
    assert!(body.contains("srclang=\"e&amp;n\""), "{body}");
    let first = body.lines().next().unwrap();
    assert_eq!(
        first.matches('"').count() % 2,
        0,
        "unbalanced quotes: {first}"
    );
    assert!(first.ends_with("preload=\"none\">"), "{first}");

    // write_tag creates produce/ (a first render has none) and writes the body verbatim.
    let (root, tree) = common::tree_in("s7");
    assert!(!tree.final_html().exists());
    let body = embed::tag("final.mp4", None, &[track("en", "English", "final.vtt")]);
    embed::write_tag(&tree, &body).unwrap();
    assert_eq!(std::fs::read_to_string(tree.final_html()).unwrap(), body);

    // Overwritten whole, not appended: the second ▶ describes a different video.
    let again = embed::tag("final.webm", None, &[]);
    embed::write_tag(&tree, &again).unwrap();
    assert_eq!(std::fs::read_to_string(tree.final_html()).unwrap(), again);

    // An unwritable path (a directory in the way) is an Err naming it, not a panic.
    std::fs::remove_file(tree.final_html()).unwrap();
    std::fs::create_dir(tree.final_html()).unwrap();
    let err = embed::write_tag(&tree, "x").expect_err("a folder cannot be overwritten by a file");
    assert!(err.contains("final.html"), "{err}");
    std::fs::remove_dir_all(&root).ok();
}

// F2.9 — the footage/sound fork is AIMABLE on the painted band, and a paste asks the SOURCE for its file
// second instead of guessing from the session clock.
//
// Two things the completion check found missing, both pinned here:
//
// * S1's scope came only from `cut_select::PLACEHOLDER_BANDS`, so no y on the real band ever answered
//   `Surface::WaveStrip` and ⧉ Copy could not be aimed at a recording's sound. `cut_tracks::bands_for` now
//   splits each camera row into picture + wave strip, so a press in the lower third answers `WaveStrip` and
//   `sound_scope` names THAT row's own camera (`cam<N>`), never a stand-in literal.
// * S2 passed the SESSION second straight through as a FILE second, so on any recording that does not
//   start at 0:00 a pasted span asked the tape for material from later than the person pointed at.
//   `cut_copy::file_seconds` converts through §B's `at(t)` now, shift included, clamped at the tape's head.
//
// Pure half needs no window; the geometry half builds one because `Geometry::of` reads the page's zoom.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::{self, Cut, Seg};
use naivepost::cut_copy::{self as cp, Hand};
use naivepost::cut_select::{Scope, Surface};
use naivepost::shell::Page;
use naivepost::timeline::Recording;
use naivepost::ui;
use naivepost::ui::cut_select_press::{self, Geometry};

use crate::common;
use common::{fixture_dir, settle};

static RAN_FILE_SECONDS: AtomicBool = AtomicBool::new(false);
static RAN_BAND_SCOPE: AtomicBool = AtomicBool::new(false);
static RAN_FORK: AtomicBool = AtomicBool::new(false);
static RAN_PIECES_NOT_STAND_IN: AtomicBool = AtomicBool::new(false);

/// §B's `at(t)`, asked of the hand: which second INSIDE the source do these seconds come from?
fn s2_the_paste_asks_the_source_for_the_file_second_under_it() {
    let filmed = vec![
        Recording {
            base: "cam0".to_string(),
            start: 0.0,
            end: 30.0,
        },
        Recording {
            base: "mic".to_string(),
            start: 30.0,
            end: 90.0,
        },
    ];
    let plain = Cut::default();
    // A recording that starts AFTER zero is the case that used to be wrong: session 40 on a tape that opened
    // at 0:30 is the tape's tenth second, not its fortieth.
    let mic = Hand {
        from: 40.0,
        length: 6.0,
        scope: Scope::Sound {
            recording: "mic".to_string(),
        },
    };
    assert_eq!(
        cp::file_seconds(&plain, &filmed, &mic),
        10.0,
        "session 40 on a tape starting at 30 is file 10"
    );
    // The hand correction rides along: a slid recording's material starts elsewhere (§B's `shift`).
    let slid = Cut {
        shift: [("mic".to_string(), 5.0)].into_iter().collect(),
        ..Default::default()
    };
    assert_eq!(
        cp::file_seconds(&slid, &filmed, &mic),
        15.0,
        "and +5 s of slide makes it file 15"
    );
    // Before the recording began there is nothing earlier on that lane: 0, not -10.
    let early = Hand {
        from: 20.0,
        length: 6.0,
        scope: Scope::Sound {
            recording: "mic".to_string(),
        },
    };
    assert_eq!(
        cp::file_seconds(&plain, &filmed, &early),
        0.0,
        "a span older than its tape clamps to its head"
    );
    // Footage has no single source, so the RUN holding the opening second is converted.
    let foot = Hand {
        from: 10.0,
        length: 6.0,
        scope: Scope::Footage { row: 0 },
    };
    assert_eq!(
        cp::file_seconds(&plain, &filmed, &foot),
        10.0,
        "cam0 opens at 0, so session 10 is file 10"
    );
    let late_foot = Hand {
        from: 40.0,
        length: 6.0,
        scope: Scope::Footage { row: 0 },
    };
    assert_eq!(
        cp::file_seconds(&plain, &filmed, &late_foot),
        10.0,
        "the run holding 40 is mic (starts 30)"
    );
    // Unknown recording / no tapes at all: 0, the honest "nothing to convert against".
    let ghost = Hand {
        from: 40.0,
        length: 6.0,
        scope: Scope::Sound {
            recording: "gone".to_string(),
        },
    };
    assert_eq!(
        cp::file_seconds(&plain, &filmed, &ghost),
        0.0,
        "a file that left the session has no offset"
    );
    assert_eq!(
        cp::file_seconds(&plain, &[], &foot),
        0.0,
        "no filmed runs, no conversion"
    );
    println!(
        "f2_9 file_seconds: mic@40=10 (+shift5=15), early=0, cam0@10=10, mic-run@40=10, ghost=0"
    );
    RAN_FILE_SECONDS.store(true, Ordering::SeqCst);
}

/// The band's own geometry decides the scope, and the two halves of a camera row answer differently. Then the
/// same scopes are shown to fork the way S2 says they must.
fn s1_a_picture_row_is_footage_and_a_wave_strip_names_that_rows_recording() {
    let app = adw::Application::builder()
        .application_id("org.gtk.naivepost.test.f29scope")
        .build();
    let done = std::cell::RefCell::new(None);
    let out = done.clone();
    app.connect_activate(move |app| {
        let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
        let window = ui::build_window(app, &model, "Prepare");
        window.present();
        ui::tab_button(&window, Page::Cut)
            .expect("the shell has a Cut tab")
            .emit_clicked();
        // Two cameras' worth of kept footage, so the band draws two rows and a wave strip under each.
        let seeded = Cut {
            segs: vec![
                Seg { s: 0.0, e: 30.0, cam: 0, ..Default::default() },
                Seg { s: 5.0, e: 25.0, cam: 1, ..Default::default() },
            ],
            ..Default::default()
        };
        ui::seed_review_cut( &seeded);
        ui::set_session_recordings(&[
            Recording { base: "cam0".to_string(), start: 0.0, end: 30.0 },
            Recording { base: "cam1".to_string(), start: 5.0, end: 25.0 },
        ]);
        settle();

        let geo = Geometry::of();
        assert!(geo.bands.wave_height > 0.0, "the painted band reserves a wave strip per row");
        let pitch = geo.bands.row_height + geo.bands.wave_height;
        let picture_y = geo.bands.first_picture + geo.bands.row_height / 2.0;
        let wave_y = geo.bands.first_picture + geo.bands.row_height + geo.bands.wave_height / 2.0;
        // Row 1's pair, to show the answer follows the ROW rather than being one global strip.
        let wave_y_row1 = wave_y + pitch;

        assert_eq!(geo.surface_at(picture_y), Surface::PictureRow(0), "the upper part is the picture row");
        assert_eq!(geo.surface_at(wave_y), Surface::WaveStrip, "the lower third is that row's wave strip");
        assert!(geo.names_ground(wave_y), "a wave-strip press is named ground, not blank gutter");
        assert_eq!(geo.surface_at(wave_y_row1), Surface::WaveStrip, "row 1 has one too");

        // The scope a drag from there gets, and the recording it names — off the ROW, never a placeholder.
        let cut_ = ui::window_preview::newest_review_cut();
        let sound = cut_select_press::sound_scope(&geo, Surface::WaveStrip, &cut_, wave_y);
        let expected = cut_select_press::camera_for_row(geo.row_count, 0).expect("row 0 has a camera");
        assert_eq!(sound.as_deref(), Some(expected.as_str()), "row 0's strip names row 0's camera");
        assert_ne!(expected.as_str(), "", "and it is a real name, not an empty stand-in");
        let sound_row1 = cut_select_press::sound_scope(&geo, Surface::WaveStrip, &cut_, wave_y_row1);
        assert_eq!(
            sound_row1.as_deref(),
            cut_select_press::camera_for_row(geo.row_count, 1).as_deref(),
            "row 1's strip names row 1's camera, so two rows give two different answers"
        );
        assert_ne!(sound, sound_row1, "two cameras, two sounds");
        println!("f2_9 scope: picture_y -> PictureRow(0) [footage]; wave_y -> WaveStrip [{sound:?}], row1 [{sound_row1:?}]");

        // And the fork itself: the same rule ⧉ Copy applies to whatever scope the band produced.
        let footage_band = cp::copy(Some(&naivepost::cut_select::Selection {
            start: 10.0,
            end: 20.0,
            scope: Scope::Footage { row: 0 },
        }));
        let card = match footage_band {
            cp::Take::Taken(hand) => cp::spliced(&hand, 44.0),
            other => panic!("ten seconds of footage is copyable, got {other:?}"),
        };
        assert_eq!(card.ins, "copy:10.000", "footage pastes as a spliced copy card");
        assert_eq!((card.s, card.e), (44.0, 44.0), "spliced means s == e: the cut is OPENED there");
        assert!(card.lane.is_empty(), "a card names no lane");

        let sound_band = cp::copy(Some(&naivepost::cut_select::Selection {
            start: 10.0,
            end: 20.0,
            scope: Scope::Sound { recording: expected.clone() },
        }));
        let hand = match sound_band {
            cp::Take::Taken(hand) => hand,
            other => panic!("ten seconds of a recording is copyable, got {other:?}"),
        };
        let laid_cut = Cut { segs: vec![Seg { s: 0.0, e: 30.0, cam: 0, ..Default::default() }], ..Default::default() };
        let pieces = cp::lay_pieces(&laid_cut, "cam0.mkv", &hand, 12.0, 12.0);
        assert_eq!(pieces.len(), 1, "one kept stretch under the span, one piece");
        assert_eq!(pieces[0].lane, expected, "the piece stands in for the recording it was copied from");
        assert_eq!(pieces[0].ins, "cam0.mkv", "and names that file as its asset");
        assert!(pieces[0].s < pieces[0].e, "a piece covers seconds, unlike a spliced card");
        println!("f2_9 fork: footage -> {} at {}..{}; sound -> {} over {}..{}", card.ins, card.s, card.e, pieces[0].lane, pieces[0].s, pieces[0].e);
        RAN_BAND_SCOPE.store(true, Ordering::SeqCst);
        RAN_FORK.store(true, Ordering::SeqCst);
        out.borrow_mut().replace(app.clone());
        app.quit();
    });
    app.run_with_args::<String>(&[]);
    assert!(
        RAN_BAND_SCOPE.load(Ordering::SeqCst),
        "the band-scope check ran"
    );
    assert!(RAN_FORK.load(Ordering::SeqCst), "the fork check ran");
}

#[test]
/// S2's "the strip paints the PASTE, not `footage_stretches`": a laid sound piece is a real clip that names
/// the recording it stands in for and starts mid-file (`ss`) — what a stand-in built from kept footage could
/// never produce, since a stand-in has no file and no offset.
fn s2_the_strip_draws_the_pieces_the_paste_laid() {
    let filmed = vec![Recording {
        base: "mic".to_string(),
        start: 30.0,
        end: 90.0,
    }];
    // A hole in the kept footage under the span: the paste covers two stretches, so two pieces arrive.
    let laid = Cut {
        segs: vec![
            Seg {
                s: 40.0,
                e: 46.0,
                cam: 0,
                ..Default::default()
            },
            Seg {
                s: 46.0,
                e: 52.0,
                cam: 0,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let hand = Hand {
        from: 40.0,
        length: 12.0,
        scope: Scope::Sound {
            recording: "mic".to_string(),
        },
    };
    let file_seconds = cp::file_seconds(&laid, &filmed, &hand);
    assert_eq!(
        file_seconds, 10.0,
        "session 40 on a tape opening at 0:30 is the tape's tenth second"
    );
    let pieces = cp::lay_pieces(&laid, "project:mic.mkv", &hand, 40.0, file_seconds);
    assert_eq!(pieces.len(), 2, "both stretches under the span got a piece");
    for (i, piece) in pieces.iter().enumerate() {
        assert_eq!(
            piece.lane, "mic",
            "piece {i} stands in for the recording it was copied from"
        );
        assert_eq!(
            piece.ins, "project:mic.mkv",
            "and names the FILE a stand-in would have left blank"
        );
        assert!(piece.s < piece.e, "piece {i} covers seconds");
    }
    // The offset moves WITH the piece: the second stretch resumes mid-file, past the hole.
    assert_eq!(
        pieces[0].ss, 10.0,
        "the first piece opens at the converted file second"
    );
    assert_eq!(pieces[1].ss, 16.0, "the next resumes six file-seconds in");
    println!(
        "f2_9 pieces: {} of them, ss {:?} (lane {:?}, file {:?})",
        pieces.len(),
        pieces.iter().map(|p| p.ss).collect::<Vec<_>>(),
        pieces[0].lane,
        pieces[0].ins
    );
    // Nothing under the span means nothing painted: the honest zero, not a full-width stand-in.
    let bare = Cut::default();
    assert!(
        cp::lay_pieces(&bare, "project:mic.mkv", &hand, 40.0, file_seconds).is_empty(),
        "no picture, no piece"
    );
    RAN_PIECES_NOT_STAND_IN.store(true, Ordering::SeqCst);
}

#[test]
fn f2_9_s1_s2_the_scope_is_aimable_and_the_source_is_asked() {
    let _ = fixture_dir();
    s2_the_paste_asks_the_source_for_the_file_second_under_it();
    s2_the_strip_draws_the_pieces_the_paste_laid();
    s1_a_picture_row_is_footage_and_a_wave_strip_names_that_rows_recording();
    let _ = cut::Cut::default();
}

//! §03-shell §4 Groups through the pointer: files checked with a row's round check, Shift and Ctrl, a header's check,
//! the keys, a new group made from the bar, a header renamed by a double click, and a row dragged onto a header
//! (xdotool, GTK's own route).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use adw::prelude::*;
use gtk4 as gtk;
use naivepost::project::{Project, Source};
use naivepost::ui;

use crate::common;
use crate::common::real_input::{
    drain, real_click_centre, real_click_centre_with, real_double_click, real_drag, real_key,
};

static RAN: AtomicBool = AtomicBool::new(false);

fn named<T: IsA<gtk::Widget>>(window: &adw::ApplicationWindow, name: &str) -> T {
    common::find_named(window, name)
        .unwrap_or_else(|| panic!("the page has {name}"))
        .downcast()
        .unwrap_or_else(|_| panic!("{name} is not the kind asked for"))
}

fn chosen(window: &adw::ApplicationWindow) -> Vec<(usize, Option<String>)> {
    ui::source_rows::selected(&named::<gtk::ListBox>(window, "sources-list"))
}

#[test]
fn sec_03_shell_4_groups_files_are_checked_grouped_and_renamed_by_real_input() {
    common::pin_private_cwd();
    let root = common::temp_dir_tagged("groups-real-input");
    let session = root.join("groups.naivepost");
    std::fs::create_dir_all(session.join("sources")).expect("sources folder");
    // One real file, so its row has a length to show.
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=64x48:rate=5:duration=2",
        ])
        .arg(session.join("sources/cam-a.mkv"))
        .status()
        .expect("ffmpeg runs");
    assert!(made.success(), "the test video was written");
    common::one_app_round(move |app| {
        let model = Project {
            sources: ["cam-a.mkv", "mic-a.flac", "cam-b.mkv", "mic-b.flac"]
                .iter()
                .map(|name| Source {
                    path: format!("project:sources/{name}"),
                    footage: name.ends_with(".mkv"),
                    narrator: 1,
                    ..Source::default()
                })
                .collect(),
            ..Project::default()
        };
        naivepost::project::save(&model, &session).expect("the project file");
        naivepost::startup::set_open_dir(&session);
        let window = ui::window::build_window_at(app, &model, "Prepare", &session);
        window.set_default_size(1280, 900);
        window.present();
        common::wait_for_stable_layout(&window);
        common::settle_workers();
        common::settle();
        let bar: gtk::Box = named(&window, "selection-bar");
        assert!(!bar.is_visible(), "nothing selected, no bar");
        assert_eq!(
            bar.parent()
                .map(|line| line.widget_name().to_string())
                .as_deref(),
            Some("add-sources-row"),
            "the bar stands on Add's line, so a selection moves nothing"
        );
        common::wait_until("cam-a's length lands", || {
            named::<gtk::Label>(&window, "length-0").text() == "0:02"
        });

        // A click on the row is the row's: nothing is checked. The round check shows on the row under the pointer.
        let pick = |index: usize| -> gtk::CheckButton { named(&window, &format!("pick-{index}")) };
        real_click_centre(&named::<gtk::Label>(&window, "source-name-0"));
        assert!(
            chosen(&window).is_empty(),
            "a click on a row checks nothing"
        );
        assert!(!bar.is_visible());
        assert_eq!(
            pick(0).opacity(),
            1.0,
            "the check shows on the row under the pointer"
        );
        assert_eq!(pick(2).opacity(), 0.0, "and nowhere else");

        // The check picks; while one is checked every row shows its check, and the rows keep their ⋯ and 🗑.
        real_click_centre(&pick(0));
        assert_eq!(chosen(&window), [(0, None)]);
        assert!(bar.is_visible(), "the bar stands while a file is checked");
        assert_eq!(
            named::<gtk::Button>(&window, "selection-clear")
                .label()
                .as_deref(),
            Some("\u{2715} 1")
        );
        assert_eq!(
            pick(2).opacity(),
            1.0,
            "every check shows while one is checked"
        );
        let more: gtk::MenuButton = named(&window, "more-2");
        assert!(
            more.opacity() > 0.0 && more.can_target(),
            "a row's own ⋯ stays while files are checked"
        );
        real_click_centre(&pick(2));
        assert_eq!(chosen(&window), [(0, None), (2, None)]);
        real_click_centre(&pick(2));
        assert_eq!(chosen(&window), [(0, None)], "a second click unchecks");

        // Shift on a check: every file from the last one clicked; Ctrl and Shift on a row do as the check does.
        real_click_centre_with(&pick(3), &["shift"]);
        assert_eq!(
            chosen(&window),
            [(2, None), (3, None)],
            "from the last check clicked"
        );
        real_click_centre(&pick(0));
        real_click_centre_with(&pick(3), &["shift"]);
        assert_eq!(
            chosen(&window),
            [(0, None), (1, None), (2, None), (3, None)],
            "Shift takes the files between"
        );
        real_key(&window, "Escape");
        assert!(chosen(&window).is_empty(), "Esc unchecks everything");
        assert!(!bar.is_visible());
        real_click_centre_with(&named::<gtk::Label>(&window, "source-name-1"), &["ctrl"]);
        real_click_centre_with(&named::<gtk::Label>(&window, "source-name-3"), &["ctrl"]);
        assert_eq!(chosen(&window), [(1, None), (3, None)]);
        real_click_centre_with(&named::<gtk::Label>(&window, "source-name-0"), &["shift"]);
        assert_eq!(
            chosen(&window),
            [(0, None), (1, None), (2, None), (3, None)],
            "upwards too, from the last Ctrl+click"
        );
        named::<gtk::Button>(&window, "selection-clear").emit_clicked();
        assert!(chosen(&window).is_empty(), "the ✕ unchecks everything");

        // Camera A and its microphone, then Group ▾, a new name and Enter: the group stands, with both in it.
        real_click_centre(&pick(0));
        real_click_centre(&pick(1));
        real_click_centre(&named::<gtk::MenuButton>(&window, "selection-group"));
        drain(Duration::from_millis(50), Duration::from_millis(400));
        let name: gtk::Entry = named(&window, "selection-new-group");
        assert!(name.is_mapped(), "a real click on Group opened it");
        assert!(
            named::<gtk::Button>(&window, "selection-ungroup").is_mapped(),
            "Ungroup is in Group's menu"
        );
        real_click_centre(&name);
        name.set_text("Host");
        real_key(&window, "Return");
        let session_ = ui::session_handle();
        assert_eq!(session_.borrow().sources[0].groups, ["Host"]);
        assert_eq!(session_.borrow().sources[1].groups, ["Host"]);
        assert_eq!(ui::state(&window).status, "2 file(s) in group Host");
        // The group's sound is its recording: named on the header behind a speaker, the camera's own muted.
        let hears: gtk::Label = named(&window, "group-hears-Host");
        assert_eq!(hears.text(), "mic-a.flac");
        let icon = |name: &str| named::<gtk::Image>(&window, name).icon_name();
        assert_eq!(
            icon("group-sound-Host").as_deref(),
            Some(naivepost::sources::HEARD_ICON)
        );
        assert_eq!(
            icon("sound-0").as_deref(),
            Some(naivepost::sources::MUTED_ICON)
        );
        assert_eq!(
            icon("sound-1").as_deref(),
            Some(naivepost::sources::HEARD_ICON)
        );

        // The header's check checks the group's files.
        real_click_centre(&named::<gtk::CheckButton>(&window, "pick-group-Host"));
        let host = Some("Host".to_string());
        assert_eq!(chosen(&window), [(0, host.clone()), (1, host)]);
        real_click_centre(&pick(1));
        assert!(
            named::<gtk::CheckButton>(&window, "pick-group-Host").is_inconsistent(),
            "a dash when only some are checked"
        );
        real_key(&window, "Escape");

        // A double click on it opens the name; Enter renames the group.
        real_double_click(
            &named::<gtk::Label>(&window, "group-name-Host"),
            10.0,
            8.0,
            1,
        );
        drain(Duration::from_millis(50), Duration::from_millis(400));
        let rename: gtk::Entry = named(&window, "group-rename-Host");
        assert!(rename.is_mapped(), "a double click opened the name");
        rename.set_text("Anchor");
        real_key(&window, "Return");
        assert_eq!(session_.borrow().sources[0].groups, ["Anchor"]);
        assert_eq!(ui::state(&window).status, "group Host is now Anchor");

        // "Rename…" in the header's ⋯ opens the same box, for whoever never tries a double click.
        real_click_centre(&named::<gtk::MenuButton>(&window, "group-more-Anchor"));
        drain(Duration::from_millis(50), Duration::from_millis(400));
        let item: gtk::Button = named(&window, "group-rename-item-Anchor");
        assert!(item.is_mapped(), "a real click on the header's ⋯ opened it");
        real_click_centre(&item);
        drain(Duration::from_millis(50), Duration::from_millis(400));
        let rename: gtk::Entry = named(&window, "group-rename-Anchor");
        assert!(rename.is_mapped(), "Rename… opened the name");
        rename.set_text("Lead");
        real_key(&window, "Return");
        assert_eq!(session_.borrow().sources[0].groups, ["Lead"]);
        assert_eq!(ui::state(&window).status, "group Anchor is now Lead");

        // "Starts at" in the header's ⋯ takes the group's time from the keyboard; its files then have one.
        assert!(named::<gtk::Image>(&window, "warning-0").is_mapped());
        real_click_centre(&named::<gtk::MenuButton>(&window, "group-more-Lead"));
        drain(Duration::from_millis(50), Duration::from_millis(400));
        let starts: gtk::Entry = named(&window, "group-starts-Lead");
        assert!(starts.is_mapped(), "the header's ⋯ shows Starts at");
        real_click_centre(&starts);
        starts.set_text("2026-11-27 14:59:17");
        real_key(&window, "Return");
        assert_eq!(
            session_.borrow().group_starts["Lead"],
            "2026-11-27 14:59:17"
        );
        assert_eq!(
            ui::state(&window).status,
            format!(
                "group Lead starts at 2026-11-27 14:59:17 {}",
                naivepost::group_time::PREPARE_AGAIN
            )
        );
        assert!(
            common::find_named(&window, "warning-0").is_none(),
            "cam-a has a time now, its group's"
        );

        // Ctrl+A checks every file.
        real_click_centre(&pick(2));
        real_key(&window, "ctrl+a");
        assert_eq!(
            named::<gtk::Button>(&window, "selection-clear")
                .label()
                .as_deref(),
            Some("\u{2715} 4")
        );

        // Ctrl+G opens Group on the name box, which has the keys.
        real_key(&window, "Escape");
        real_click_centre(&pick(2));
        real_key(&window, "ctrl+g");
        drain(Duration::from_millis(50), Duration::from_millis(400));
        let name: gtk::Entry = named(&window, "selection-new-group");
        assert!(name.is_mapped(), "Ctrl+G opened Group");
        // An entry keeps its keys in the text inside it.
        let focused = name.root().and_then(|root| root.focus());
        assert!(
            focused.is_some_and(
                |focus| focus == *name.upcast_ref::<gtk::Widget>() || focus.is_ancestor(&name)
            ),
            "the new name is typed straight away"
        );
        // Delete while a name is typed is the text's, not the selection's.
        real_key(&window, "Delete");
        assert_eq!(session_.borrow().sources.len(), 4, "typing removed no file");
        name.set_text("Guest");
        real_key(&window, "Return");
        assert_eq!(session_.borrow().sources[2].groups, ["Guest"]);

        // A row dragged onto a header goes into that group.
        let mic_b: gtk::Label = named(&window, "source-name-3");
        let header: gtk::Label = named(&window, "group-name-Guest");
        let onto = header
            .compute_point(
                &mic_b,
                &gtk::graphene::Point::new(10.0, header.height() as f32 / 2.0),
            )
            .expect("the header and the row share a window");
        real_drag(
            &mic_b,
            (10.0, f64::from(mic_b.height()) / 2.0),
            (f64::from(onto.x()), f64::from(onto.y())),
            1,
        );
        drain(Duration::from_millis(50), Duration::from_millis(400));
        assert_eq!(session_.borrow().sources[3].groups, ["Guest"]);
        assert_eq!(ui::state(&window).status, "1 file(s) in group Guest");

        // The bar is ✕ N, Group and 🗑: the settings of many files are their group header's ⋯.
        real_click_centre(&pick(2));
        let bar_names: Vec<String> = {
            let mut names = Vec::new();
            let mut child = bar.first_child();
            while let Some(each) = child {
                names.push(each.widget_name().to_string());
                child = each.next_sibling();
            }
            names
        };
        assert_eq!(
            bar_names,
            ["selection-clear", "selection-group", "selection-remove"]
        );

        // Delete removes the checked files, and so does the bar's 🗑.
        real_key(&window, "Delete");
        assert_eq!(session_.borrow().sources.len(), 3);
        assert_eq!(
            ui::state(&window).status,
            "removed 1 source(s) -- 3 source(s) left"
        );
        real_click_centre(&pick(2));
        real_click_centre(&named::<gtk::Button>(&window, "selection-remove"));
        assert_eq!(session_.borrow().sources.len(), 2);
        window.close();
        RAN.store(true, Ordering::SeqCst);
    });
    assert!(RAN.load(Ordering::SeqCst), "the round never ran");
}

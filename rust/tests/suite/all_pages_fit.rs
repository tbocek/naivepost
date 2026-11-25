//! §1's page-fitting rule (`spec/03-shell.md` §1, `spec/05-cut.md` §1), measured on all four pages and the band
//! under them, so a page that stops fitting fails naming its own control.

use crate::common::fit_geometry as fit_checks;

use std::sync::atomic::{AtomicU32, Ordering};

use crate::common;
use adw::prelude::*;
use gtk4 as gtk;
use naivepost::project::Project;
use naivepost::shell;
use naivepost::ui;

const ITEM: &str = "all_pages_fit";

/// The four tabs `Page::all()` builds; Settings is a dialog (F0.13), not a tab.
const PAGES: [&str; 4] = ["Prepare", "Cut", "Narrate", "Produce"];

// The pages the one `one_app_round` measured with every check passing; each test reads its result here.
static RAN: AtomicU32 = AtomicU32::new(0);

fn page_bit(page: &str) -> u32 {
    1 << PAGES.iter().position(|p| *p == page).unwrap()
}

/// One application for the file; each page gets its own window, as a window shows one page at a time.
fn fit_round() {
    common::one_app_round(|app| {
        for page in PAGES {
            let window = page_window(app, page);
            fit_checks::show_and_lay_out(&window);
            let content = fit_checks::page_of(&window, page);
            fit_checks::assert_all_inside(&format!("{page} page"), &window, &content);
            check_the_band_is_under_the_page(&window, page);
            check_scrollers_do_the_scrolling(&window, page);
            window.close();
            RAN.fetch_or(page_bit(page), Ordering::SeqCst);
        }
    });
}

#[test]
fn all_pages_fit_at_the_size_the_shell_opens_at() {
    common::pin_private_cwd();
    fit_round();
    let ran = RAN.load(Ordering::SeqCst);
    for page in PAGES {
        assert_eq!(
            ran & page_bit(page),
            page_bit(page),
            "{ITEM}: the {page} page was never measured, or one of its checks failed"
        );
    }
}

/// One test per page, so a failure names the page; `fit_round()` is `Once`-guarded, so each test calls it first.
#[test]
fn the_prepare_page_fits_at_the_size_the_shell_opens_at() {
    common::pin_private_cwd();
    fit_round();
    assert_ne!(
        RAN.load(Ordering::SeqCst) & page_bit("Prepare"),
        0,
        "{ITEM}: the Prepare page was never measured, or one of its checks failed"
    );
}

#[test]
fn the_cut_page_fits_at_the_size_the_shell_opens_at() {
    common::pin_private_cwd();
    fit_round();
    assert_ne!(
        RAN.load(Ordering::SeqCst) & page_bit("Cut"),
        0,
        "{ITEM}: the Cut page was never measured, or one of its checks failed"
    );
}

#[test]
fn the_narrate_page_fits_at_the_size_the_shell_opens_at() {
    common::pin_private_cwd();
    fit_round();
    assert_ne!(
        RAN.load(Ordering::SeqCst) & page_bit("Narrate"),
        0,
        "{ITEM}: the Narrate page was never measured, or one of its checks failed"
    );
}

#[test]
fn the_produce_page_fits_at_the_size_the_shell_opens_at() {
    common::pin_private_cwd();
    fit_round();
    assert_ne!(
        RAN.load(Ordering::SeqCst) & page_bit("Produce"),
        0,
        "{ITEM}: the Produce page was never measured, or one of its checks failed"
    );
}

/// A window on one page at §01's size, its allocation asked for (under xvfb a window gets what X offers).
fn page_window(app: &adw::Application, page: &str) -> adw::ApplicationWindow {
    let window = ui::build_window(app, &Project::default(), page);
    fit_checks::show_and_lay_out(&window);
    window
}

/// §03 §1: the band (run bar row plus log header) sits under the page and inside the window; a page whose minimum
/// eats the whole height leaves it zero pixels.
fn check_the_band_is_under_the_page(window: &adw::ApplicationWindow, page: &str) {
    let floor = window.measure(gtk::Orientation::Vertical, -1).0;
    assert!(
        floor <= shell::WINDOW_MIN_H,
        "{ITEM}: the {page} page cannot be shrunk below {floor} px, over §01's {} px minimum — \
         below that the run bar and the log header would be outside the window",
        shell::WINDOW_MIN_H
    );
    let win_h = f64::from(window.height());
    for name in ["run-bar", "inputs-readout", "log-expander"] {
        let widget = ui::find_source_widget(window, name)
            .unwrap_or_else(|| panic!("{ITEM}: no widget named {name} on the {page} page"));
        let (x, y, w, h) = fit_checks::window_box(&widget);
        assert!(
            w > 0.0 && h > 0.0,
            "{ITEM}: on {page}, {name} was given no pixels — the bottom band is outside the window"
        );
        assert!(
            y + h <= win_h + fit_checks::SLACK_PX,
            "{ITEM}: on {page}, {name} ends at y={y:.0}..{:.0}, past the bottom of a {win_h:.0} px window",
            y + h
        );
        assert!(
            x >= -fit_checks::SLACK_PX,
            "{ITEM}: on {page}, {name} starts off the left edge at x={x:.0}"
        );
    }
}

/// "Scrolls inside itself": anything that may spill lives under a `ScrolledWindow`, or the window clips it.
fn check_scrollers_do_the_scrolling(window: &adw::ApplicationWindow, page: &str) {
    let content = fit_checks::page_of(window, page);
    let win_h = f64::from(window.height());
    let mut spilled: Vec<String> = Vec::new();
    for (name, widget) in fit_checks::named_inside(&content) {
        let (_, y, _, h) = fit_checks::window_box(&widget);
        if h <= 0.0 || y + h <= win_h + fit_checks::SLACK_PX {
            continue;
        }
        if !fit_checks::under_a_scroller(&widget) {
            spilled.push(format!("`{name}` ends at y={:.0}", y + h));
        }
    }
    assert!(
        spilled.is_empty(),
        "{ITEM}: on {page}, content runs past the bottom of the window with no scroller above it, so it \
         is clipped rather than scrollable:\n  {}",
        spilled.join("\n  ")
    );
}

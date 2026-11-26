//! §03-shell §1 S9: the narration write a close owes. A window closed on its own tab never carried the
//! page's copy into the held record, so both are written, newest last.

use crate::layout;
use crate::narration;
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

pub(crate) fn flush_held_narration() {
    let owed = WINDOW_PAGE.with(
        |WindowPage {
             window_shells: shells,
             ..
         }| {
            shells
                .borrow()
                .last()
                .map(|shell| shell.borrow().narration_pending.owe())
                .unwrap_or(false)
        },
    );
    if !owed {
        return;
    }
    let Some(dir) = WINDOW_PAGE.with(
        |WindowPage {
             session_dirs: held, ..
         }| held.borrow().last().cloned(),
    ) else {
        return;
    };
    let Some(tree) = layout::Tree::new(&dir).ok() else {
        return;
    };
    // `silent` is the file's to keep: a text flush must not erase the clips a delete remembered as silent.
    let silent = narration::load(&tree)
        .map(|existing| existing.silent)
        .unwrap_or_default();
    let page_lines = crate::ui::narrate_page::read_state().entries;
    let held_lines = WINDOW_PAGE.with(
        |WindowPage {
             held_narration: slots,
             ..
         }| {
            slots
                .borrow()
                .last()
                .map(|held| held.borrow().entries.clone())
        },
    );
    // The page's copy first, the window's held record over it: that is what a tab leave would have written.
    for entries in [page_lines, held_lines.unwrap_or_default()] {
        if entries.is_empty() {
            continue;
        }
        if let Err(why) = narration::save(
            &narration::Narration {
                entries,
                silent: silent.clone(),
            },
            &tree,
        ) {
            let line = format!("!!! could not save the narration -- {why}");
            eprintln!("naivepost: {line}");
            crate::ui::window_logs::say_failure(&line);
        }
    }
    if let Some(shell) = WINDOW_PAGE.with(
        |WindowPage {
             window_shells: shells,
             ..
         }| shells.borrow().last().cloned(),
    ) {
        shell.borrow_mut().narration_pending.flush();
    }
    let _ = crate::ui::window_line_step::flush_session_on_close();
}

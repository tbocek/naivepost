//! §07-narrate#1-screen **7** — the voice picker: its rows, the row it shows, and what a pick does. GTK has no
//! "no selection", so every programmatic move of the row looks like a hand unless the seed flag says otherwise.

use adw::prelude::*;
use gtk4 as gtk;

use crate::narrate_screen::{self, VoiceOption};
use crate::ui::narrate_page_state::{NarratePage, PAGE as NARRATE_PAGE};

fn options(narrators: usize, files: &[String]) -> Vec<VoiceOption> {
    narrate_screen::voice_options(
        narrators,
        &files.iter().map(String::as_str).collect::<Vec<_>>(),
    )
}

pub(crate) fn seed(picker: &gtk::DropDown, row: u32) {
    NARRATE_PAGE.with(
        |NarratePage {
             picker_seeding: seeding,
             ..
         }| seeding.set(true),
    );
    picker.set_selected(row);
    NARRATE_PAGE.with(
        |NarratePage {
             picker_seeding: seeding,
             ..
         }| seeding.set(false),
    );
}

fn seeding() -> bool {
    NARRATE_PAGE.with(
        |NarratePage {
             picker_seeding: seeding,
             ..
         }| seeding.get(),
    )
}

fn row_factory(ellipsize: gtk::pango::EllipsizeMode) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let label = gtk::Label::new(None);
        label.set_xalign(0.0);
        label.set_ellipsize(ellipsize);
        item.set_child(Some(&label));
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let text = item
            .item()
            .and_then(|row| row.downcast::<gtk::StringObject>().ok());
        if let (Some(label), Some(text)) = (
            item.child()
                .and_then(|child| child.downcast::<gtk::Label>().ok()),
            text,
        ) {
            label.set_text(&text.string());
        }
    });
    factory
}

pub(crate) fn build() -> gtk::DropDown {
    let picker = gtk::DropDown::from_strings(&[]);
    picker.set_widget_name("voice-picker");
    // The closed face ellipsizes so a long take name cannot hold the column past 560 px; the list keeps it whole.
    picker.set_list_factory(Some(&row_factory(gtk::pango::EllipsizeMode::None)));
    picker.set_factory(Some(&row_factory(gtk::pango::EllipsizeMode::End)));
    picker.set_tooltip_text(Some(&narrate_screen::sample_tip()));
    // Spelled by [`crate::narrate_rules::picker_row`]; a voice not on the list shows no row (§5).
    match crate::narrate_rules::picker_row(
        &options(1, &[]),
        &crate::ui::narrate_page::read_state().voice,
    ) {
        Some(row) => seed(&picker, row as u32),
        None => picker.set_selected(gtk::INVALID_LIST_POSITION),
    }
    picker
}

pub(crate) fn follow(
    window: &adw::ApplicationWindow,
    narrators: usize,
    files: &[String],
    voice: &str,
) {
    let Some(picker) = crate::ui::narrate_page::widget_in(window, "voice-picker")
        .and_then(|w| w.downcast::<gtk::DropDown>().ok())
    else {
        return;
    };
    let options = options(narrators, files);
    let chosen = crate::narrate_rules::picker_row(&options, voice);
    // §5: a stored voice that is gone is shown as its own first row, chosen, with the voices on offer under it.
    let missing = missing_row(voice, chosen);
    let mut offered: Vec<String> = Vec::new();
    if let Some(row) = &missing {
        offered.push(row.clone());
    }
    offered.extend(options.iter().map(|option| option.label.clone()));
    let chosen = if missing.is_some() { Some(0) } else { chosen };
    // Replaced only when they differ: `set_model` resets the selection and would move the shown row.
    let same = picker.model().is_some_and(|model| {
        let Some(list) = model.downcast::<gtk::StringList>().ok() else {
            return false;
        };
        list.n_items() as usize == offered.len()
            && (0..list.n_items()).all(|i| {
                list.item(i)
                    .and_then(|item| item.downcast::<gtk::StringObject>().ok())
                    .is_some_and(|item| item.string() == offered[i as usize])
            })
    });
    if !same {
        let strings = gtk::StringList::new(&[]);
        for label in &offered {
            strings.append(label);
        }
        // Swapping the model moves the row by itself after this returns, so the flag stays up until re-seeded.
        NARRATE_PAGE.with(
            |NarratePage {
                 picker_seeding: seeding,
                 ..
             }| seeding.set(true),
        );
        picker.set_model(Some(&strings));
        if let Some(row) = chosen {
            picker.set_selected(row as u32);
        }
        NARRATE_PAGE.with(
            |NarratePage {
                 picker_seeding: seeding,
                 ..
             }| seeding.set(false),
        );
    } else if let Some(row) = chosen {
        seed(&picker, row as u32);
    }
    say_why_missing(window, voice, missing.is_none().then_some(0));
}

/// `None` when the stored voice is on offer, or none is stored.
pub fn missing_row(voice: &str, chosen: Option<usize>) -> Option<String> {
    (chosen.is_none() && !voice.is_empty()).then(|| format!("{voice} \u{2014} missing"))
}

fn say_why_missing(window: &adw::ApplicationWindow, voice: &str, chosen: Option<usize>) {
    if voice.is_empty() {
        return;
    }
    if chosen.is_some() {
        NARRATE_PAGE.with(
            |NarratePage {
                 last_spoken_voice: told,
                 ..
             }| *told.borrow_mut() = None,
        );
        return;
    }
    let told = NARRATE_PAGE.with(
        |NarratePage {
             last_spoken_voice: told,
             ..
         }| told.borrow().clone(),
    );
    if told.is_some_and(|(told, _)| told == voice) {
        return;
    }
    NARRATE_PAGE.with(
        |NarratePage {
             last_spoken_voice: told,
             ..
         }| *told.borrow_mut() = Some((voice.to_string(), true)),
    );
    crate::ui::narrate_page::say(
        window,
        &crate::narrate_rules::missing_voice(voice, &crate::ui::narrate_page::voices_dir_label()),
    );
}

pub(crate) fn wire(window: &adw::ApplicationWindow) {
    let Some(picker) = crate::ui::narrate_page::widget_in(window, "voice-picker")
        .and_then(|w| w.downcast::<gtk::DropDown>().ok())
    else {
        return;
    };
    let win = window.clone();
    picker.connect_selected_notify(move |picker| {
        // The page's own seed is not a hand: pressing for it would drop the reference F4.6 built.
        if seeding() {
            seed(picker, picker.selected());
            return;
        }
        let s = crate::ui::narrate_page::read_state();
        // No row selected is §5's answer for a voice not on offer, not a pick of the captions row.
        if picker.selected() == gtk::INVALID_LIST_POSITION {
            return;
        }
        let mut row = picker.selected() as usize;
        let offered = options(s.narrators, &s.voice_files);
        // With the stored voice missing its row stands first: that row is no pick.
        if missing_row(
            &s.voice,
            crate::narrate_rules::picker_row(&offered, &s.voice),
        )
        .is_some()
        {
            if row == 0 {
                return;
            }
            row -= 1;
        }
        // Compared as rows, not ids: the stored "own" voice is narrator 1's row, so GTK settling there is no pick.
        if crate::narrate_rules::picker_row(&offered, &s.voice) == Some(row) {
            return;
        }
        // After the dropdown's own signal: a repaint swapping this picker's rows would free the selection GTK is
        // still notifying (a GLib critical, now and then a crash).
        if let Some(option) = offered.get(row) {
            let (win, id) = (win.clone(), option.id.clone());
            gtk::glib::idle_add_local_once(move || {
                crate::ui::narrate_page::press_voice(&win, &id);
            });
        }
    });
}

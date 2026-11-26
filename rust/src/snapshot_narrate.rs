//! `07-narrate` and `07-take`, staged through the page's publish door (`set_state` + `refresh`), plus the
//! `narrate/` files that stop a later tab's `build()` from resetting the shot.

use std::path::Path;

use crate::cut;
use crate::layout;
use crate::ui;

pub(crate) fn stage_envelope(tree: &crate::layout::Tree, source: &std::path::Path) -> bool {
    if !source.is_file() {
        return false;
    }
    let lane = format!("voice:{}", crate::narrate_data::take_base(source));
    let decoded = tree.voice16k_wav(&lane);
    let seconds = crate::ui::narrate_band::recording_seconds()
        .unwrap_or(45.0)
        .round()
        .max(1.0);
    let rate = crate::transcribe::SAMPLE_RATE;
    if crate::snapshot::write_silence_wav(&decoded, rate as u32, (seconds * rate as f64) as u32)
        .is_err()
    {
        return false;
    }
    crate::wave_build::ensure(tree, &lane, source, &mut |_| {}).is_ok()
}

pub(crate) fn stage_seeded_envelopes(tree: &crate::layout::Tree) -> bool {
    let mut staged = vec![stage_envelope(tree, &tree.voice_ref_base_wav())];
    if let Ok(project) = crate::project::load(tree.dir()) {
        if let Some(recording) =
            crate::narrate_band_face::recording_path(tree, &project, "narrator1")
        {
            staged.push(stage_envelope(tree, &recording));
        }
    }
    let staged = staged.iter().any(|ok| *ok);
    println!("snapshot: band envelope staged = {staged}");
    staged
}

pub(crate) fn stage(window: &adw::ApplicationWindow, dir: &Path, screen: &str) -> bool {
    // §07-narrate's picture: four written lines with times, estimates and one red fit warning.
    if screen == "07-narrate" {
        let mut state = ui::NarrateState::default();
        state.entries = vec![
            crate::narration::Entry {
                s: 3.0,
                e: 28.0,                    at: 0.5,
                text: "Welcome back: lecture two of the blockchain series is all about Ethereum."
                    .into(),
                emotion: "calm".into(),
                // `pos` stays empty: a non-empty one prints the caption sentence instead of the estimated end.
                ..Default::default()
            },
            crate::narration::Entry {
                s: 30.0,
                e: 70.0,
                at: 13.6,
                text: "First a quick look back at Bitcoin, and at what a 51 percent attack really costs.".into(),
                emotion: "happy=0.6, calm=0.4".into(),
                ..Default::default()
            },
            crate::narration::Entry {
                s: 90.0,
                e: 140.0,
                at: 12.2,
                text: "Then the Ethereum basics: gas, smart contracts, accounts and the architecture behind them.".into(),
                emotion: "curious".into(),
                ..Default::default()
            },
            // Long enough to overrun its clip, so the last row wears the red fit warning (§1 item 21).
            crate::narration::Entry {
                s: 435.0,
                e: 445.0,
                at: 4.1,
                text: "And right at the end of this clip, a long line that will not fit: the page warns that it runs past the clip before anything is spoken, so it can be rewritten shorter.".into(),
                emotion: "excited".into(),
                ..Default::default()
            },
        ];
        state.length = state
            .entries
            .iter()
            .map(|entry| entry.e - entry.s)
            .sum::<f64>();
        state.segs = state
            .entries
            .iter()
            .map(|entry| cut::Seg {
                s: entry.s,
                e: entry.e,
                cam: 0,
                ..Default::default()
            })
            .collect();
        state.voice = "narrator1".into();
        state.takes = vec![(1.0, 6.0)];
        state.pitch = 0.0;
        state.clips = 4;
        // The Inputs row reads the same counts as the row's red warning, so the shot publishes them.
        state.unwritten = 1;
        state.off_cut = 1;
        state.has_cut = true;
        state.has_timeline = true;
        state.narrators = 1;
        state.session = 40.0;
        state.cut_at = 33.0;
        ui::set_state(state);
        ui::refresh(window);
        // Also written to `narrate/takes.json`: `refresh` re-seeds the take list from it on every repaint.
        if crate::ui::window::narrate_session_tree().is_some() {
            // Badge 10's visibility (§A.7) asks the project for a narrator slot with a recording.
            crate::ui::window_line_step::push_session_tree(layout::Tree::new(dir).ok());
            let tree =
                layout::Tree::new(dir).expect("the asked project is a folder ending .naivepost");
            let band = crate::snapshot::seed_voice_reference(&tree);
            println!("snapshot: 07-narrate take band re-seeded = {band}");
            if let Some(key) = crate::ui::narrate_seed::take_recording_key(&tree) {
                let _ = crate::narrate_data::save_takes(
                    &tree,
                    &key,
                    &[crate::narrate_data::Take { s: 1.0, e: 6.0 }],
                );
            }
        }
        crate::ui::window::set_status_line(
            window,
            &crate::narrate_run::Outcome::Spoken {
                written: 4,
                spoken: 4,
            }
            .status(),
        );
        ui::run_close::close_window_run();
        ui::refresh(window);
        return true;
    }

    if screen == "07-take" {
        // The demo project's own clips: `refresh` re-reads state on each repaint, so `has_cut` alone shows none.
        let clips = layout::Tree::new(dir)
            .ok()
            .and_then(|tree| cut::load(&tree).ok())
            .map(|loaded| {
                ui::seed_review_cut(&loaded);
                loaded.segs.len()
            })
            .unwrap_or(0);
        let footage = layout::Tree::new(dir)
            .ok()
            .and_then(|tree| cut::load(&tree).ok())
            .map(|loaded| loaded.segs.iter().map(|seg| seg.e - seg.s).sum())
            .unwrap_or(0.0);
        let seeded = crate::ui::window::narrate_session_tree()
            .as_ref()
            .and_then(crate::ui::narrate_seed::take_recording_key)
            .and_then(|key| {
                let tree = crate::ui::window::narrate_session_tree()?;
                crate::narrate_data::save_takes(
                    &tree,
                    &key,
                    &[crate::narrate_data::Take { s: 0.0, e: 2.6 }],
                )
                .ok()
            })
            .is_some();
        let state = ui::NarrateState {
            voice: "narrator1".into(),
            pitch: 0.0,
            narrators: 1,
            has_cut: clips > 0,
            has_timeline: true,
            clips,
            length: footage,
            takes: if seeded { vec![(0.0, 2.6)] } else { vec![] },
            ..Default::default()
        };
        ui::set_state(state);
        ui::refresh(window);
        // The lane fitted itself while unmapped (0 px), so the wave stopped a fifth of the way across.
        crate::ui::narrate_band::note_lane_size(window);
        ui::press_take_add(window, (0.0, 2.6));
        // Making a take removes the built reference (§F4.6 S4), and `seed_voice_reference` ran before this.
        if let Some(tree) = crate::ui::window::narrate_session_tree() {
            crate::snapshot::seed_voice_reference(&tree);
        }
        ui::refresh(window);
        return true;
    }
    false
}

/// The shell builds the Narrate box once per tab, so a later `build()` re-reads these; none would reset the shot.
pub(crate) fn seed_project_files(screen: &str) {
    if screen != "07-narrate" {
        return;
    }
    if let Some(tree) = crate::ui::window::narrate_session_tree() {
        let _ = crate::narrate_data::write_voice(&tree, "narrator1");
        if let Some(recording) = crate::ui::narrate_seed::take_recording_key(&tree) {
            let _ = crate::narrate_data::save_takes(
                &tree,
                &recording,
                &[crate::narrate_data::Take { s: 1.0, e: 6.0 }],
            );
        }
    }
}

//! §02's run bar: the ▶ ⏹ 🎲 ▶✂ presses and their wires, re-exported through `window`.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4 as gtk;

use crate::exchanges;
use crate::hand_edit;
use crate::layout;
use crate::prepare_run;
use crate::project::Project;
use crate::run;
use crate::runqueue;
use crate::shell::Shell;
use crate::ui::window as ui;
use crate::ui::window::{paint_progress, paint_run_bar};
use crate::ui::window_page_state::{WindowPage, PAGE as WINDOW_PAGE};

thread_local! {
    /// Cut's ▶ pressed again by its own derivation's landing (F0.7's second door): that press derives nothing.
    static FORWARDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// This window's live preview transport, never a default, or ▶'s "playback beats the page's action" cannot fire.
pub(crate) fn live_transport() -> run::Transport {
    ui::preview_player().transport
}

/// ▶: [`run::RunBar::press`] on the player's transport (§F0.2 S2); refusals are remembered past this handler.
#[allow(clippy::too_many_arguments)] // one ▶ press touches the whole bar's widgets
pub(crate) fn wire_play(
    play: &gtk::Button,
    stop_: &gtk::Button,
    bar: &Rc<RefCell<run::RunBar>>,
    shell: &Rc<RefCell<Shell>>,
    status: &gtk::Label,
    progress: &gtk::ProgressBar,
    log: &gtk::Expander,
    log_view: &gtk::TextView,
    queue: &Rc<RefCell<runqueue::Queue>>,
    exchange_log: &Rc<RefCell<exchanges::RunLog>>,
    project: &Project,
) {
    let bar = bar.clone();
    let shell = shell.clone();
    let status = status.clone();
    let project = project.clone();
    let stop_ = stop_.clone();
    let progress = progress.clone();
    let log = log.clone();
    let log_view = log_view.clone();
    let queue = queue.clone();
    let exchange_log = exchange_log.clone();
    play.connect_clicked(move |play| {
        // On Plan, ▶ is Plan's; elsewhere it waits while Plan still works (03-shell, Plan).
        if crate::ui::plan_proto_window::takes_run() {
            return;
        }
        // ↺ Reset is deleting what a step made: nothing starts on files going away under it (F0.15).
        if crate::ui::window_reset::removing() {
            status.set_text(crate::ui::window_reset::REMOVING);
            return;
        }
        let tail = {
            let play = play.clone();
            let stop_ = stop_.clone();
            let bar = bar.clone();
            let shell = shell.clone();
            let status = status.clone();
            let progress = progress.clone();
            let log = log.clone();
            let log_view = log_view.clone();
            let queue = queue.clone();
            std::rc::Rc::new(move |pressed_started: bool, refusal: Option<String>| {
                let play = &play;
                paint_run_bar(
                    play,
                    &stop_,
                    &bar.borrow(),
                    shell.borrow().page,
                    ui::preview_player().transport,
                );
                status.set_text(&bar.borrow().status);
                // F0.5 S4: a single-step press closes what it opened; Narrate and Produce close it in their endings.
                let closes_itself = matches!(
                    run::step(shell.borrow().page),
                    run::Step::Narrate | run::Step::Produce
                );
                if pressed_started && !closes_itself {
                    crate::ui::run_close::close_step_run(
                        &bar, &queue, &status, &progress, &log, &log_view,
                    );
                    if run::step(shell.borrow().page) == run::Step::Prepare
                        && !bar.borrow().status.is_empty()
                    {
                        let said = bar.borrow().status.clone();
                        status.set_text(&said);
                    }
                }
                paint_progress(
                    &progress,
                    &log,
                    &log_view,
                    &queue.borrow(),
                    crate::ui::shell_beats::StatusLine {
                        status: &status,
                        owned: pressed_started
                            && refusal.is_none()
                            && !bar.borrow().status.is_empty(),
                    },
                    bar.borrow()
                        .running
                        .as_ref()
                        .map_or(log.is_expanded(), |run| run.log_expanded),
                );
                if let Some(reason) = refusal {
                    status.set_text(&reason);
                }
                // F4.1: Narrate's own ▶, forwarded last so the opening paint cannot overwrite what the run wrote.
                if pressed_started && run::step(shell.borrow().page) == run::Step::Narrate {
                    let _ = ui::press_narrate_run(&ui::main_window());
                }
                if pressed_started && run::step(shell.borrow().page) == run::Step::Produce {
                    let _ = crate::ui::produce_page::press_produce_run(&ui::main_window());
                }
            })
        };
        let transport = ui::preview_player().transport;
        // F1.1 S1: Prepare refuses before the bar opens, or ⏸/⏹ would show for work that never began.
        let prepare_asked = run::step(shell.borrow().page) == run::Step::Prepare;
        let narrate_asked = run::step(shell.borrow().page) == run::Step::Narrate;
        let produce_asked = run::step(shell.borrow().page) == run::Step::Produce;
        let suggest_asked = run::step(shell.borrow().page) == run::Step::Suggest;
        let live = WINDOW_PAGE.with(
            |WindowPage {
                 play_session: slots,
                 ..
             }| {
                slots
                    .borrow()
                    .last()
                    .map(|held| held.borrow().clone())
                    .unwrap_or_else(|| project.clone())
            },
        );
        // §11 §2 first: its transport answer lands before any page step, so a playing or parked preview is not cut off.
        let has_cut = !crate::ui::window_preview::newest_review_cut()
            .segs
            .is_empty();
        let tab_play = crate::tab_states::play(shell.borrow().page, has_cut, transport);
        // §F0.2 S1: a run under way makes ▶ the pause button, ahead of the page refusals (which would answer PAUSING).
        if bar.borrow().running.is_some() {
            let pressed = bar
                .borrow_mut()
                .press(shell.borrow().page, transport, &live);
            debug_assert!(
                matches!(pressed, run::Pressed::ToggledPause { .. }),
                "a bar with a run under way can only toggle its pause here"
            );
            crate::run_stages::mirror_switches(&bar.borrow());
            paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, transport);
            status.set_text(&bar.borrow().status);
            return;
        }
        match tab_play.0 {
            crate::tab_states::Play::Transport { resume } => {
                // Narrate's preview is the page's own, so the bar's ▶ is the page's ▶.
                if narrate_asked {
                    let _ = crate::ui::narrate_page_transport::press_preview_picture(
                        &ui::main_window(),
                    );
                    return;
                }
                if suggest_asked {
                    let window = ui::main_window();
                    let held = ui::preview_player();
                    let [recording, cut_lit, _review] =
                        crate::tab_states::preview_lits(&crate::cut_screen::Preview {
                            cut_only: held.cut_only,
                            reviewing: held.reviewing,
                        });
                    let lit = if recording {
                        ui::play_recording_button(&window)
                    } else if cut_lit {
                        ui::play_cut_button(&window)
                    } else {
                        ui::review_cuts_button(&window)
                    };
                    if let Some(button) = lit {
                        button.emit_clicked();
                        return;
                    }
                }
                // The face answers the transport this press left, not the one it found.
                let held = ui::preview_player();
                let toggled = run::Transport {
                    playing: resume,
                    started: true,
                };
                ui::set_preview_state(held.cut_only, held.reviewing, toggled);
                paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, toggled);
                return;
            }
            // Refused before the bar opens, so no ⏸ shows; the pages' own gates still run below.
            crate::tab_states::Play::Refused => {
                if let Some(reason) = tab_play.1 {
                    status.set_text(reason);
                    paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, transport);
                    return;
                }
            }
            crate::tab_states::Play::Step(_) => {}
        }
        if prepare_asked {
            if let Some((log, sentence)) = prepare_run::refuse(&live) {
                ui::log_line(&log);
                status.set_text(&sentence);
                paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, transport);
                return;
            }
            if let Some(sentence) = crate::ui::profile_form::refusal(&live) {
                ui::log_line(&format!("!!! {sentence}"));
                status.set_text(&sentence);
                paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, transport);
                return;
            }
        }
        if narrate_asked {
            if let Some(reason) = ui::refuse_narrate_run() {
                status.set_text(&reason);
                paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, transport);
                return;
            }
        }
        // F0.7's second door on Cut: an underived context is derived on a worker with the bar open, then this ▶ is
        // pressed again; that forwarded press is not asked again.
        let forwarded = FORWARDED.with(|cell| cell.replace(false));
        if suggest_asked && !forwarded && !transport.started && bar.borrow().running.is_none() {
            let context = ui::user_context();
            if super::window_policy::derive_owed(&context) {
                if crate::policy::is_empty(&context) {
                    let derived = ui::derive_policy();
                    if !derived.used_defaults {
                        ui::log_line(&format!("policy: {}", derived.status()));
                    }
                } else {
                    let live = crate::ui::window_policy::live_session_policy();
                    let _ = bar
                        .borrow_mut()
                        .press(shell.borrow().page, transport, &project);
                    paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, transport);
                    status.set_text(crate::policy::DERIVING_FIRST);
                    let (bar, play) = (bar.clone(), play.clone());
                    super::background::run(
                        "policy",
                        move || {
                            crate::policy_call::set_live_policy(&live);
                            let mut policy = live.clone();
                            let derived = crate::policy::derive(
                                &mut policy,
                                &context,
                                &mut crate::policy_call::answer,
                            );
                            (policy, derived, context)
                        },
                        move |(policy, derived, context)| {
                            super::window_policy::apply_derivation(policy, derived, &context);
                            if bar.borrow_mut().running.take().is_none() {
                                return;
                            }
                            FORWARDED.with(|cell| cell.set(true));
                            play.emit_clicked();
                        },
                    );
                    return;
                }
            }
        }
        // Read before the call: a borrow inside the condition lives through it, and Suggest may open the run itself.
        let suggest_busy = bar.borrow().running.is_some();
        if suggest_asked
            && crate::ui::cut_suggest_press::on_play(
                &ui::main_window(),
                suggest_busy,
                transport.started,
                |sentence| status.set_text(sentence),
                || paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, transport),
            )
        {
            return;
        }

        if produce_asked {
            // §F4.7: flushed before Produce reads the file; the render gates on `narration.json`.
            crate::ui::narrate_text::flush_owed(&ui::main_window());
            let has_cut = !crate::ui::window_preview::newest_review_cut()
                .segs
                .is_empty();
            if let Some(reason) =
                crate::produce_flow::refuse(bar.borrow().running.is_some(), has_cut)
            {
                status.set_text(reason);
                paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, transport);
                return;
            }
        }

        let pressed = bar
            .borrow_mut()
            .press(shell.borrow().page, transport, &project);
        // S2 stops here: the button's face carries the toggle.
        if let run::Pressed::ToggledTransport { resume } = pressed {
            let held = ui::preview_player();
            let toggled = run::Transport {
                playing: resume,
                started: true,
            };
            ui::set_preview_state(held.cut_only, held.reviewing, toggled);
            paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, toggled);
            return;
        }
        let mut refusal: Option<String> = None;
        let mut derive_on_worker: Option<(String, crate::project::Policy)> = None;
        if matches!(pressed, run::Pressed::Started { .. }) {
            let context = ui::user_context();
            if WINDOW_PAGE
                .with(
                    |WindowPage {
                         policy_trackers: trackers,
                         ..
                     }| trackers.borrow().last().cloned(),
                )
                .is_some_and(|tracker| tracker.borrow().needs_derive(&context))
            {
                // The live model is asked on a worker (§03-shell §1); an empty context asks no model (F0.7 S1).
                if !crate::policy::is_empty(&context) {
                    derive_on_worker =
                        Some((context, crate::ui::window_policy::live_session_policy()));
                } else {
                    let derived = ui::derive_policy();
                    if !derived.used_defaults {
                        ui::log_line(&format!("policy: {}", derived.status()));
                    }
                }
            }
            // F1.12 S2: the Cut step first asks whether `final.txt` was hand-edited since the marks were written.
            if run::step(shell.borrow().page) == run::Step::Suggest {
                let dir = crate::startup::open_dir();
                if let Ok(tree) = layout::Tree::new(&dir) {
                    let sources: Vec<String> = project.talk_paths();
                    if let Some(outcome) = hand_edit::before_cut(&tree, &sources) {
                        for line in &outcome.logs {
                            ui::log_line(line);
                        }
                        if outcome.refused {
                            refusal = Some(
                                outcome
                                    .logs
                                    .last()
                                    .map(|line| {
                                        line.trim_start_matches('!').trim_start().to_string()
                                    })
                                    .unwrap_or_else(|| "the edit was refused".to_string()),
                            );
                        }
                    }
                }
            }
            // 03 §4 "Starts at": the groups' files are laid out on the lengths this run will find.
            crate::ui::source_rows::place_group_files(&crate::ui::session_handle(), true);
            // S3 snapshots the live session: a source added after `build_window` is part of this run.
            let asked = WINDOW_PAGE.with(
                |WindowPage {
                     play_session: s, ..
                 }| {
                    s.borrow()
                        .last()
                        .map(|h| h.borrow().clone())
                        .unwrap_or_else(|| project.clone())
                },
            );
            let snapshot = run::snapshot_sources(&asked);
            runqueue::start_run(
                &mut bar.borrow_mut(),
                &mut queue.borrow_mut(),
                &mut exchange_log.borrow_mut(),
                run::step(shell.borrow().page),
                snapshot,
            );
            crate::ui::run_close::note_started_run(&bar);
            if run::step(shell.borrow().page) != run::Step::Prepare {
                if let Some(bill) = crate::ui::run_bill::line_for(run::step(shell.borrow().page)) {
                    ui::log_line(&bill);
                }
            }
            crate::ui::shell_beats::arm_pulse(&progress, &bar, &queue);
            // F0.5 S2/S3: Prepare's walk runs on a worker; the bar is painted open now and the rest lands as it goes.
            if run::step(shell.borrow().page) == run::Step::Prepare {
                let ask = super::prepare_worker::Ask {
                    asked,
                    derive: derive_on_worker.take(),
                };
                let start_queue = queue.borrow().clone();
                crate::run_stages::mirror_switches(&bar.borrow());
                let on_note = {
                    let queue = queue.clone();
                    let mut counted_at = String::new();
                    move |note: super::prepare_worker::Note| match note {
                        super::prepare_worker::Note::Policy(policy, derived, context) => {
                            super::window_policy::apply_derivation(policy, derived, &context)
                        }
                        super::prepare_worker::Note::Queue(walked, stage) => {
                            *queue.borrow_mut() = walked;
                            if stage != counted_at {
                                counted_at = stage.clone();
                                let session = WINDOW_PAGE.with(
                                    |WindowPage {
                                         play_session: s, ..
                                     }| {
                                        s.borrow().last().map(|h| h.borrow().clone())
                                    },
                                );
                                if let Some(session) = session {
                                    let window = crate::ui::window::main_window();
                                    crate::ui::window::paint_readouts_for(
                                        &window,
                                        &session,
                                        &crate::startup::open_dir(),
                                    );
                                }
                            }
                            // F1.7 S5: a ⏹ inside Describe arms the restart, so ⏹ must know the stage.
                            if stage == "describe" {
                                crate::stop_legs::enter_describe();
                            } else {
                                crate::stop_legs::leave_describe();
                            }
                        }
                    }
                };
                let finish = {
                    let bar = bar.clone();
                    let queue = queue.clone();
                    move |answer: super::prepare_worker::Answer| {
                        crate::stop_legs::leave_describe();
                        let refusal = match answer {
                            super::prepare_worker::Answer::Refused(sentence) => Some(sentence),
                            super::prepare_worker::Answer::Walked(drive, asked) => {
                                crate::run_stages::say_outcome(&drive, ui::log_line);
                                super::prepare_guard::say_ending(
                                    &drive,
                                    &ui::main_window(),
                                    &asked,
                                    &bar,
                                    &queue,
                                );
                                None
                            }
                        };
                        tail(true, refusal);
                    }
                };
                super::background::run_with_notes(
                    "prepare",
                    move |note| super::prepare_worker::work(ask, start_queue, note),
                    on_note,
                    finish,
                );
                paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, transport);
                status.set_text(&bar.borrow().status);
                return;
            }
            // F0.7's second door on Narrate and Produce: derived on a worker, the step's ▶ forwarded once it landed.
            if let Some((context, live)) = derive_on_worker.take() {
                let bar = bar.clone();
                paint_run_bar(play, &stop_, &bar.borrow(), shell.borrow().page, transport);
                status.set_text(&bar.borrow().status);
                super::background::run(
                    "policy",
                    move || {
                        crate::policy_call::set_live_policy(&live);
                        let mut policy = live.clone();
                        let derived = crate::policy::derive(
                            &mut policy,
                            &context,
                            &mut crate::policy_call::answer,
                        );
                        (policy, derived, context)
                    },
                    move |(policy, derived, context)| {
                        super::window_policy::apply_derivation(policy, derived, &context);
                        if bar.borrow().running.is_none() {
                            tail(false, None);
                            return;
                        }
                        let drive = crate::run_stages::Drive::Done { ran: 0 };
                        crate::run_stages::say_outcome(&drive, ui::log_line);
                        tail(true, refusal);
                    },
                );
                return;
            }
            let drive = crate::run_stages::Drive::Done { ran: 0 };
            crate::run_stages::say_outcome(&drive, ui::log_line);
        }
        tail(matches!(pressed, run::Pressed::Started { .. }), refusal);
    });
}

/// ⏹: [`run::RunBar::press_stop`]; `in_describe` is `false` as the shell does not know the stage.
#[allow(clippy::too_many_arguments)] // ⏹ must reach every widget ▶ painted, plus the run's own state
pub(crate) fn wire_stop(
    stop_: &gtk::Button,
    play: &gtk::Button,
    bar: &Rc<RefCell<run::RunBar>>,
    shell: &Rc<RefCell<Shell>>,
    status: &gtk::Label,
    progress: &gtk::ProgressBar,
    log: &gtk::Expander,
    log_view: &gtk::TextView,
    queue: &Rc<RefCell<runqueue::Queue>>,
    procs: &Rc<RefCell<run::Subprocesses>>,
) {
    let bar = bar.clone();
    let shell = shell.clone();
    let status = status.clone();
    let procs = procs.clone();
    let play = play.clone();
    let progress = progress.clone();
    let log = log.clone();
    let log_view = log_view.clone();
    let queue = queue.clone();
    stop_.connect_clicked(move |stop_| {
        if crate::ui::plan_proto_window::takes_stop() {
            return;
        }
        // F4.5 S6: while the Narrate preview runs, ⏹ belongs to the preview: it stops both players.
        if crate::ui::narrate_page::narrate_preview_playing() {
            let said =
                crate::ui::narrate_page::press_preview_stop(&crate::ui::window::main_window());
            paint_run_bar(
                &play,
                stop_,
                &bar.borrow(),
                shell.borrow().page,
                live_transport(),
            );
            status.set_text(&said);
            return;
        }
        let window = crate::ui::window::main_window();
        let transport = ui::preview_player().transport;
        let in_describe = crate::stop_legs::describe_stage();
        let stopped =
            bar.borrow_mut()
                .press_stop(shell.borrow().page, transport, &mut procs.borrow_mut());
        crate::run_stages::mirror_switches(&bar.borrow());
        if let Some(stopped) = crate::stop_legs::stop_page_preview(shell.borrow().page, transport) {
            let held = ui::preview_player();
            ui::set_preview_state(held.cut_only, false, stopped);
            if held.reviewing {
                crate::ui::cut_review_play::clear();
            }
            crate::ui::cut_cut_play::pause_media();
            crate::ui::cut_record_play::paint_transport(&window);
        }
        // S5: a stop inside Describe arms the next Prepare run to start over.
        if in_describe {
            crate::stop_legs::arm_describe_restart();
        }
        // S3/S4: report what is still on the wire; the 200 ms wait is a worker's (§03-shell §1).
        crate::ui::background::run(
            "stop",
            || {
                crate::cancel_leg::report_abandoned(std::time::Duration::from_millis(200));
            },
            |()| {},
        );
        // S3's kill: drain-and-signal, so nothing is killed twice.
        crate::stop_legs::stop_registered(&mut procs.borrow_mut());
        crate::stop_legs::signal(&crate::run_stages::take_running_children());
        crate::ui::shell_beats::stop_pulse();
        paint_run_bar(
            &play,
            stop_,
            &bar.borrow(),
            shell.borrow().page,
            live_transport(),
        );
        // §F4.1 S7: on Narrate the stage's own ending outranks the generic STOPPING.
        let narrate_stage = run::step(shell.borrow().page) == run::Step::Narrate;
        let stage_status = narrate_stage.then(|| {
            crate::narrate_run::stopped_status(if ui::narrate_wrote() {
                crate::narrate_run::JOB_SPEAKING
            } else {
                crate::narrate_run::JOB_NARRATION
            })
        });
        // Only write a sentence when there is one: S2's "nothing more" must not blank the status.
        if matches!(stopped, run::Stopped::RunStopped { .. }) {
            crate::ui::window_logs::log_line(run::STOP_LOGGED);
            if let Some(stage) = stage_status.as_deref() {
                status.set_text(stage);
            } else {
                status.set_text(stopped.status());
            }
        } else if !stopped.status().is_empty() {
            status.set_text(stopped.status());
        }
        paint_progress(
            &progress,
            &log,
            &log_view,
            &queue.borrow(),
            crate::ui::shell_beats::StatusLine {
                status: &status,
                owned: false,
            }, // nothing repaints over "stopping…"
            bar.borrow()
                .running
                .as_ref()
                .map_or(log.is_expanded(), |run| run.log_expanded),
        );
    });
}
pub(crate) fn wire_play_recording(button: &gtk::Button, window: &adw::ApplicationWindow) {
    let window = window.clone();
    button.connect_clicked(move |_| {
        let runs = crate::ui::cut_record_play::runs_now();
        let pressed = ui::press_play_recording(&window, &runs);
        crate::ui::cut_record_play::after_press(&window, &pressed);
    });
}
pub(crate) fn wire_preview_volume(scale: &gtk::Scale) {
    scale.connect_value_changed(move |slider| {
        ui::set_preview_volume(slider.value());
    });
}
pub(crate) fn wire_play_cut(button: &gtk::Button, window: &adw::ApplicationWindow) {
    let window = window.clone();
    button.connect_clicked(move |_| {
        // F2.10 S3: ▶ releases a watched row from the same cut the page drew.
        let _ = ui::press_play_cut(&window, &ui::newest_review_cut());
        crate::ui::cut_record_play::paint_transport(&window);
    });
}

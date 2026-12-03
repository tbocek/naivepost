//! A dev tool, not a check: replays Prepare's join pass and the words cut on a copy of a real project, so a change
//! can be scored against the cut the person made by hand. Runs only with `NAIVEPOST_REPLAY=<dir>` holding
//! `<name>.naivepost` (the copy) and `config/naivepost/llm.conf` (the server to ask); writes `replay_cut.json` and
//! `replay.log` there. Never point it at the person's own project: the pass rewrites its transcript files.

use naivepost::cut::{Cut, Seg};
use naivepost::layout::Tree;
use naivepost::project::MarkingPass;

#[test]
fn replay_the_join_pass_and_the_words_cut_on_a_project_copy() {
    let Ok(dir) = std::env::var("NAIVEPOST_REPLAY") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    unsafe { std::env::set_var("XDG_CONFIG_HOME", dir.join("config")) };
    let session = std::fs::read_dir(&dir)
        .expect("the replay folder")
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "naivepost"))
        .expect("a .naivepost copy in the replay folder");
    let tree = Tree::new(&session).expect("a project");
    let project = naivepost::project::load(&session).expect("its naivepost.json");
    let mut log: Vec<String> = Vec::new();
    if std::env::var("NAIVEPOST_REPLAY_SKIP_JOINS").is_err() {
        let lines = naivepost::joins::press_joins(
            &tree,
            &project,
            MarkingPass::Joins,
            &mut |_, _| {},
            &mut |line| eprintln!("{line}"),
        );
        log.extend(lines);
    }
    // Every recording whole, as the Cut page lays them out, so the cut is built over all of them.
    let starts = naivepost::group_time::placement(&project);
    let segs: Vec<Seg> = project
        .sources
        .iter()
        .zip(starts)
        .filter(|(source, _)| source.footage)
        .filter_map(|(source, start)| {
            let file = session
                .join("sources")
                .join(source.path.rsplit('/').next().unwrap_or(&source.path));
            let out = std::process::Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "format=duration",
                    "-of",
                    "csv=p=0",
                ])
                .arg(&file)
                .output()
                .ok()?;
            let seconds: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
            Some(Seg {
                s: start,
                e: start + seconds,
                ..Seg::default()
            })
        })
        .collect();
    let recordings: Vec<naivepost::timeline::Recording> = project
        .sources
        .iter()
        .filter(|source| source.footage)
        .zip(&segs)
        .map(|(source, seg)| {
            let name = source.path.rsplit('/').next().unwrap_or(&source.path);
            naivepost::timeline::Recording {
                base: name
                    .rsplit_once('.')
                    .map_or(name, |(stem, _)| stem)
                    .to_string(),
                start: seg.s,
                end: seg.e,
            }
        })
        .collect();
    naivepost::ui::hold_on_this_thread(recordings);
    let cut = Cut {
        segs,
        ..Cut::default()
    };
    let computed = naivepost::cut_suggest_words_run::compute(&tree, &project, &cut);
    log.push(computed.log.clone());
    log.push(computed.status.clone());
    let kept: Vec<serde_json::Value> = computed
        .segs
        .iter()
        .map(|(s, e)| serde_json::json!({"s": s, "e": e}))
        .collect();
    let breathed: Vec<serde_json::Value> = computed
        .breathed
        .iter()
        .map(|(s, e)| serde_json::json!({"s": s, "e": e}))
        .collect();
    std::fs::write(
        dir.join("replay_cut.json"),
        serde_json::to_string_pretty(&serde_json::json!({"segs": kept, "breathed": breathed}))
            .unwrap(),
    )
    .expect("replay_cut.json written");
    std::fs::write(dir.join("replay.log"), log.join("\n")).expect("replay.log written");
}

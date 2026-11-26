// F2.14 S1: the Cut page's ▶ refuses before the bar opens, in the fixed order busy, hand edits, no session timeline,
// the word gate; each case makes every cause true but the one answered. No case reads a real session folder.

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use naivepost::cut::Cut;
use naivepost::cut_suggest_words::WORDS_NEEDED;
use naivepost::layout::Tree;
use naivepost::shell::Page;
use naivepost::suggest;
use naivepost::textfmt::{self, Retake};
use naivepost::ui;
use naivepost::ui::cut_suggest_land;

use crate::common;
use common::{fixture_dir, settle, status_text, temp_dir};

static RAN_ORDER: AtomicBool = AtomicBool::new(false);
static RAN_PASSES: AtomicBool = AtomicBool::new(false);

/// A project folder with nothing in it: no `session.txt`, no marks, no words.
struct Project {
    root: std::path::PathBuf,
    tree: Tree,
}

impl Project {
    fn fresh(tag: &str) -> Self {
        let root = temp_dir(tag);
        std::fs::create_dir_all(&root).expect("create the throwaway root");
        let dir = root.join(format!("{tag}.naivepost"));
        std::fs::create_dir_all(&dir).expect("create the fixture project");
        let tree = Tree::new(&dir).expect("a .naivepost folder is a project");
        // `Tree::new` creates no folders, so each file a refusal looks for needs its parent made here.
        std::fs::create_dir_all(self_tree_parent_of_session(&tree)).expect("the transcript folder");
        std::fs::create_dir_all(tree.prepare_dir()).expect("the prepare folder");
        Self { root, tree }
    }

    /// Its presence is what "there is a timeline" means (§04's resume marker).
    fn with_timeline(self) -> Self {
        std::fs::write(self.tree.session_txt(), "0:00 hello\n").expect("write session.txt");
        self
    }

    /// A hand edit: `final.txt` newer than `retakes.tsv`.
    fn with_hand_edits(self) -> Self {
        let marks = vec![Retake {
            s: 1.0,
            e: 2.0,
            again: 0.0,
            to: 2.0,
            text: String::new(),
            whole: String::new(),
        }];
        textfmt::write_retakes(&marks, &self.tree.retakes_tsv()).expect("write retakes.tsv");
        // Compared on mtimes: the marks must be the older file.
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(self.tree.final_txt(), "hello world\n").expect("write final.txt");
        self
    }

    fn with_words(self) -> Self {
        let doc = naivepost::requests::WordsDoc {
            text: "hello".to_string(),
            words: vec![naivepost::requests::Word {
                word: "hello".to_string(),
                start_sample: 16000,
                end_sample: 20800,
            }],
        };
        naivepost::requests::write_words(&self.tree, "cam0", &doc).expect("write words.json");
        naivepost::requests::write_aligned(
            &self.tree,
            "cam0",
            &naivepost::requests::AlignedDoc {
                words: doc.words.clone(),
            },
        )
        .expect("write words.aligned.json");
        self
    }
}

fn self_tree_parent_of_session(tree: &Tree) -> std::path::PathBuf {
    tree.session_txt()
        .parent()
        .expect("session.txt sits in a folder")
        .to_path_buf()
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

static RAN_REFUSED_PRESS: AtomicBool = AtomicBool::new(false);
static RAN_ALL: AtomicBool = AtomicBool::new(false);

fn refuse(busy: bool) -> Option<String> {
    cut_suggest_land::refuse_suggest_run(busy)
}

fn checks(app: &adw::Application) {
    let model = naivepost::project::load(&fixture_dir()).expect("fixture loads");
    let window = ui::build_window(app, &model, "Prepare");
    window.present();
    ui::tab_button(&window, Page::Cut)
        .expect("the shell has a Cut tab")
        .emit_clicked();
    assert_eq!(ui::state(&window).page, Page::Cut);
    // The page shows cam0's footage, so the word gate reads cam0's files.
    ui::seed_review_cut(&Cut {
        segs: vec![naivepost::cut::Seg {
            s: 0.0,
            e: 30.0,
            cam: 0,
            ..Default::default()
        }],
        ..Default::default()
    });
    settle();

    // Every cause true: busy answers, as a run under way may be about to write the missing timeline.
    let everything = Project::fresh("all").with_timeline().with_hand_edits();
    cut_suggest_land::point_session_at(Some(everything.tree.clone()));
    assert_eq!(
        refuse(true).as_deref(),
        Some(suggest::BUSY),
        "busy beats every other refusal"
    );

    let edited = Project::fresh("edits")
        .with_timeline()
        .with_words()
        .with_hand_edits();
    cut_suggest_land::point_session_at(Some(edited.tree.clone()));
    assert_eq!(
        refuse(false).as_deref(),
        Some(suggest::HAND_EDITS),
        "hand edits beat the word gate"
    );

    // No timeline third: words missing too, but §S1 answers Describe first.
    let no_timeline = Project::fresh("notimeline");
    cut_suggest_land::point_session_at(Some(no_timeline.tree.clone()));
    assert_eq!(
        refuse(false).as_deref(),
        Some(suggest::NO_TIMELINE),
        "no timeline beats the word gate"
    );

    // The word gate last, and verbatim: timeline present, no hand edits, no words.
    let no_words = Project::fresh("nowords").with_timeline();
    cut_suggest_land::point_session_at(Some(no_words.tree.clone()));
    assert_eq!(
        refuse(false).as_deref(),
        Some(WORDS_NEEDED),
        "the word-gate sentence is the module's own, unaltered"
    );
    RAN_ORDER.store(true, Ordering::SeqCst);

    let good = Project::fresh("good").with_timeline().with_words();
    cut_suggest_land::point_session_at(Some(good.tree.clone()));
    assert_eq!(refuse(false), None, "a ready session gets no refusal");
    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_by_name::<()>("clicked", &[]);
    // Suggest asks on a worker (§03-shell §1): the press lands when it answers.
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the suggest workers answered"
    );
    settle();
    RAN_PASSES.store(true, Ordering::SeqCst);

    // A refused press paints the sentence on the status line and leaves the bar showing ▶.
    cut_suggest_land::point_session_at(Some(no_words.tree.clone()));
    ui::play_button(&window)
        .expect("the run bar has a ▶")
        .emit_by_name::<()>("clicked", &[]);
    assert!(
        naivepost::ui::background::settle_for_test(std::time::Duration::from_secs(60)),
        "the suggest workers answered"
    );
    settle();
    assert_eq!(
        status_text(&window),
        WORDS_NEEDED,
        "the refused press prints the word-gate sentence"
    );
    RAN_REFUSED_PRESS.store(true, Ordering::SeqCst);

    cut_suggest_land::point_session_at(None);
    window.close();
}

#[test]
fn f2_14_s1_the_refusals_come_in_the_flowcharts_order() {
    common::pin_private_cwd();
    run_once();
    assert!(
        RAN_ORDER.load(Ordering::SeqCst),
        "the order check never ran"
    );
    assert!(
        RAN_PASSES.load(Ordering::SeqCst),
        "the pass-through check never ran"
    );
    assert!(
        RAN_REFUSED_PRESS.load(Ordering::SeqCst),
        "the refused-press check never ran"
    );
    assert!(RAN_ALL.load(Ordering::SeqCst), "the round never ran");
}

fn run_once() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.connect_activate(|app| {
            checks(app);
            RAN_ALL.store(true, Ordering::SeqCst);
            app.quit();
        });
        app.run_with_args::<String>(&[]);
    });
}

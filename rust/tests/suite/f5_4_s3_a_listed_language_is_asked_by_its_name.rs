//! F5.4 S3: a subtitle language from Settings' list (`SUBTITLE_LANGUAGES`, code:tag:name) is asked for by the
//! list's name, as a prompt reads a language; only a code nobody names is sent as it stands. (First rewrite: only
//! the built-in three had names, so a listed `pl:pol:Polish` was asked for as "pl".)
//!
//! A file of its own: it sets this process's settings folder.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use naivepost::produce_subtitles as subs;
use naivepost::{produce_translate, roles, settings};

use crate::common;

#[test]
fn f5_4_s3_a_language_from_the_settings_list_is_asked_for_by_its_name() {
    let home = common::temp_dir_tagged("listed-language");
    // SAFETY: this file's one test is the only thread of its process that reads the environment.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &home);
        std::env::set_var("XDG_DATA_HOME", &home);
    }
    let paths = settings::from_environment().expect("a settings folder of this test's own");
    let mut conf = settings::Conf::default();
    conf.subtitle_languages = "en:eng:English,pl:pol:Polish".into();
    settings::save(&paths, &conf).expect("the settings file is written");

    let cues = vec![subs::Cue {
        s: 0.0,
        e: 2.0,
        text: "hello".into(),
        pos: String::new(),
    }];
    let asked = Rc::new(RefCell::new(Vec::new()));
    let heard = asked.clone();
    produce_translate::track(
        &cues,
        "en",
        &["pl".to_string()],
        &move |request: &str, numbers: &[usize]| {
            heard.borrow_mut().push(request.to_string());
            Ok(numbers
                .iter()
                .map(|number| (*number, "cześć".to_string()))
                .collect::<BTreeMap<_, _>>())
        },
        |_| {},
    );
    let asked = asked.borrow().clone();
    assert!(
        asked
            .first()
            .is_some_and(|request| request.contains("Polish")),
        "the translation is asked for in the list's own name: {asked:?}"
    );
    assert_eq!(roles::language_name("pl"), "Polish");
    // The built-in three keep their names, and a code nobody names is said as it stands.
    assert_eq!(roles::language_name("de"), "German");
    assert_eq!(roles::language_name("xx"), "xx");
    let _ = std::fs::remove_dir_all(&home);
}

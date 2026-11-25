//! Review Prepare #11: a Prepare asks the audio server for its model list once a stretch, not once a recording, and
//! says a refusal every recording would repeat once (first rewrite: 132 model-list requests in one Prepare of 10-api,
//! 2026-11-22, and the aligner warning once per recording).

#[test]
fn f1_5_the_model_list_answers_every_recording_of_a_stretch() {
    let audio = crate::common::Fake::start(vec![
        r#"{"data":[{"id":"qwen3-asr","task":"asr"},{"id":"qwen3-aligner","task":"align"}]}"#,
    ]);
    let root = crate::common::temp_dir_tagged("model-list-once");
    let paths = naivepost::settings::Paths {
        config_dir: root.join("config/naivepost"),
        data_dir: root.join("data/naivepost"),
    };
    let mut conf = naivepost::settings::Conf::default();
    conf.audio_server = audio.url();
    naivepost::settings::save(&paths, &conf).expect("the settings");
    std::env::remove_var("AUDIOCPP_SERVER");
    for _recording in 0..3 {
        let models =
            naivepost::audio_task::catalog_for_run(&None, &paths, "align").expect("the model list");
        assert!(models.iter().any(|model| model.id == "qwen3-aligner"));
    }
    assert_eq!(
        audio
            .seen()
            .iter()
            .filter(|seen| seen.path.contains("/v1/models"))
            .count(),
        1,
        "three recordings, one model-list request"
    );

    let refusal = "!!! align: http://x does not serve \"y\" for alignment -- cut points come off the waveform (test)";
    assert!(
        naivepost::audio_task::first_saying(refusal),
        "said the first time"
    );
    assert!(
        !naivepost::audio_task::first_saying(refusal),
        "not again for the next recording"
    );
    let _ = std::fs::remove_dir_all(&root);
}

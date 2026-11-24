// F5.4 S3 / §09 §2 S8: a translation no answer reached is said once, with its reason, and the server is not asked
// again, not as "missing lines" and not for the batches or languages after it; the untranslated lines keep their
// original text. First rewrite: the reason was dropped, the batch re-asked as "came back missing line 1…150", and
// every later batch and language dialled the same dead server.

use naivepost::produce_subtitles as subs;

#[test]
fn f5_4_a_dead_translation_server_is_asked_once() {
    let cues: Vec<subs::Cue> = (0..300)
        .map(|n| subs::Cue {
            s: f64::from(n),
            e: f64::from(n) + 0.9,
            text: format!("line {n}"),
            pos: String::new(),
        })
        .collect();
    let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = asked.clone();
    let ask = move |_message: &str,
                    _numbers: &[usize]|
          -> Result<std::collections::BTreeMap<usize, String>, String> {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err("llm (http://127.0.0.1:9) is not answering".to_string())
    };
    let mut lines: Vec<String> = Vec::new();
    let tracks = naivepost::produce_translate::track(
        &cues,
        "en",
        &["de".to_string(), "fr".to_string()],
        &ask,
        |line| lines.push(line.to_string()),
    );
    assert_eq!(
        asked.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "one ask, then no more: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("is not answering"))
            .count(),
        1,
        "the server's fault said once, with its reason: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("came back missing")),
        "{lines:?}"
    );
    assert_eq!(tracks.len(), 2, "both tracks still go out");
    assert_eq!(
        tracks[0].cues[0].text, "line 0",
        "with the original text where nothing came back"
    );
}

// §04 F1.15: a video given another recording's sound (or taken off it) is transcribed again, and everything made from
// its old transcript goes with it, the fixer's copies and their subtitles included. First rewrite: the fixed copies
// stayed, so the merge read the old conversation beside the new one and `session.tsv` held it three times.

#[test]
fn f1_15_forgetting_a_transcript_takes_the_fixed_copies_too() {
    let root = crate::common::temp_dir("forget-fixed");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).unwrap();
    let tree = naivepost::layout::Tree::new(&session).unwrap();
    let base = "cam2";
    let files = [
        tree.transcript_tsv(base),
        tree.words_json(base),
        tree.transcript_fixed_tsv(base),
        tree.commentary_fixed_tsv(base),
        tree.subtitles_srt(base),
    ];
    for file in &files {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "old words").unwrap();
    }
    naivepost::sync_sound::forget_transcript(&tree, base);
    for file in &files {
        assert!(
            !file.exists(),
            "{} is made again under the new sound",
            file.display()
        );
    }
}

// §04 F1.7 S2: a chunk's EVENT rows take the seconds they cover. After a changed scene pick the chunks start on other
// frames, so an earlier run's rows for those seconds are replaced, never kept beside the new ones. First rewrite: the
// rows were appended, so `events.tsv` held two rows for every second it was described twice.

#[test]
fn f1_7_rows_for_seconds_already_logged_replace_them() {
    let root = crate::common::temp_dir("describe-twice");
    let session = root.join("session.naivepost");
    std::fs::create_dir_all(&session).unwrap();
    let tree = naivepost::layout::Tree::new(&session).unwrap();
    let lane = "cam";
    // The first run, chunked at 0 and 4.
    naivepost::describe::write_chunk(
        &tree,
        lane,
        &[
            "0.00\t2.00\tthe slide".into(),
            "2.00\t4.00\tthe slide, calm".into(),
        ],
        None,
    )
    .unwrap();
    naivepost::describe::write_chunk(&tree, lane, &["4.00\t8.00\tthe browser".into()], None)
        .unwrap();
    // A later run with another scene pick: one chunk from 1.0 to 5.0.
    naivepost::describe::write_chunk(
        &tree,
        lane,
        &[
            "1.00\t3.00\ta new slide".into(),
            "3.00\t5.00\tthe new slide, calm".into(),
        ],
        None,
    )
    .unwrap();
    let text = std::fs::read_to_string(tree.events_tsv(lane)).unwrap();
    let starts: Vec<&str> = text
        .lines()
        .map(|line| line.split('\t').next().unwrap())
        .collect();
    assert_eq!(
        starts,
        vec!["0.00", "1.00", "3.00"],
        "the rows inside the new chunk's seconds are replaced, the ones outside kept, in time order: {text}"
    );
}

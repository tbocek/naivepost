//! §05 F2.10 camera follow: only a camera's own footage follows who speaks; an insert laid over the footage shows its
//! file throughout and is left whole, and the tally counts footage only. First rewrite: it was cut at every switch.

use naivepost::cut::Seg;
use naivepost::cut_follow::{apply, tally, Switch};

#[test]
fn f2_10_camera_follow_leaves_an_insert_whole() {
    let segs = vec![
        Seg {
            s: 0.0,
            e: 30.0,
            cam: 0,
            ..Default::default()
        },
        Seg {
            s: 30.0,
            e: 60.0,
            cam: 0,
            ins: "project:assets/sting.mp4".into(),
            ..Default::default()
        },
    ];
    let switches = vec![Switch { at: 15.0, row: 1 }, Switch { at: 45.0, row: 0 }];
    let landed = apply(&segs, &switches, &|_, _, _| true);
    let inserts: Vec<&Seg> = landed.iter().filter(|seg| !seg.ins.is_empty()).collect();
    assert_eq!(inserts.len(), 1, "the insert stays one piece: {landed:?}");
    assert_eq!((inserts[0].s, inserts[0].e), (30.0, 60.0));
    let (_, shown) = tally(&landed);
    let total: f64 = shown.iter().map(|(_, seconds)| seconds).sum();
    assert!(
        (total - 30.0).abs() < 1e-9,
        "the tally counts the footage's 30 s: {shown:?}"
    );
}

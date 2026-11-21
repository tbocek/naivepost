//! §05 F2.9 S2: footage pasted at the line goes in as Insert's cards do: the scene the line stands in splits there,
//! and the scenes stay in time order. First rewrite: the copy went on the end of the list, unsorted and unsplit, so
//! ▶✂✂ counted a join that was not one.

use naivepost::cut::{Cut, Seg};
use naivepost::cut_copy::{self, Hand};
use naivepost::cut_select::Scope;

#[test]
fn f2_9_s2_a_pasted_copy_splices_its_scene() {
    let mut cut = Cut {
        segs: vec![
            Seg {
                s: 0.0,
                e: 20.0,
                ..Default::default()
            },
            Seg {
                s: 30.0,
                e: 50.0,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut hand = Some(Hand {
        from: 32.0,
        length: 4.0,
        scope: Scope::Footage { row: 0 },
    });
    cut_copy::paste(&mut cut, &mut hand, Some(10.0), "", 0.0, &[]).expect("the paste landed");
    let starts: Vec<(f64, f64, bool)> = cut
        .segs
        .iter()
        .map(|seg| (seg.s, seg.e, seg.is_insert()))
        .collect();
    assert_eq!(
        starts,
        vec![
            (0.0, 10.0, false),
            (10.0, 10.0, true),
            (10.0, 20.0, false),
            (30.0, 50.0, false)
        ],
        "split at the line, the copy between the halves, in time order"
    );
}

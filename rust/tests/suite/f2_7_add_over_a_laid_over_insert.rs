//! §05 F2.7: ＋ Add over seconds an insert is laid over keeps footage there: the insert gives way over the band and
//! no two segments cover one second. A spliced card stands. First rewrite: the insert stood under the new scene.

use naivepost::cut::Seg;
use naivepost::cut_select::{Scope, Selection};
use naivepost::cut_verbs::{self, Outcome};

#[test]
fn f2_7_add_over_a_laid_over_insert() {
    let segs = vec![
        Seg {
            s: 0.0,
            e: 10.0,
            ..Default::default()
        },
        Seg {
            s: 10.0,
            e: 20.0,
            ins: "project:assets/logo.mp4".into(),
            ..Default::default()
        },
        Seg {
            s: 20.0,
            e: 20.0,
            ins: "project:assets/card.svg".into(),
            dur: 3.0,
            ..Default::default()
        },
        Seg {
            s: 20.0,
            e: 30.0,
            ..Default::default()
        },
    ];
    let band = Selection {
        start: 12.0,
        end: 16.0,
        scope: Scope::Footage { row: 0 },
    };
    let Outcome::Applied { segs: out, .. } = cut_verbs::add(Some(&band), &segs, &[]) else {
        panic!("the add went through");
    };
    let mut spans: Vec<(f64, f64)> = out
        .iter()
        .filter(|seg| seg.e > seg.s)
        .map(|seg| (seg.s, seg.e))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    for pair in spans.windows(2) {
        assert!(
            pair[0].1 <= pair[1].0 + 1e-9,
            "no second covered twice: {spans:?}"
        );
    }
    assert!(
        out.iter()
            .any(|seg| seg.ins.is_empty() && seg.s == 12.0 && seg.e == 16.0),
        "{out:?}"
    );
    assert!(
        out.iter().any(|seg| seg.ins.ends_with("card.svg")),
        "the spliced card stands"
    );
    assert!(
        out.iter()
            .any(|seg| seg.ins.ends_with("logo.mp4") && seg.e <= 12.0)
            && out
                .iter()
                .any(|seg| seg.ins.ends_with("logo.mp4") && seg.s >= 16.0),
        "the insert keeps its seconds either side: {out:?}"
    );
}

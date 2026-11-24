//! §09 §4 (F6.3 S2): the line a queued step says names the steps as they call themselves, each once, never the
//! gate's per-ask ids. First rewrite: "narrate#41: waiting for llm -- busy with publish#40, publish#42".

use naivepost::llm_liveness as live;

#[test]
fn f6_3_s2_the_wait_line_names_steps_not_queue_ids() {
    let mut gate = live::Gate::new("llm", 2);
    assert_eq!(gate.acquire("publish#40"), live::Acquisition::Taken);
    assert_eq!(gate.acquire("publish#42"), live::Acquisition::Taken);
    assert_eq!(
        gate.acquire("narrate#41"),
        live::Acquisition::Waiting {
            log: ">>> narrate: waiting for llm -- busy with publish".to_string()
        }
    );
}

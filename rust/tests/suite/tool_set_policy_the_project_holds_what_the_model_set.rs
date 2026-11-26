//! tool:set_policy end to end (§00): after a live derivation, a hand-set value in `naivepost.json` is replaced by
//! the model's, and a field nobody proposed keeps its shipped default with `source: "default"`.

use crate::suite::policy_live_harness as harness;

use harness::*;
use naivepost::project::{self, Field, MarkingPass, Origin, Project};

/// Nothing asserts about it, but a real `set_policy` argument carries one.
const BECAUSE: &str = "the speaker read a script and restarted after every stumble";

/// A `naivepost.json` holding a hand-set `markingPass`, saved through `project::save`.
fn session_with_hand_set_marking(tag: &str) -> Fixture {
    let fixture = fixture(tag);
    let mut project = Project {
        context: fixture.context.clone(),
        ..Project::default()
    };
    project.policy.marking_pass = Field {
        value: MarkingPass::Retakes,
        origin: Origin::User,
        because: None,
    };
    project::save(&project, &fixture.session).expect("the project file is written");
    fixture
}

#[test]
fn tool_set_policy_a_derived_value_is_what_naivepost_json_holds_afterwards() {
    let fixture = session_with_hand_set_marking("jsonhold");
    let llm = FakeLlm::start(vec![set_policy("markingPass", "joins", BECAUSE)]);
    point_at(&llm.url());

    // Reads the starting policy off the session's file, dials the fake, and lets `policy::derive` apply it.
    let run = derive_lively(&fixture, &fixture.context);

    let project = Project {
        context: fixture.context.clone(),
        policy: run.policy.clone(),
        ..Project::default()
    };
    project::save(&project, &fixture.session).expect("the derived policy is saved");
    let loaded = project::load(&fixture.session).expect("the project loads back");
    assert_eq!(
        loaded.policy.marking_pass.value,
        MarkingPass::Joins,
        "the derived value replaced the hand-set one that was on disk"
    );
    let on_disk = serde_json::to_value(&loaded.policy).expect("a Policy serialises");
    assert_eq!(on_disk["markingPass"]["value"].as_str(), Some("joins"));
    // Nobody spoke to `cutMode`: the shipped default stands, marked as such.
    assert_eq!(
        loaded.policy.cut_mode.value,
        naivepost::project::CutMode::Model,
        "an untouched field keeps §10's default"
    );
    assert_eq!(
        on_disk["cutMode"]["source"].as_str(),
        Some("default"),
        "{on_disk}"
    );
}

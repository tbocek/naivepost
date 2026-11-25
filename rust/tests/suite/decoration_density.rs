//! P.policy.decorationDensity — how many decorations the effects pass is asked for: wording the model reads
//! ("three or four per five minutes", §10), not a number the app multiplies anything by (F3.11).

use std::path::Path;

use crate::common::params::{self, Family};
use naivepost::cut_effects_pass::{self as fx};
use naivepost::prompts;

fn shipped_effects() -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("spec")
        // `shipped_file` answers relative to the spec root.
        .join(prompts::shipped_file("effects").expect("effects has a shipped file"));
    std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file:?}: {e}"))
}

#[test]
fn p_policy_decorationdensity_three_or_four_per_five_minutes() {
    assert_eq!(fx::DENSITY_PER_FIVE_MINUTES, (3, 4));
    assert_eq!(fx::FIVE_MINUTES_SECONDS, 300.0);
    assert!(
        fx::DENSITY_GUIDE.contains("three or four"),
        "{}",
        fx::DENSITY_GUIDE
    );
    assert!(
        fx::DENSITY_GUIDE.contains("five minutes"),
        "{}",
        fx::DENSITY_GUIDE
    );
}

#[test]
fn p_policy_decorationdensity_the_guide_is_the_shipped_effects_prompt() {
    let shipped = shipped_effects();
    assert!(
        shipped.contains("At most three or four across five minutes of finished video"),
        "the shipped prompt no longer says the default §10 records"
    );
    assert!(
        shipped.contains(fx::DENSITY_GUIDE),
        "DENSITY_GUIDE is not a clause of prompts/effects.md: {}",
        fx::DENSITY_GUIDE
    );
}

#[test]
fn p_policy_decorationdensity_the_band_scales_with_the_edit() {
    assert_eq!(fx::expected_decorations(300.0), (3, 4));
    assert_eq!(fx::expected_decorations(600.0), (6, 8));
    // The prompt's own sentence ends "Not one on every clip, and not none".
    assert_eq!(fx::expected_decorations(60.0), (1, 1));
    assert_eq!(
        fx::expected_decorations(1.0).0,
        1,
        "never zero while there is a picture"
    );
    assert_eq!(fx::expected_decorations(0.0), (0, 0));
    assert_eq!(fx::expected_decorations(-5.0), (0, 0));
    for seconds in [30.0, 90.0, 300.0, 450.0, 1800.0] {
        let (low, high) = fx::expected_decorations(seconds);
        assert!(low <= high, "{seconds} s gives {low} > {high}");
    }
}

#[test]
fn p_policy_decorationdensity_the_cap_not_the_guide_bounds_a_reply() {
    assert!(fx::above_density_guide(12, 300.0));
    assert!(fx::effect_cap_allows(12), "the guide must not trim an edit");
    assert!(fx::effect_cap_allows(fx::MAX_PROPOSED_EFFECTS));
    assert!(!fx::effect_cap_allows(fx::MAX_PROPOSED_EFFECTS + 1));
    assert!(!fx::above_density_guide(4, 300.0));
    assert!(fx::above_density_guide(5, 300.0));
}

#[test]
fn p_policy_decorationdensity_the_context_outranks_the_default() {
    let shipped = shipped_effects();
    assert!(
        shipped.contains("The USER CONTEXT outranks this"),
        "prompt changed shape"
    );
    assert!(
        shipped.contains("Asked for more, write more"),
        "prompt changed shape"
    );
    // Fifty is far over the band for five minutes, yet nothing refuses them.
    assert!(fx::above_density_guide(50, 300.0));
    assert!(
        fx::effect_cap_allows(50),
        "the density must not act as a cap"
    );
}

#[test]
fn p_policy_decorationdensity_row_points_at_the_prompt_clause() {
    assert_eq!(params::family("P.policy.decorationDensity"), Family::Policy);
    // The catalogue carries the id once, pointing at the constants that hold the prompt's own clause.
    let rows = params::prepare()
        .into_iter()
        .chain(params::cut())
        .chain(params::effects())
        .chain(crate::common::params_narrate::rows())
        .chain(params::produce())
        .filter(|row| row.id == "P.policy.decorationDensity")
        .collect::<Vec<_>>();
    assert_eq!(
        rows.len(),
        1,
        "§10's decorationDensity row must be catalogued once"
    );
    assert_eq!(rows[0].from, "cut_effects_pass::DENSITY_GUIDE");
    assert!(
        rows[0].spelled.contains("three or four"),
        "{}",
        rows[0].spelled
    );
    assert!(
        rows[0].spelled.contains("five minutes"),
        "{}",
        rows[0].spelled
    );
    assert_eq!(fx::DENSITY_PER_FIVE_MINUTES, (3, 4));
    assert!(fx::DENSITY_GUIDE.contains("three or four"));
    assert!(fx::DENSITY_GUIDE.contains("five minutes"));
}

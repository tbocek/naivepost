// §03 Profiles S9: saving a profile applies to the project only the Produce rows the profile changed; a row it still
// says as it did leaves the project's own value, which the person may have set on the Produce page. First rewrite:
// every row was applied again on any profile save, resetting the project's encoder edits.

use naivepost::ui::profile_form::changed_rows;

fn rows(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn s9_only_the_rows_the_profile_changed_reach_the_project() {
    let seen = "Preset: veryslow\nQuality (CRF): 24\nTranslate: English, German\n";
    let now = rows(&[
        ("Preset", "veryslow"),
        ("Quality (CRF)", "20"),
        ("Translate", "English, German"),
        ("Codec", "h265"),
    ]);
    assert_eq!(
        changed_rows(seen, &now),
        rows(&[("Quality (CRF)", "20"), ("Codec", "h265")]),
        "the changed row and the new one; the rows said as before keep the project's own values"
    );
}

#[test]
fn s9_a_project_following_the_profile_for_the_first_time_takes_every_row() {
    let now = rows(&[("Preset", "veryslow"), ("Codec", "h264")]);
    assert_eq!(changed_rows("", &now), now);
}

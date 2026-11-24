// F5.6 / §08: when a Produce run lands, the upload text it wrote replaces a page field only where the field still
// stands as it did at the press; an edit the person made while the run went is kept. First rewrite: every field the
// run wrote replaced the page's, so a description typed during a 10-minute render was lost when it finished.

use naivepost::ui::produce_page_run::landed_text;

#[test]
fn f5_6_an_edit_made_while_the_run_went_is_kept() {
    assert_eq!(
        landed_text(Some("old title"), "my new title", "the model's title"),
        "my new title",
        "changed since the press: the person's"
    );
}

#[test]
fn f5_6_an_untouched_field_takes_the_run_s_answer() {
    assert_eq!(
        landed_text(Some("old title"), "old title", "the model's title"),
        "the model's title"
    );
    assert_eq!(
        landed_text(None, "old title", "the model's title"),
        "the model's title",
        "no press noted: as before"
    );
}

#[test]
fn f5_6_a_field_the_run_left_empty_keeps_the_page_s() {
    assert_eq!(landed_text(Some("old"), "old", "  "), "old");
}

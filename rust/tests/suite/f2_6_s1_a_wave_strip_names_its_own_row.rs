//! §05 F2.6 S1: a selection on a wave strip names the camera of the row it hangs under, `cam<N>` by the
//! row's own number. First rewrite: the Nth of the cameras holding scenes, so on a two-camera page with
//! scenes only on row 1 the strip under row 0 said `cam1` and row 1's said nothing.

use naivepost::ui::cut_select_press::camera_for_row;

#[test]
fn f2_6_s1_a_wave_strip_names_its_own_row() {
    // Two rows drawn; the cut's scenes are all on cam 1 — row 0 has no scene yet.
    assert_eq!(
        camera_for_row(2, 0).as_deref(),
        Some("cam0"),
        "row 0 is cam0's sound"
    );
    assert_eq!(
        camera_for_row(2, 1).as_deref(),
        Some("cam1"),
        "row 1 is cam1's sound"
    );
    // A row the page does not draw names nothing; an empty page draws no row at all.
    assert_eq!(camera_for_row(2, 2), None);
    assert_eq!(camera_for_row(0, 0), None);
}

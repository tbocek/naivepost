//! §05 Toolbar: the − and + tooltips say they zoom around the red line, and a box too small to zoom names the floor in
//! numbers.

#[test]
fn f2_4_the_zoom_buttons_say_what_they_do() {
    for tip in [
        naivepost::cut_screen::ZOOM_IN_TIP,
        naivepost::cut_screen::ZOOM_OUT_TIP,
    ] {
        assert!(tip.contains("around the red line"), "{tip}");
        assert!(!tip.contains("middle of what is on screen"), "{tip}");
    }
    let said = naivepost::fx_zoom::too_small();
    assert!(!said.contains('{'), "{said}");
    assert!(
        said.contains(&format!("{:.0} px", naivepost::fx_zoom::DRAG_MIN_PX)),
        "{said}"
    );
}

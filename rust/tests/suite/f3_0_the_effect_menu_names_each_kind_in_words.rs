//! §06 ✚ Effect menu: each entry's tooltip names its kind in words. First rewrite: the kind's id read into a
//! sentence, so ▨ Image said "add a svg effect".

use naivepost::cut_screen::{effect_item_tip, EFFECT_ITEMS};

#[test]
fn f3_0_the_effect_menu_names_each_kind_in_words() {
    for item in EFFECT_ITEMS {
        let tip = effect_item_tip(item.tip);
        assert!(!tip.contains("svg") && !tip.contains("audioshift"), "{tip}");
    }
    assert!(effect_item_tip("svg").contains("image"));
}

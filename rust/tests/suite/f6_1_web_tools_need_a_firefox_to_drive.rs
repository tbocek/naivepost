//! §09 §10: with nothing named in the Firefox setting, the web tools are offered only when a Firefox is found on PATH
//! or in its usual install paths; the machine decides which half this checks.

#[test]
fn f6_1_web_tools_need_a_firefox_to_drive() {
    let found = naivepost::web_browser::firefox_path("");
    let (offered, reason) = naivepost::llm_web_offer::availability("");
    if naivepost::machine_store::inside_flatpak() {
        assert!(!offered);
        return;
    }
    match found {
        Ok(_) => assert!(offered, "a Firefox was found, so the tools are offered"),
        Err(why) => {
            assert!(!offered, "no Firefox anywhere: no web tools");
            assert_eq!(reason, why);
        }
    }
    assert!(
        !naivepost::llm_web_offer::availability("off").0,
        "off is off"
    );
}

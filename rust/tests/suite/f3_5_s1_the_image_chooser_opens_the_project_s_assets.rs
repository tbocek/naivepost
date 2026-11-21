//! §06 F3.5 S1 / §05 F2.12 S2: ▨ Image's chooser and Insert's open the same `assets/`, the open project's, whatever
//! folder the app was launched from. First rewrite: ▨ Image opened the launch folder's `assets/`, so the cards
//! Insert had seeded were not there.

#[test]
fn f3_5_s1_the_image_chooser_opens_the_project_s_assets() {
    let launch = std::env::temp_dir().join(format!("np-assets-launch-{}", std::process::id()));
    let project = std::env::temp_dir().join(format!("np-assets-{}.naivepost", std::process::id()));
    std::fs::create_dir_all(&launch).expect("the launch folder");
    std::fs::create_dir_all(&project).expect("the project folder");
    std::env::set_current_dir(&launch).expect("cwd is the launch folder");
    naivepost::startup::set_open_dir(&project);
    assert_eq!(
        naivepost::layout::open_assets_dir(),
        project.join("assets"),
        "the open project's assets, not the launch folder's"
    );
}

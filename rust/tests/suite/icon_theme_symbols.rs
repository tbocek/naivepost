//! The tab buttons (and every other `-symbolic` control) are drawn from the desktop's icon theme: `go/icons` ships
//! the app icon only, and `release.sh` copies the installed Adwaita into the AppImage. A name that theme lacks draws
//! the broken-icon picture in a release while a checkout looks fine.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common;
use naivepost::icons;

#[test]
fn every_name_the_code_asks_for_is_in_the_installed_theme() {
    let asked = symbolic_names_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    assert!(!asked.is_empty(), "the walk found no symbolic name in src/");
    let missing: Vec<&String> = asked
        .iter()
        // The app's own icon is written beside it (`icons::own_icons_dir`).
        .filter(|name| name.as_str() != icons::RUN_ICON)
        .filter(|name| !theme_holds(name))
        .collect();
    assert!(missing.is_empty(), "no installed theme draws {missing:?}");
}

/// Does an installed theme under `/usr/share/icons` hold `{icon}.svg` in a folder its `index.theme` lists? That is
/// GTK's lookup, and the Adwaita there is the theme `release.sh` copies into the AppImage.
fn theme_holds(icon: &str) -> bool {
    naivepost::icons::themes(std::path::Path::new("/usr/share/icons"))
        .iter()
        .any(|theme| {
            std::fs::read_to_string(theme.join("index.theme"))
                .unwrap_or_default()
                .lines()
                .filter_map(|line| {
                    line.strip_prefix("Directories=")
                        .or_else(|| line.strip_prefix("ScaledDirectories="))
                })
                .flat_map(|list| list.split(','))
                .any(|dir| theme.join(dir.trim()).join(format!("{icon}.svg")).is_file())
        })
}

/// Every `"...-symbolic"` string literal under `dir`, recursively, deduplicated and sorted.
fn symbolic_names_in(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for entry in fs::read_dir(dir).expect("src/ is readable") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            found.extend(symbolic_names_in(&path));
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("a readable .rs file");
        for word in text.split('"').skip(1).step_by(2) {
            if word.ends_with("-symbolic") && !word.contains(' ') {
                found.push(word.to_string());
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

#[test]
fn a_folder_without_an_index_theme_is_not_a_theme() {
    // The checkout's tree holds the app icon and no `index.theme`, so it is not a theme.
    let repo_icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("../go/icons");
    assert_eq!(icons::themes(&repo_icons), vec![] as Vec<PathBuf>);
}

#[test]
fn the_tree_beside_the_binary_is_where_a_package_carries_its_theme() {
    let root = common::temp_dir_tagged("bundled");
    let bin = root.join("usr/bin/naivepost");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, "not really an exe").unwrap();
    let theme = bin.parent().unwrap().join("icons/Adwaita");
    fs::create_dir_all(&theme).unwrap();
    fs::write(theme.join("index.theme"), "[Icon Theme]\nName=Adwaita\n").unwrap();
    assert_eq!(icons::bundled_themes(&bin, &root), vec![theme]);
}

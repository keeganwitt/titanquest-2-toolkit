use std::fs;
use std::os::unix::fs::symlink;

use super::{collect_save_roots, linux_install_dir, proton_save_dirs, select_linux_save_dir};
use crate::steam_linux::SteamPaths;

#[test]
fn discovers_steam_and_proton_paths_from_a_secondary_library() {
    let home = tempfile::tempdir().unwrap();
    let steam_root = home
        .path()
        .join(".var/app/com.valvesoftware.Steam/.local/share/Steam");
    let library = home.path().join("Secondary Library");
    fs::create_dir_all(steam_root.join("steamapps")).unwrap();
    fs::create_dir_all(library.join("steamapps")).unwrap();
    fs::create_dir_all(home.path().join(".steam")).unwrap();
    symlink(&steam_root, home.path().join(".steam/steam")).unwrap();
    fs::write(
        steam_root.join("steamapps/libraryfolders.vdf"),
        format!(
            "\"libraryfolders\"\n{{\n  \"1\"\n  {{\n    \"path\" \"{}\"\n  }}\n}}\n",
            library.display()
        ),
    )
    .unwrap();
    fs::write(
        library.join("steamapps/appmanifest_1154030.acf"),
        "\"AppState\"\n{\n  \"installdir\" \"Custom Titan Quest II\"\n}\n",
    )
    .unwrap();

    let install = library.join("steamapps/common/Custom Titan Quest II");
    fs::create_dir_all(install.join("TQ2/Content/Paks")).unwrap();
    let empty_prefix = library.join(
        "steamapps/compatdata/1154030/pfx/drive_c/users/empty/AppData/Local/TQ2/Saved/SaveGames",
    );
    let local = library.join(
        "steamapps/compatdata/1154030/pfx/drive_c/users/steamuser/AppData/Local/TQ2/Saved/SaveGames",
    );
    let install_saves = install.join("TQ2/Saved/SaveGames");
    for save in [&local, &install_saves] {
        fs::create_dir_all(save).unwrap();
        fs::write(save.join("Fixture_Header.sav"), []).unwrap();
    }
    fs::create_dir_all(&empty_prefix).unwrap();

    let steam = SteamPaths::from_locations(Some(home.path()), None);
    assert_eq!(linux_install_dir(&steam), Some(install.clone()));
    let roots = collect_save_roots(Some(&install), None, proton_save_dirs(&steam));
    assert_eq!(roots.len(), 3);
    assert_eq!(select_linux_save_dir(&roots), Some(local));
    assert_eq!(roots[2].path, install_saves);
    let roots = collect_save_roots(Some(&install), None, [empty_prefix]);
    assert_eq!(select_linux_save_dir(&roots), Some(install_saves));
}

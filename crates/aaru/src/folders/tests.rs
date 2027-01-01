use std::fs;

use super::*;

#[test]
fn keeps_what_the_old_name_saved() {
    let user = std::env::temp_dir().join(format!("aaru-{}", std::process::id()));
    let write = |folder: &str, text: &str| {
        fs::create_dir_all(user.join(folder)).unwrap();
        fs::write(user.join(folder).join("history.jsonl"), text).unwrap();
    };
    let read = || fs::read_to_string(user.join(FOLDER).join("history.jsonl")).unwrap();
    write(OLD_FOLDER, "old");
    adopt(&user).unwrap();
    assert_eq!(read(), "old");
    assert!(!user.join(OLD_FOLDER).exists());
    // Already taken over: nothing is overwritten.
    write(OLD_FOLDER, "other");
    adopt(&user).unwrap();
    assert_eq!(read(), "old");
    fs::remove_dir_all(&user).unwrap();
}

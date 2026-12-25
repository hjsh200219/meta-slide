mod support;
use std::fs;

#[test]
fn qa_uses_private_cache_and_respects_override() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(tmp.path().join("skills/meta-slide/data")).unwrap();
    let default = home.join(".cache/meta-slide/qa");
    let custom = tmp.path().join("custom");
    for dir in [&default, &custom] {
        let mut command = support::cli();
        command
            .env("META_SLIDE_ROOT", tmp.path())
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env_remove("META_SLIDE_QA_DIR")
            .args(["dev", "qa_templates"]);
        if dir == &custom {
            command.env("META_SLIDE_QA_DIR", dir);
        }
        assert!(command.output().unwrap().status.success());
        assert!(dir.is_dir(), "{}", dir.display());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(dir).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn qa_rejects_preexisting_links() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let dir = home.join(".cache/meta-slide/qa");
    fs::create_dir_all(tmp.path().join("skills/meta-slide/data")).unwrap();
    fs::create_dir_all(dir.parent().unwrap()).unwrap();
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, &dir).unwrap();
    for explicit in [false, true] {
        let mut command = support::cli();
        command
            .env("META_SLIDE_ROOT", tmp.path())
            .env("HOME", &home)
            .env_remove("META_SLIDE_QA_DIR")
            .args(["dev", "qa_templates"]);
        if explicit {
            command.env("META_SLIDE_QA_DIR", &dir);
        }
        let out = command.output().unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("링크"));
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    }
    fs::remove_file(&dir).unwrap();
    fs::create_dir_all(dir.join("broadside")).unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("broadside/shots")).unwrap();
    let out = support::cli()
        .env("META_SLIDE_ROOT", tmp.path())
        .env("HOME", &home)
        .env_remove("META_SLIDE_QA_DIR")
        .args(["dev", "qa_templates", "broadside"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("링크"));
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[cfg(unix)]
mod support;

#[cfg(unix)]
use std::path::Path;
use std::{fs, process::Command};

#[test]
fn jev_does_not_discover_configuration_in_the_caller() {
    if std::env::var_os("META_TEST_CALLER").is_some() {
        let dir = std::env::current_dir().unwrap();
        let store = meta_common::jev::Store::default();
        assert!(!store.env_files.contains(&dir.join("skills/.env")));
        assert!(!store.env_files.contains(&dir.join(".env")));
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let caller = tmp.path().join("work");
    fs::create_dir_all(caller.join(".claude-plugin")).unwrap();
    fs::create_dir_all(caller.join("skills")).unwrap();
    fs::write(caller.join(".claude-plugin/plugin.json"), "{}").unwrap();
    fs::write(caller.join("skills/.env"), "JEV_API_KEY=fixture-only").unwrap();
    let helper = tmp.path().join(if cfg!(windows) {
        "env-test.exe"
    } else {
        "env-test"
    });
    fs::copy(std::env::current_exe().unwrap(), &helper).unwrap();
    let result = Command::new(helper)
        .current_dir(caller)
        .env_remove("META_PLUGIN_ROOT")
        .env("META_TEST_CALLER", "1")
        .args([
            "--exact",
            "jev_does_not_discover_configuration_in_the_caller",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
}

#[test]
fn caller_is_not_an_implicit_plugin() {
    let temp = tempfile::tempdir().unwrap();
    let caller = temp.path().join("project");
    let installed = temp.path().join("installed");
    fs::create_dir_all(caller.join(".claude-plugin")).unwrap();
    fs::create_dir_all(caller.join("skills/meta-slide/data")).unwrap();
    fs::write(caller.join(".claude-plugin/plugin.json"), "{}").unwrap();
    fs::write(caller.join("skills/.env"), "JEV_API_KEY=fixture-only").unwrap();
    fs::create_dir(&installed).unwrap();
    let binary = installed.join(if cfg!(windows) {
        "meta-slide.exe"
    } else {
        "meta-slide"
    });
    fs::copy(env!("CARGO_BIN_EXE_meta-slide"), &binary).unwrap();
    let out = Command::new(binary)
        .current_dir(&caller)
        .env_remove("META_SLIDE_ROOT")
        .env_remove("META_PLUGIN_ROOT")
        .args(["templates", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "실행 폴더가 플러그인으로 선택됨");
    assert!(String::from_utf8_lossy(&out.stderr).contains("META_SLIDE_ROOT"));
}

#[cfg(unix)]
fn executable(file: &Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::write(file, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn browser_starts_in_private_profile() {
    let temp = tempfile::tempdir().unwrap();
    let caller = temp.path().join("untrusted");
    fs::create_dir(&caller).unwrap();
    let browser = temp.path().join("browser");
    executable(
        &browser,
        r#"for arg in "$@"; do
    case "$arg" in --user-data-dir=*) dir=${arg#*=} ;; esac
done
if [ "$dir" -ef . ]; then echo private; else echo inherited; fi > "$LOG""#,
    );
    fs::write(caller.join("deck.html"), "<section>test</section>").unwrap();
    let log = temp.path().join("log");
    let result = support::cli()
        .current_dir(&caller)
        .env("LOG", &log)
        .env("META_SLIDE_BROWSER", &browser)
        .args(["shots", "deck.html"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert_eq!(fs::read_to_string(log).unwrap().trim(), "private");
}

#[cfg(unix)]
#[test]
fn local_programs_are_not_selected() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::create_dir_all(dir.join("source/skills/diagram-design/references")).unwrap();
    for name in ["git", "tailscale", "browser"] {
        executable(&dir.join(name), "echo invoked >> \"$LOG\"; exit 1");
    }
    fs::write(dir.join("deck.html"), "<section>test</section>").unwrap();
    let marker = dir.join("marker");
    for args in [
        &["dev", "build_diagrams", "source"][..],
        &["shots", "deck.html"],
    ] {
        let out = support::cli()
            .current_dir(dir)
            .env("LOG", &marker)
            .env("META_SLIDE_BROWSER", "./browser")
            .env("PATH", format!(".::{}:/usr/bin:/bin", dir.display()))
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(!marker.exists(), "{args:?} ran a program from the caller");
    }
}

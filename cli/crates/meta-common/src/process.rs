//! Resolve programs before spawning, including on Windows where a bare exe may use the caller's directory.
use std::{
    env, io,
    path::{Path, PathBuf},
    process::Command,
};

/// Only an installed launcher or the executable's own plugin can supply resources.
pub fn plugin_root(variable: &str) -> Option<PathBuf> {
    if let Some(root) = env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Some(root);
    }
    let exe = env::current_exe().ok()?;
    exe.ancestors()
        .find(|p| {
            (exe.parent() == Some(*p)
                || exe.starts_with(p.join("cli/target"))
                || exe.starts_with(p.join("bin")))
                && p.join(".claude-plugin/plugin.json").is_file()
        })
        .map(Path::to_owned)
}

pub fn search_path() -> Vec<PathBuf> {
    let Ok(cwd) = env::current_dir().and_then(|p| p.canonicalize()) else {
        return vec![];
    };
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute() && dir.canonicalize().is_ok_and(|p| p != cwd))
        .collect()
}

#[cfg(windows)]
fn system_dir() -> PathBuf {
    env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("System32")
}
#[cfg(not(windows))]
fn system_dir() -> PathBuf {
    PathBuf::from("/")
}

fn resolve(program: &Path, paths: &[PathBuf]) -> io::Result<PathBuf> {
    if program.is_absolute() {
        return Ok(program.to_owned());
    }
    if program.file_name() != Some(program.as_os_str()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "실행 파일에는 절대 경로가 필요합니다",
        ));
    }
    #[cfg(windows)]
    let program = {
        match program.to_str() {
            Some("powershell.exe") => {
                return Ok(system_dir().join(r"WindowsPowerShell\v1.0\powershell.exe"));
            }
            Some("taskkill" | "taskkill.exe") => return Ok(system_dir().join("taskkill.exe")),
            Some("rundll32.exe") => return Ok(system_dir().join("rundll32.exe")),
            _ => program.with_extension("exe"),
        }
    };
    paths
        .iter()
        .map(|dir| dir.join(program.as_os_str()))
        .find(|p| p.is_file())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("실행 파일을 찾지 못했습니다: {}", program.display()),
            )
        })
}

pub fn command(program: impl AsRef<Path>) -> io::Result<Command> {
    let paths = search_path();
    let mut cmd = Command::new(resolve(program.as_ref(), &paths)?);
    cmd.current_dir(system_dir())
        .env("PATH", env::join_paths(paths).map_err(io::Error::other)?);
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_implicit_program_lookup() {
        assert!(resolve(Path::new("git"), &[]).is_err());
        assert!(resolve(Path::new("./git"), &[]).is_err());
    }
    #[cfg(windows)]
    #[test]
    fn windows_system_tools_ignore_caller_exes() {
        let dir = tempfile::tempdir().unwrap();
        for tool in ["powershell.exe", "taskkill.exe", "rundll32.exe"] {
            std::fs::write(dir.path().join(tool), b"fixture").unwrap();
            let path = resolve(Path::new(tool), &[dir.path().to_owned()]).unwrap();
            assert!(path.is_absolute() && path.starts_with(system_dir()));
        }
    }
}

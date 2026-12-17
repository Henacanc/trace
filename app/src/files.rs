//! Small file helpers shared by the app: where ~/.trace is, private folders, and writes
//! that can't be redirected by a link planted next to the target.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// HOME, when set to an absolute path. Never a fallback to the working folder: that would
/// put the app's config and registry in whatever folder it was started from.
pub fn home_from(home: Option<&OsStr>) -> Option<PathBuf> {
    let home = PathBuf::from(home?);
    home.is_absolute().then_some(home)
}

pub fn home_dir() -> Option<PathBuf> { home_from(std::env::var_os("HOME").as_deref()) }

/// ~/.trace: the registry, the config, view state.
pub fn trace_home() -> Option<PathBuf> { home_dir().map(|h| h.join(".trace")) }

/// Creates `dir` and missing parents; new ones are private (0700) on Unix.
pub fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
}

/// Writes `bytes` to a fresh temp file beside `path` (created with O_EXCL under an
/// unpredictable name, with `mode` on Unix) and renames it over `path`. Nothing planted
/// next to the target, a link included, can redirect the write.
pub fn write_atomic(path: &Path, bytes: &[u8], mode: Option<u32>) -> Result<(), String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let stem = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    for _ in 0..16 {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos()).unwrap_or(0);
        let tmp = path.with_file_name(format!(".{stem}.app.{}.{}.{nanos:x}.tmp",
            std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        if let Some(m) = mode { std::os::unix::fs::OpenOptionsExt::mode(&mut opts, m); }
        #[cfg(not(unix))]
        let _ = mode;
        match opts.open(&tmp) {
            Ok(mut f) => {
                let res = f.write_all(bytes).and_then(|_| f.sync_all()).and_then(|_| std::fs::rename(&tmp, path));
                return res.map_err(|e| {
                    let _ = std::fs::remove_file(&tmp);
                    format!("Couldn't save {}: {e}", path.display())
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Couldn't save {}: {e}", path.display())),
        }
    }
    Err(format!("Couldn't create a temp file next to {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_must_be_absolute() {
        assert_eq!(home_from(None), None, "HOME unset: never the working folder");
        assert_eq!(home_from(Some(OsStr::new(""))), None);
        assert_eq!(home_from(Some(OsStr::new("relative/dir"))), None);
        assert_eq!(home_from(Some(OsStr::new("/home/ada"))), Some(std::path::PathBuf::from("/home/ada")));
    }

    #[cfg(unix)]
    #[test]
    fn new_folders_are_private_and_writes_never_follow_links() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!("trace-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join(".trace");
        create_private_dir(&dir).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        let target = dir.join("projects.json");
        let victim = base.join("victim");
        std::fs::write(&victim, "keep").unwrap();
        std::os::unix::fs::symlink(&victim, &target).unwrap();
        write_atomic(&target, b"new", None).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep", "wrote through the link");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
        write_atomic(&dir.join("config.json"), b"{}", Some(0o600)).unwrap();
        assert_eq!(std::fs::metadata(dir.join("config.json")).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&base);
    }
}

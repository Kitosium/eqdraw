//! crash-safe file replacement

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// sync a temporary file before replacing `path`; create missing parents
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.as_os_str().is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty path"));
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    if let Some(parent) = parent {
        fs::create_dir_all(parent)?;
    }
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(format!(".{}.tmp", std::process::id()));
    let temporary = PathBuf::from(temporary);

    // never truncate a neighbouring file or follow a temporary symlink
    let mut file = File::create_new(&temporary)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| {
        fs::rename(&temporary, path)?;
        sync_directory(parent)
    });

    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn sync_directory(parent: Option<&Path>) -> io::Result<()> {
    #[cfg(unix)]
    {
        if let Some(parent) = parent {
            File::open(parent)?.sync_all()?;
        }
    }
    #[cfg(not(unix))]
    {
        let _ = parent;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::write_atomic;

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_path(name: &str) -> PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!("eqdraw-atomic-{}-{unique}", std::process::id()))
            .join(name)
    }

    #[test]
    fn writes_replace_existing_content() {
        let path = temp_path("doc.eqd");
        write_atomic(&path, b"first").expect("first write");
        write_atomic(&path, b"second").expect("second write");
        assert_eq!(fs::read(&path).expect("read"), b"second");
        let temporary = PathBuf::from(format!("{}.{}.tmp", path.display(), std::process::id()));
        assert!(!temporary.exists());
        let _ = fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn existing_temp_files_are_not_truncated_or_removed() {
        let path = temp_path("graph.plot");
        let parent = path.parent().expect("parent");
        fs::create_dir_all(parent).expect("mkdir");
        let temp = parent.join(format!("graph.plot.{}.tmp", std::process::id()));
        fs::write(&temp, b"keep").expect("temp");
        assert!(write_atomic(&path, b"data").is_err());
        assert_eq!(fs::read(temp).expect("read"), b"keep");
        fs::remove_dir_all(parent).expect("cleanup");
    }

    #[test]
    fn creates_missing_parent_directories() {
        let path = temp_path("nested/deeper/doc.eqd");
        write_atomic(&path, b"data").expect("write");
        assert!(path.exists());
        let _ = fs::remove_dir_all(path.parent().and_then(|p| p.parent()).expect("root"));
    }

    #[test]
    fn rejects_empty_paths() {
        assert!(write_atomic(&PathBuf::new(), b"x").is_err());
    }
}

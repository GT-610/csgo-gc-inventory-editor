use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// Reads a save destination only if it is a regular file, avoiding symlinks,
/// devices, and named pipes. `None` denotes a file that does not exist.
pub(crate) fn read_existing(path: &Path) -> io::Result<Option<String>> {
    regular_file_permissions(path)?
        .map(|_| fs::read_to_string(path))
        .transpose()
}

fn regular_file_permissions(path: &Path) -> io::Result<Option<fs::Permissions>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(Some(metadata.permissions())),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Destination is not a regular file",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Syncs a sibling file, checks the expected contents, and renames it over the
/// destination. The comparison and rename are separate filesystem operations.
/// Durability of the directory entry after power loss depends on the filesystem.
pub(crate) fn atomic_write_checked(
    path: &Path,
    content: &[u8],
    expected: Option<&str>,
) -> io::Result<()> {
    write_then_replace(
        path,
        |file| file.write_all(content),
        |src, dst| {
            if read_existing(dst)?.as_deref() != expected {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "File changed on disk. Reopen the game directory before saving.",
                ));
            }
            fs::rename(src, dst)
        },
    )
}

fn write_then_replace(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
    replace: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Destination has no parent"))?;
    let permissions = regular_file_permissions(path)?;
    if permissions.as_ref().is_some_and(fs::Permissions::readonly) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Destination is read-only",
        ));
    }

    let (mut staged, mut file) = create_staged_file(parent)?;
    // Close the handle before handling errors or renaming on Windows.
    let written = (|| {
        write(&mut file)?;
        #[cfg(unix)]
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.sync_all()
    })();
    drop(file);
    written?;

    replace(&staged.path, path)?;
    staged.committed = true;
    Ok(())
}

fn create_staged_file(parent: &Path) -> io::Result<(StagedFile, File)> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Config files may contain credentials.
        options.mode(0o600);
    }

    for _ in 0..128 {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".csgo-gc-editor-{}-{id}.tmp", std::process::id()));
        match options.open(&path) {
            Ok(file) => {
                return Ok((
                    StagedFile {
                        path,
                        committed: false,
                    },
                    file,
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Could not reserve a sibling temporary file",
    ))
}

struct StagedFile {
    path: PathBuf,
    committed: bool,
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub(crate) struct TestDir(PathBuf);

    impl TestDir {
        pub(crate) fn new() -> Self {
            let temp = std::env::temp_dir();
            for _ in 0..128 {
                let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
                let path = temp.join(format!("csgo-gc-editor-test-{}-{id}", std::process::id()));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("create test directory: {error}"),
                }
            }
            panic!("could not reserve test directory");
        }

        pub(crate) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::TestDir;
    use super::*;

    #[test]
    fn creates_and_replaces_a_file() {
        let dir = TestDir::new();
        let path = dir.path().join("inventory.txt");
        atomic_write_checked(&path, b"original contents", None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"original contents");
        atomic_write_checked(&path, b"new", Some("original contents")).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn stale_snapshot_keeps_external_changes_and_cleans_up() {
        let dir = TestDir::new();
        let path = dir.path().join("config.txt");
        fs::write(&path, b"external change").unwrap();
        let error =
            atomic_write_checked(&path, b"editor change", Some("old contents")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"external change");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn partial_write_failure_keeps_the_original_and_cleans_up() {
        let dir = TestDir::new();
        let path = dir.path().join("config.txt");
        fs::write(&path, b"original").unwrap();
        let error = write_then_replace(
            &path,
            |file| {
                file.write_all(b"part of the replacement")?;
                Err(io::ErrorKind::StorageFull.into())
            },
            |_, _| panic!("failed write reached replacement"),
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn replacement_failure_keeps_the_original_and_cleans_up() {
        let dir = TestDir::new();
        let path = dir.path().join("inventory.txt");
        fs::write(&path, b"original").unwrap();
        let error = write_then_replace(
            &path,
            |file| file.write_all(b"replacement"),
            |src, dst| {
                assert_eq!(src.parent(), dst.parent());
                assert_eq!(fs::read(src).unwrap(), b"replacement");
                assert_eq!(fs::read(dst).unwrap(), b"original");
                Err(io::ErrorKind::PermissionDenied.into())
            },
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

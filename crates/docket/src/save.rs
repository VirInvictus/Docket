//! Replace local documents without truncating the last complete save.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, fchown};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct TempPath(PathBuf);

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn replace(path: &Path, text: &[u8]) -> io::Result<()> {
    replace_with(path, |file| file.write_all(text))
}

fn replace_with(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let (destination, original) = match path.canonicalize() {
        Ok(destination) => {
            let metadata = fs::metadata(&destination)?;
            if !metadata.is_file() || metadata.nlink() > 1 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Only regular files without hard links can be replaced. Use Save As.",
                ));
            }
            // A directory's write permission can allow rename even
            // when the existing document itself is read-only.
            OpenOptions::new().write(true).open(&destination)?;
            (destination, Some(metadata))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // A dangling symlink must never be replaced by the temp file.
            match fs::symlink_metadata(path) {
                Ok(_) => return Err(error),
                Err(missing) if missing.kind() == io::ErrorKind::NotFound => {}
                Err(other) => return Err(other),
            }
            let parent = path
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let name = path.file_name().ok_or(error)?;
            (parent.canonicalize()?.join(name), None)
        }
        Err(error) => return Err(error),
    };

    let dir = destination
        .parent()
        .expect("canonical file path has a parent");
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if original.is_some() {
        options.mode(0o600);
    }
    let (temp, mut file) = loop {
        let seq = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(".docket-{}-{seq}.tmp", std::process::id()));
        match options.open(&path) {
            Ok(file) => break (TempPath(path), file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };

    write(&mut file)?;
    if let Some(original) = original {
        let temp_metadata = file.metadata()?;
        let owner = (original.uid() != temp_metadata.uid()).then(|| original.uid());
        let group = (original.gid() != temp_metadata.gid()).then(|| original.gid());
        if owner.is_some() || group.is_some() {
            fchown(&file, owner, group)?;
        }
        file.set_permissions(original.permissions())?;
    }
    file.sync_all()?;
    drop(file);
    fs::rename(&temp.0, destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn scratch() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "docket-save-test-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap()
        ));
        fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn failed_write_preserves_original() {
        let dir = scratch();
        let path = dir.join("list.taskpaper");
        let original = b"- The last complete version\n";
        fs::write(&path, original).unwrap();

        for partial in [b"".as_slice(), b"- Incomplete"] {
            let result = replace_with(&path, |file| {
                file.write_all(partial)?;
                Err(io::ErrorKind::StorageFull.into())
            });
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::StorageFull);
            assert_eq!(fs::read(&path).unwrap(), original);
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn successful_write_keeps_symlink_and_existing_mode() {
        let dir = scratch();
        let original = dir.join("list.taskpaper");
        let link = dir.join("link.taskpaper");
        fs::write(&original, b"- Before\n").unwrap();
        fs::set_permissions(&original, fs::Permissions::from_mode(0o640)).unwrap();
        symlink("list.taskpaper", &link).unwrap();

        replace_with(&link, |file| file.write_all(b"- After\n")).unwrap();

        assert_eq!(fs::read(&original).unwrap(), b"- After\n");
        assert_eq!(fs::read_link(&link).unwrap(), Path::new("list.taskpaper"));
        assert_eq!(
            fs::metadata(&original).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(dir).unwrap();
    }
}

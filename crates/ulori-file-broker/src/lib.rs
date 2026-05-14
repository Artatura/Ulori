use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

impl FileEntry {
    pub fn kind(&self) -> &'static str {
        if self.is_dir {
            "Folder"
        } else {
            "File"
        }
    }

    pub fn size_label(&self) -> String {
        if self.is_dir {
            "--".to_string()
        } else if self.size < 1024 {
            format!("{} B", self.size)
        } else {
            format!("{} KB", self.size / 1024)
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileBroker {
    root: PathBuf,
}

impl FileBroker {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn list(&self, path: &Path) -> io::Result<Vec<FileEntry>> {
        let path = self.resolve(path)?;
        let mut entries = fs::read_dir(path)?
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let metadata = entry.metadata().ok()?;
                Some(FileEntry {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    is_dir: metadata.is_dir(),
                    size: metadata.len(),
                })
            })
            .collect::<Vec<_>>();

        entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
        Ok(entries)
    }

    pub fn read_text_preview(&self, path: &Path, max_bytes: u64) -> io::Result<Option<String>> {
        let path = self.resolve(path)?;
        let metadata = fs::metadata(&path)?;
        if metadata.is_dir() || metadata.len() > max_bytes {
            return Ok(None);
        }

        fs::read_to_string(path).map(Some)
    }

    pub fn create_dir(&self, parent: &Path, name: &str) -> io::Result<PathBuf> {
        let path = self.resolve(&parent.join(clean_name(name)))?;
        fs::create_dir(&path)?;
        Ok(path)
    }

    pub fn delete(&self, path: &Path) -> io::Result<()> {
        let path = self.resolve(path)?;
        if path == self.root {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "cannot delete broker root",
            ));
        }
        let metadata = fs::metadata(&path)?;
        if metadata.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    }

    pub fn rename(&self, path: &Path, new_name: &str) -> io::Result<PathBuf> {
        let path = self.resolve(path)?;
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, "path has no parent"))?;
        let target = self.resolve(&parent.join(clean_name(new_name)))?;
        fs::rename(&path, &target)?;
        Ok(target)
    }

    pub fn copy_to(
        &self,
        source: &Path,
        target_dir: &Path,
        target_name: &str,
    ) -> io::Result<PathBuf> {
        let source = self.resolve(source)?;
        let target_dir = self.resolve(target_dir)?;
        let target = self.resolve(&target_dir.join(clean_name(target_name)))?;
        copy_recursive(&source, &target)?;
        Ok(target)
    }

    pub fn move_to(
        &self,
        source: &Path,
        target_dir: &Path,
        target_name: &str,
    ) -> io::Result<PathBuf> {
        let source = self.resolve(source)?;
        let target_dir = self.resolve(target_dir)?;
        let target = self.resolve(&target_dir.join(clean_name(target_name)))?;
        fs::rename(&source, &target)?;
        Ok(target)
    }

    pub fn parent_within_root(&self, path: &Path) -> Option<PathBuf> {
        let parent = path.parent()?;
        if parent.starts_with(&self.root) {
            Some(parent.to_path_buf())
        } else {
            None
        }
    }

    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        if path.starts_with(&self.root) {
            Ok(path.to_path_buf())
        } else {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "path outside broker root",
            ))
        }
    }
}

fn clean_name(name: &str) -> String {
    let cleaned = name
        .chars()
        .filter(|ch| !matches!(ch, '/' | '\\' | '\0'))
        .collect::<String>();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "untitled".to_string()
    } else {
        cleaned.to_string()
    }
}

fn copy_recursive(source: &Path, target: &Path) -> io::Result<()> {
    let metadata = fs::metadata(source)?;
    if metadata.is_dir() {
        fs::create_dir(&target)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &target.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(source, target).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_paths_outside_root() {
        let broker = FileBroker::new("/home/ulori/Documents");
        assert!(broker.list(Path::new("/etc")).is_err());
    }

    #[test]
    fn parent_stays_within_root() {
        let broker = FileBroker::new("/home/ulori/Documents");
        assert_eq!(
            broker.parent_within_root(Path::new("/home/ulori/Documents/work")),
            Some(PathBuf::from("/home/ulori/Documents"))
        );
        assert_eq!(
            broker.parent_within_root(Path::new("/home/ulori/Documents")),
            None
        );
    }

    #[test]
    fn cleans_unsafe_names() {
        assert_eq!(clean_name("../bad/name"), "..badname");
        assert_eq!(clean_name(""), "untitled");
    }
}

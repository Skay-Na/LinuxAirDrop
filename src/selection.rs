use std::{
    ffi::{CStr, OsStr},
    fs::{File, OpenOptions},
    io,
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::PathBuf,
    sync::Arc,
};

pub type Selected = (String, Arc<File>);

pub fn native_path(s: &CStr) -> PathBuf {
    OsStr::from_bytes(s.to_bytes()).into()
}

pub fn select(paths: Vec<PathBuf>) -> io::Result<Vec<Selected>> {
    let invalid = |msg| io::Error::new(io::ErrorKind::InvalidInput, msg);
    if paths.is_empty() {
        return Err(invalid("请选择本地普通文件"));
    }
    let mut names = std::collections::HashSet::new();
    paths
        .into_iter()
        .map(|path| {
            let name = path
                .file_name()
                .and_then(OsStr::to_str)
                .ok_or_else(|| invalid("文件名必须是有效的 UTF-8，请重命名后重试"))?;
            if !names.insert(name.to_owned()) {
                return Err(invalid("不能同时发送同名文件"));
            }
            if !path.is_file() {
                return Err(invalid("请选择本地普通文件"));
            }
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
                .open(&path)?;
            if !file.metadata()?.is_file() {
                return Err(invalid("请选择本地普通文件"));
            }
            Ok((name.to_owned(), Arc::new(file)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_bytes_never_select_replacement() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("test-�"), "other").unwrap();
        let path = dir.path().join(native_path(c"test-\xff"));
        std::fs::write(&path, "selected").unwrap();
        assert!(select(vec![path]).is_err());
    }
    #[test]
    fn rejects_directories_and_duplicate_names() {
        let dir = tempfile::tempdir().unwrap();
        assert!(select(vec![dir.path().into()]).is_err());
        let path = dir.path().join("a");
        File::create(&path).unwrap();
        assert!(select(vec![path.clone(), path]).is_err());
    }
}

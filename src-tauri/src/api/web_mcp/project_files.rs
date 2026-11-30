use super::{error, ManagerError};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

pub(super) fn relative(value: &str) -> Result<PathBuf, ManagerError> {
    if value.len() > 1024 {
        return Err(error("相对路径过长"));
    }
    let mut result = PathBuf::new();
    for part in value.split(['/', '\\']) {
        if part.is_empty()
            || matches!(part, "." | "..")
            || part.ends_with(['.', ' '])
            || part
                .chars()
                .any(|c| c.is_control() || ":*?\"<>|".contains(c))
        {
            return Err(error("请输入项目内的相对路径"));
        }
        result.push(part);
    }
    Ok(result)
}

pub(super) fn directory(path: &Path) -> Result<PathBuf, ManagerError> {
    let path = fs::canonicalize(path)?;
    #[cfg(windows)]
    if !matches!(
        path.components().next(),
        Some(std::path::Component::Prefix(prefix))
            if matches!(prefix.kind(), std::path::Prefix::VerbatimDisk(_))
    ) {
        return Err(error("请选择本机磁盘上的项目目录"));
    }
    if path.parent().is_none() || !path.is_dir() {
        return Err(error("请选择一个项目文件夹"));
    }
    Ok(path)
}

pub(super) fn read(root: &Path, relative_path: &str) -> Result<String, ManagerError> {
    const MAX_BYTES: u64 = 64 * 1024;
    let path = root.join(relative(relative_path)?);
    let file = open(&path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err(error("仅支持读取不超过 64 KiB 的文本文件"));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(error("文件大于 64 KiB"));
    }
    String::from_utf8(bytes).map_err(|_| error("仅支持 UTF-8 文本文件"))
}

#[cfg(windows)]
fn open(path: &Path) -> io::Result<File> {
    use std::os::windows::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    };
    use windows_sys::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            GetFileInformationByHandle, GetFinalPathNameByHandleW, BY_HANDLE_FILE_INFORMATION,
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_NAME_NORMALIZED, FILE_SHARE_READ, FILE_SHARE_WRITE,
        },
    };

    let deny = || io::Error::from(io::ErrorKind::PermissionDenied);
    let mut handles = Vec::new();
    let mut parents: Vec<_> = path
        .ancestors()
        .skip(1)
        .filter(|item| item.parent().is_some())
        .collect();
    parents.reverse();
    for parent in parents {
        // 逐级拒绝重解析点，并在读取前保持目录句柄，避免父目录被替换。
        let directory = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(parent)?;
        let metadata = directory.metadata()?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(deny());
        }
        handles.push(directory);
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let handle = file.as_raw_handle() as HANDLE;
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(handle, &mut information) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if information.nNumberOfLinks != 1
        || information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Err(deny());
    }
    let mut final_path = vec![0u16; 32768];
    let length = unsafe {
        GetFinalPathNameByHandleW(
            handle,
            final_path.as_mut_ptr(),
            final_path.len() as u32,
            FILE_NAME_NORMALIZED,
        )
    } as usize;
    if length == 0 || length >= final_path.len() {
        return Err(deny());
    }
    let final_path = PathBuf::from(std::ffi::OsString::from_wide(&final_path[..length]));
    if final_path != path {
        return Err(deny());
    }
    Ok(file)
}

#[cfg(unix)]
fn open(path: &Path) -> io::Result<File> {
    use std::{
        ffi::CString,
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::{ffi::OsStrExt, fs::MetadataExt},
        },
        path::Component,
    };
    let mut components = path.components().peekable();
    if components.next() != Some(Component::RootDir) {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    let mut file = File::open("/")?;
    while let Some(Component::Normal(part)) = components.next() {
        let name = CString::new(part.as_bytes())?;
        let mut flags = libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK;
        if components.peek().is_some() {
            flags |= libc::O_DIRECTORY;
        }
        let descriptor = unsafe { libc::openat(file.as_raw_fd(), name.as_ptr(), flags) };
        if descriptor < 0 {
            return Err(io::Error::last_os_error());
        }
        file = unsafe { File::from_raw_fd(descriptor) };
    }
    if file.metadata()?.nlink() != 1 {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    Ok(file)
}

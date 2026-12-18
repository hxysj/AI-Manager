use crate::core::error::ManagerError;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

mod write;
pub(in crate::api) use write::{create_directory, move_entry, write_text};

fn error(message: impl Into<String>) -> ManagerError {
    ManagerError::System(message.into())
}

pub(in crate::api) fn relative(value: &str) -> Result<PathBuf, ManagerError> {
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

pub(in crate::api) fn directory(path: &Path) -> Result<PathBuf, ManagerError> {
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

pub(in crate::api) fn program_path(path: &Path) -> &Path {
    #[cfg(windows)]
    if let Some(dos_path) = path.to_str().and_then(|path| path.strip_prefix(r"\\?\")) {
        return Path::new(dos_path);
    }
    path
}

pub(in crate::api) fn read(root: &Path, relative_path: &str) -> Result<String, ManagerError> {
    String::from_utf8(read_bytes(root, relative_path, 64 * 1024)?)
        .map_err(|_| error("仅支持 UTF-8 文本文件"))
}

pub(in crate::api) fn read_bytes(
    root: &Path,
    relative_path: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, ManagerError> {
    let path = root.join(relative(relative_path)?);
    let file = open(&path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > max_bytes {
        return Err(error("文件类型不支持或超过读取上限"));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(max_bytes + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(error("文件超过读取上限"));
    }
    Ok(bytes)
}

#[cfg(windows)]
fn lock_directories(path: &Path) -> io::Result<Vec<File>> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_READ, FILE_SHARE_WRITE,
    };

    let mut handles = Vec::new();
    let mut directories: Vec<_> = path
        .ancestors()
        .filter(|item| item.parent().is_some())
        .collect();
    directories.reverse();
    for path in directories {
        let directory = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?;
        let metadata = directory.metadata()?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        handles.push(directory);
    }
    Ok(handles)
}

#[cfg(windows)]
fn open(path: &Path) -> io::Result<File> {
    open_windows(path, false)
}

#[cfg(windows)]
fn open_windows(path: &Path, delete: bool) -> io::Result<File> {
    use std::os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::{
        Foundation::{GENERIC_READ, HANDLE},
        Storage::FileSystem::{
            GetFileInformationByHandle, GetFinalPathNameByHandleW, BY_HANDLE_FILE_INFORMATION,
            DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_NAME_NORMALIZED, FILE_SHARE_READ,
        },
    };

    let deny = || io::Error::from(io::ErrorKind::PermissionDenied);
    // 打开目标时保留每级目录的句柄，避免父目录被替换。
    let _parents = lock_directories(path.parent().ok_or_else(deny)?)?;
    let file = fs::OpenOptions::new()
        .access_mode(GENERIC_READ | if delete { DELETE } else { 0 })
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
fn open_at(path: &Path, directory: bool) -> io::Result<File> {
    use std::{
        ffi::CString,
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::ffi::OsStrExt,
        },
        path::Component,
    };
    let mut components = path.components().peekable();
    if components.next() != Some(Component::RootDir) {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    let mut file = File::open("/")?;
    while let Some(component) = components.next() {
        let Component::Normal(part) = component else {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        };
        let name = CString::new(part.as_bytes())?;
        let mut flags = libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK;
        if directory || components.peek().is_some() {
            flags |= libc::O_DIRECTORY;
        }
        let descriptor = unsafe { libc::openat(file.as_raw_fd(), name.as_ptr(), flags) };
        if descriptor < 0 {
            return Err(io::Error::last_os_error());
        }
        file = unsafe { File::from_raw_fd(descriptor) };
    }
    Ok(file)
}

#[cfg(unix)]
fn open(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::MetadataExt;

    let file = open_at(path, false)?;
    if file.metadata()?.nlink() != 1 {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    Ok(file)
}

pub(in crate::api) struct Entry {
    pub name: String,
    pub directory: bool,
}

#[cfg(windows)]
pub(in crate::api) fn entries(path: &Path, max: usize) -> io::Result<(Vec<Entry>, bool)> {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

    let _directories = lock_directories(path)?;
    let mut entries = Vec::new();
    for (index, entry) in fs::read_dir(path)?.enumerate() {
        if index == max {
            return Ok((entries, true));
        }
        let entry = entry?;
        let metadata = entry.metadata()?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            continue;
        }
        if let Ok(name) = entry.file_name().into_string() {
            entries.push(Entry {
                name,
                directory: metadata.is_dir(),
            });
        }
    }
    Ok((entries, false))
}

#[cfg(unix)]
pub(in crate::api) fn entries(path: &Path, max: usize) -> io::Result<(Vec<Entry>, bool)> {
    use std::{ffi::CStr, mem::MaybeUninit, os::fd::IntoRawFd};

    struct Directory(*mut libc::DIR);
    impl Drop for Directory {
        fn drop(&mut self) {
            unsafe { libc::closedir(self.0) };
        }
    }

    let fd = open_at(path, true)?.into_raw_fd();
    let stream = unsafe { libc::fdopendir(fd) };
    if stream.is_null() {
        let error = io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(error);
    }
    let stream = Directory(stream);
    let mut entries = Vec::new();
    // readdir 使用线程本地 errno 区分目录结束与读取错误。
    for index in 0..=max {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let errno = unsafe { libc::__errno_location() };
        #[cfg(target_vendor = "apple")]
        let errno = unsafe { libc::__error() };
        unsafe { *errno = 0 };
        let raw = unsafe { libc::readdir(stream.0) };
        if raw.is_null() {
            return if unsafe { *errno } == 0 {
                Ok((entries, false))
            } else {
                Err(io::Error::last_os_error())
            };
        }
        if index == max {
            return Ok((entries, true));
        }
        let name = unsafe { CStr::from_ptr((*raw).d_name.as_ptr()) };
        let Ok(text) = name.to_str() else { continue };
        if matches!(text, "." | "..") {
            continue;
        }
        let mut stat = MaybeUninit::<libc::stat>::uninit();
        if unsafe {
            libc::fstatat(
                fd,
                name.as_ptr(),
                stat.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        match unsafe { stat.assume_init() }.st_mode & libc::S_IFMT {
            kind @ (libc::S_IFDIR | libc::S_IFREG) => entries.push(Entry {
                name: text.to_owned(),
                directory: kind == libc::S_IFDIR,
            }),
            _ => {}
        }
    }
    Ok((entries, true))
}

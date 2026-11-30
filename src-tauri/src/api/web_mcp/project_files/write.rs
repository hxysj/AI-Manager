use std::{
    ffi::OsStr,
    fs::{self, File, Permissions},
    io::{self, Read, Write},
    path::Path,
};

pub(in crate::api::web_mcp) fn write_text(
    path: &Path,
    previous: Option<&str>,
    text: &str,
) -> io::Result<()> {
    let (parent, name) = entry(path)?;
    let parent = Parent::open(parent)?;
    let permissions = previous.map(|text| parent.verify(name, text)).transpose()?;
    let temporary = format!(".ai-manager-write-{}.tmp", uuid::Uuid::new_v4());
    let temporary = OsStr::new(&temporary);
    let mut file = parent.create_file(temporary)?;
    let result = (|| {
        file.write_all(text.as_bytes())?;
        #[cfg(unix)]
        if let Some(permissions) = permissions {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(Permissions::from_mode(permissions.mode() & 0o777))?;
        }
        #[cfg(windows)]
        let _ = permissions;
        file.sync_all()?;
        drop(file);
        if let Some(text) = previous {
            parent.verify(name, text)?;
        }
        parent.publish(temporary, name, previous.is_some())
    })();
    parent.remove_temporary(temporary);
    result
}

pub(in crate::api::web_mcp) fn create_directory(path: &Path) -> io::Result<()> {
    let (parent, name) = entry(path)?;
    Parent::open(parent)?.create_directory(name)
}

pub(in crate::api::web_mcp) fn delete_text(path: &Path, previous: &str) -> io::Result<()> {
    let (parent, name) = entry(path)?;
    Parent::open(parent)?.delete_file(name, previous)
}

fn entry(path: &Path) -> io::Result<(&Path, &OsStr)> {
    path.parent()
        .zip(path.file_name())
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))
}

fn verify_content(file: &File, previous: &str) -> io::Result<Permissions> {
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.permissions().readonly() {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }
    if metadata.len() != previous.len() as u64 {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    let mut current = Vec::with_capacity(previous.len());
    file.take(previous.len() as u64 + 1)
        .read_to_end(&mut current)?;
    if current != previous.as_bytes() {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    Ok(metadata.permissions())
}

impl Parent<'_> {
    fn verify(&self, name: &OsStr, previous: &str) -> io::Result<Permissions> {
        verify_content(&self.open_file(name)?, previous)
    }
}

#[cfg(windows)]
struct Parent<'a> {
    path: &'a Path,
    _directories: Vec<File>,
}

#[cfg(windows)]
impl<'a> Parent<'a> {
    fn open(path: &'a Path) -> io::Result<Self> {
        let directories = super::lock_directories(path)?;
        // 排除短文件名等别名，让路径判断与实际目录一致。
        if fs::canonicalize(path)? != path {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(Self {
            path,
            _directories: directories,
        })
    }

    fn open_file(&self, name: &OsStr) -> io::Result<File> {
        super::open(&self.path.join(name))
    }

    fn create_file(&self, name: &OsStr) -> io::Result<File> {
        use std::os::windows::fs::OpenOptionsExt;

        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(self.path.join(name))
    }

    fn publish(&self, temporary: &OsStr, name: &OsStr, replace: bool) -> io::Result<()> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING};

        let wide = |name| {
            self.path
                .join(name)
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect::<Vec<_>>()
        };
        let source = wide(temporary);
        let destination = wide(name);
        let flags = if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
        if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), flags) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn create_directory(&self, name: &OsStr) -> io::Result<()> {
        fs::create_dir(self.path.join(name))
    }

    fn delete_file(&self, name: &OsStr, previous: &str) -> io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FileDispositionInfo, SetFileInformationByHandle, FILE_DISPOSITION_INFO,
        };

        let file = super::open_windows(&self.path.join(name), true)?;
        verify_content(&file, previous)?;
        let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
        if unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                (&disposition as *const FILE_DISPOSITION_INFO).cast(),
                std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn remove_temporary(&self, name: &OsStr) {
        let _ = fs::remove_file(self.path.join(name));
    }
}

#[cfg(unix)]
use std::{
    ffi::CString,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
};

#[cfg(unix)]
struct Parent<'a> {
    fd: File,
    _path: std::marker::PhantomData<&'a Path>,
}

#[cfg(unix)]
impl Parent<'_> {
    fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            fd: super::open_at(path, true)?,
            _path: std::marker::PhantomData,
        })
    }

    fn open_file(&self, name: &OsStr) -> io::Result<File> {
        let file = self.open_entry(name, libc::O_RDONLY | libc::O_NONBLOCK)?;
        if file.metadata()?.nlink() != 1 {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(file)
    }

    fn create_file(&self, name: &OsStr) -> io::Result<File> {
        self.open_entry(name, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL)
    }

    fn open_entry(&self, name: &OsStr, flags: libc::c_int) -> io::Result<File> {
        let name = CString::new(name.as_bytes())?;
        let fd = unsafe {
            libc::openat(
                self.fd.as_raw_fd(),
                name.as_ptr(),
                flags | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o666 as libc::mode_t,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    fn publish(&self, temporary: &OsStr, name: &OsStr, replace: bool) -> io::Result<()> {
        let temporary = CString::new(temporary.as_bytes())?;
        let name = CString::new(name.as_bytes())?;
        let fd = self.fd.as_raw_fd();
        let status = if replace {
            unsafe { libc::renameat(fd, temporary.as_ptr(), fd, name.as_ptr()) }
        } else {
            unsafe { libc::linkat(fd, temporary.as_ptr(), fd, name.as_ptr(), 0) }
        };
        if status == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn create_directory(&self, name: &OsStr) -> io::Result<()> {
        let name = CString::new(name.as_bytes())?;
        if unsafe { libc::mkdirat(self.fd.as_raw_fd(), name.as_ptr(), 0o777) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn delete_file(&self, name: &OsStr, previous: &str) -> io::Result<()> {
        self.verify(name, previous)?;
        let name = CString::new(name.as_bytes())?;
        if unsafe { libc::unlinkat(self.fd.as_raw_fd(), name.as_ptr(), 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn remove_temporary(&self, name: &OsStr) {
        if let Ok(name) = CString::new(name.as_bytes()) {
            unsafe { libc::unlinkat(self.fd.as_raw_fd(), name.as_ptr(), 0) };
        }
    }
}

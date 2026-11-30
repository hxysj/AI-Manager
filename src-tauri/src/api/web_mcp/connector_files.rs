use super::{config, error, AppPaths, ManagerError, Provider, Runtime};
use futures_util::{select_biased, FutureExt};
use sha2::{Digest, Sha256};
use std::{
    env,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};
use tokio::{
    fs::{self, File},
    io::{AsyncReadExt, AsyncWriteExt},
    sync::oneshot,
};

const MAX_BYTES: u64 = 64 * 1024 * 1024;

struct Asset {
    name: &'static str,
    url: String,
    sha256: &'static str,
    archive_sha256: Option<&'static str>,
}

pub(super) async fn prepare(
    paths: &AppPaths,
    runtime: &Runtime,
    shutdown: &mut oneshot::Receiver<()>,
) -> Result<Option<PathBuf>, ManagerError> {
    let (provider, _) = runtime.binding();
    // 固定官方发布版本与摘要，缓存复用前校验实际执行的文件。
    let (version, arch, asset) = match provider {
        Provider::Chatgpt => {
            let version = "v0.0.21";
            let (arch, archive_sha256, sha256) = match env::consts::ARCH {
                "x86_64" => (
                    "amd64",
                    "d991623bd171049e2100b402d72af7ebc8edf558051ae8fc924173373d1611a8",
                    "db590a52993c830a4c806108c3f25345ea986c6248210b86df640e5081ff6a0b",
                ),
                "aarch64" => (
                    "arm64",
                    "8a69df74b05d1ef64815b3ed21bb8d1fa49b10795ae4d32c369621d666ca3158",
                    "c0a761e328ed9c60ed92688a31013c647af222be1e7fecd700f41cd661c9b8e1",
                ),
                arch => return Err(error(format!("暂不支持 Windows {arch} 的 tunnel-client"))),
            };
            (version, arch, Asset {
                name: "tunnel-client-runtime",
                url: format!("https://github.com/openai/tunnel-client/releases/download/{version}/tunnel-client-runtime-{version}-windows-{arch}.zip"),
                sha256,
                archive_sha256: Some(archive_sha256),
            })
        }
        Provider::Gemini => {
            let version = "2026.11.2";
            let (arch, sha256) = match env::consts::ARCH {
                "x86_64" => (
                    "amd64",
                    "555b46c85582461d189cac30d14ad05480d612613801be9f110b8ce08c5b2113",
                ),
                "x86" => (
                    "386",
                    "272154d4b8a83a2a9bd55502ab27e721838c42772396751eb5a5fc4739c9f23a",
                ),
                arch => return Err(error(format!("暂不支持 Windows {arch} 的 cloudflared"))),
            };
            (version, arch, Asset {
                name: "cloudflared",
                url: format!("https://github.com/cloudflare/cloudflared/releases/download/{version}/cloudflared-windows-{arch}.exe"),
                sha256,
                archive_sha256: None,
            })
        }
    };
    let directory = config::directory(paths)
        .join("connectors")
        .join(format!("{}-{version}-{arch}", asset.name));
    fs::create_dir_all(&directory).await?;
    let directory = fs::canonicalize(directory).await?;
    let binary = directory.join(format!("{}.exe", asset.name));
    let verified = select_biased! {
        _ = (&mut *shutdown).fuse() => return Ok(None),
        result = verify(&binary, asset.sha256).fuse() => result?,
    };
    if verified {
        return Ok(Some(binary));
    }

    runtime.state.lock().unwrap().downloading = true;
    let partial = directory.join(format!("{}-{}.part", asset.name, runtime.generation));
    let client = reqwest::Client::builder()
        .https_only(true)
        .build()
        .map_err(|cause| error(format!("无法初始化 {} 下载（{cause}）", asset.name)))?;
    if download(&client, &asset, &partial, &binary, shutdown).await? {
        Ok(Some(binary))
    } else {
        Ok(None)
    }
}

async fn verify(path: &Path, sha256: &str) -> Result<bool, ManagerError> {
    let mut file = match File::open(path).await {
        Ok(file) => file,
        Err(cause) if cause.kind() == ErrorKind::NotFound => return Ok(false),
        Err(cause) => return Err(cause.into()),
    };
    if file.metadata().await?.len() > MAX_BYTES {
        return Ok(false);
    }
    let mut buffer = vec![0; 256 * 1024];
    let mut digest = Sha256::new();
    loop {
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            return Ok(format!("{:x}", digest.finalize()) == sha256);
        }
        digest.update(&buffer[..read]);
    }
}

async fn download(
    client: &reqwest::Client,
    asset: &Asset,
    partial: &Path,
    binary: &Path,
    shutdown: &mut oneshot::Receiver<()>,
) -> Result<bool, ManagerError> {
    let name = asset.name;
    let mut response = select_biased! {
        _ = (&mut *shutdown).fuse() => return Ok(false),
        result = client.get(&asset.url).send().fuse() => result
            .and_then(reqwest::Response::error_for_status)
            .map_err(|cause| error(format!("下载 {name} 失败，请检查网络后重试（{}）", cause.without_url())))?,
    };
    if response
        .content_length()
        .is_some_and(|size| size > MAX_BYTES)
    {
        return Err(error(format!("{name} 下载大小超过限制")));
    }
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .open(partial)
        .await?;
    let received = async {
        let mut digest = Sha256::new();
        let mut size = 0;
        loop {
            let chunk = select_biased! {
                _ = (&mut *shutdown).fuse() => return Ok(false),
                result = response.chunk().fuse() => result.map_err(|cause| {
                    error(format!("{name} 下载中断，请重试（{}）", cause.without_url()))
                })?,
            };
            let Some(chunk) = chunk else { break };
            size += chunk.len() as u64;
            if size > MAX_BYTES {
                return Err(error(format!("{name} 下载大小超过限制")));
            }
            file.write_all(&chunk).await?;
            digest.update(&chunk);
        }
        if format!("{:x}", digest.finalize()) != asset.archive_sha256.unwrap_or(asset.sha256) {
            return Err(error(format!("{name} 下载文件校验失败，请重新下载")));
        }
        Ok(true)
    }
    .await;
    // 等待写入结束并关闭文件，Windows 才能替换或清理临时文件。
    let flushed = file.flush().await;
    drop(file);
    let result = async {
        if !received? {
            return Ok(false);
        }
        flushed?;
        if asset.archive_sha256.is_some() {
            let archive = partial.to_path_buf();
            let sha256 = asset.sha256;
            let bytes = tokio::task::spawn_blocking(move || unpack_runtime(&archive, sha256))
                .await
                .map_err(|cause| error(format!("无法解压 {name}（{cause}）")))??;
            if !matches!(
                shutdown.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            ) {
                return Ok(false);
            }
            fs::write(partial, bytes).await?;
        }
        fs::rename(partial, binary).await?;
        Ok(true)
    }
    .await;
    if !matches!(result, Ok(true)) {
        let _ = fs::remove_file(partial).await;
    }
    result
}

fn unpack_runtime(path: &Path, sha256: &str) -> Result<Vec<u8>, ManagerError> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path)?)
        .map_err(|cause| error(format!("无法打开 tunnel-client 发行包（{cause}）")))?;
    // 只读取需要的可执行文件，ZIP 内的路径不会写入磁盘。
    let entry = archive
        .by_name("tunnel-client-runtime.exe")
        .map_err(|cause| error(format!("发行包中没有 tunnel-client-runtime.exe（{cause}）")))?;
    let mut bytes = Vec::new();
    entry.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES || format!("{:x}", Sha256::digest(&bytes)) != sha256 {
        return Err(error("tunnel-client 可执行文件校验失败，请重新下载"));
    }
    Ok(bytes)
}

#[cfg(test)]
#[test]
fn cancelling_an_in_progress_download_removes_the_partial_file() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let directory = env::temp_dir().join(format!("ai-manager-cf-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&directory).await.unwrap();
            let binary = directory.join("cloudflared.exe");
            let partial = directory.join("cloudflared.part");
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .unwrap();
            let url = format!("http://{}/", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0; 1024];
                assert_ne!(socket.read(&mut request).await.unwrap(), 0);
                // 保持响应未完成，确保取消发生在传输过程中。
                socket
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\npartial")
                    .await
                    .unwrap();
                std::future::pending::<()>().await;
            });
            let client = reqwest::Client::builder().no_proxy().build().unwrap();
            let asset = Asset {
                name: "cloudflared",
                url,
                sha256: "",
                archive_sha256: None,
            };
            let (stop, mut shutdown) = oneshot::channel();
            let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
                futures_util::future::join(
                    download(&client, &asset, &partial, &binary, &mut shutdown),
                    async {
                        while !partial.exists() {
                            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                        }
                        stop.send(()).unwrap();
                    },
                )
                .await
            })
            .await
            .unwrap();
            assert!(!result.unwrap());
            assert!(!binary.exists());
            assert!(!partial.exists());
            server.abort();
            fs::remove_dir(directory).await.unwrap();
        });
}

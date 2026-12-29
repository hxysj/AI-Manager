use crate::core::error::ManagerError;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::{
    io::AsyncWriteExt,
    process::{ChildStdin, Command},
};

const LAUNCHER_JS: &str = include_str!("acp_launcher.cjs");

const PASSTHROUGH_OS_VARS: &[&str] = &[
    "PATH",
    "SystemRoot",
    "SYSTEMROOT",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
];

/// 单次 WorkBuddy ACP 会话的隔离根目录，Drop 时自动清理全部临时文件。
#[allow(dead_code)]
pub(crate) struct WorkBuddyIsolatedProfile {
    root: PathBuf,
    launcher: PathBuf,
}

#[allow(dead_code)]
impl WorkBuddyIsolatedProfile {
    pub(crate) fn create() -> Result<Self, ManagerError> {
        let root = std::env::temp_dir().join(format!(
            "monkey-thief-wb-acp-{}",
            uuid::Uuid::new_v4()
        ));
        for sub in ["home", "profile", "workspace", "tmp"] {
            fs::create_dir_all(root.join(sub))
                .map_err(|e| ManagerError::System(format!("创建 ACP 隔离目录失败：{e}")))?;
        }
        let launcher = root.join("launcher.cjs");
        fs::write(&launcher, LAUNCHER_JS)
            .map_err(|e| ManagerError::System(format!("写入 ACP 启动器失败：{e}")))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&root, fs::Permissions::from_mode(0o700));
            for sub in ["home", "profile", "workspace", "tmp"] {
                let _ = fs::set_permissions(root.join(sub), fs::Permissions::from_mode(0o700));
            }
            let _ = fs::set_permissions(&launcher, fs::Permissions::from_mode(0o600));
        }
        Ok(Self { root, launcher })
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn workspace_dir(&self) -> PathBuf {
        self.root.join("workspace")
    }

    /// 构造受限子进程命令：Electron 运行时自动附加 ELECTRON_RUN_AS_NODE=1，并清空无关环境变量。
    pub(crate) fn build_command(
        &self,
        runtime_exe: &Path,
        is_electron: bool,
        proxy_url: &str,
    ) -> Command {
        let mut cmd = Command::new(runtime_exe);
        cmd.arg(&self.launcher)
            .env_clear()
            .current_dir(self.workspace_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        for key in PASSTHROUGH_OS_VARS {
            if let Some(val) = std::env::var_os(key) {
                cmd.env(key, val);
            }
        }
        if is_electron {
            cmd.env("ELECTRON_RUN_AS_NODE", "1");
        }
        cmd.env("HOME", self.root.join("home"))
            .env("USERPROFILE", self.root.join("home"))
            .env("TMPDIR", self.root.join("tmp"))
            .env("TEMP", self.root.join("tmp"))
            .env("TMP", self.root.join("tmp"));

        let proxy = proxy_url.trim();
        if !proxy.is_empty() {
            cmd.env("HTTP_PROXY", proxy)
                .env("HTTPS_PROXY", proxy)
                .env("ALL_PROXY", proxy)
                .env("NO_PROXY", "localhost,127.0.0.1,::1")
                .env("http_proxy", proxy)
                .env("https_proxy", proxy)
                .env("all_proxy", proxy)
                .env("no_proxy", "localhost,127.0.0.1,::1");
        }

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        cmd
    }
}

impl Drop for WorkBuddyIsolatedProfile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// 严禁派生 Debug：access_token 仅通过匿名 stdin 第一行投递给启动器。
#[allow(dead_code)]
pub(crate) struct AcpBootstrapInput<'a> {
    pub access_token: &'a str,
    pub domestic: bool,
    pub cli_path: &'a Path,
    pub model: &'a str,
    pub effort: &'a str,
    pub persist_session: bool,
    pub web_search: bool,
    pub full_access: bool,
    pub client_capabilities: Value,
}

#[allow(dead_code)]
pub(crate) async fn write_bootstrap_line(
    stdin: &mut ChildStdin,
    input: AcpBootstrapInput<'_>,
) -> Result<(), ManagerError> {
    let payload = json!({
        "accessToken": input.access_token,
        "domestic": input.domestic,
        "cliPath": input.cli_path,
        "model": input.model,
        "effort": input.effort,
        "persistSession": input.persist_session,
        "webSearch": input.web_search,
        "fullAccess": input.full_access,
        "clientCapabilities": input.client_capabilities,
    });
    let mut bytes = serde_json::to_vec(&payload)
        .map_err(|e| ManagerError::System(format!("序列化 ACP bootstrap 失败：{e}")))?;
    bytes.push(b'\n');
    let res = stdin.write_all(&bytes).await;
    // 写完立即清零内存中的明文 token 字节。
    bytes.fill(0);
    res.map_err(|e| ManagerError::System(format!("写入 ACP bootstrap 失败：{e}")))?;
    stdin
        .flush()
        .await
        .map_err(|e| ManagerError::System(format!("刷新 ACP stdin 失败：{e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[test]
    fn launcher_isolates_env_filters_stdout_and_handles_domestic_and_international() {
        let Some(node) = super::super::detect::find_node_binary("") else {
            return;
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            for (domestic, expect_env, expect_folder) in [
                (true, Some("internal"), ".workbuddy"),
                (false, None, ".workbuddy-ai"),
            ] {
                let profile = WorkBuddyIsolatedProfile::create().unwrap();
                let fixture = profile.root().join("fixture.cjs");
                fs::write(
                    &fixture,
                    r#"
// tryAcpIntercept( .isSupportRead() .callRead( .isSupportWrite() .callWrite( .isSupportEdit() .callEdit( .isSupportMultiEdit() .callMultiEdit( .isSupportBash() .callBash(
console.log('non-json diagnostic noise that must be dropped');
console.error('stderr auth diagnostic noise');
const toolsIdx = process.argv.indexOf('--tools');
const result = {
  domesticEnv: process.env.CODEBUDDY_INTERNET_ENVIRONMENT ?? null,
  copilotEnv: process.env.CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT ?? null,
  dataFolder: process.env.WORKBUDDY_DATA_FOLDER_NAME ?? null,
  proxy: process.env.HTTPS_PROXY ?? null,
  noProxy: process.env.NO_PROXY ?? null,
  foreignLeak: Boolean(process.env.UNRELATED_SECRET),
  tokenOk: process.env.CODEBUDDY_AUTH_TOKEN === 'secret-token-123',
  tools: toolsIdx >= 0 ? process.argv[toolsIdx + 1] : ''
};
console.log(JSON.stringify({ jsonrpc: '2.0', id: 1, result }));
"#,
                )
                .unwrap();

                let mut cmd =
                    profile.build_command(&node, false, "http://127.0.0.1:34567");
                cmd.env("UNRELATED_SECRET", "must-be-stripped");
                let mut child = cmd.spawn().unwrap();
                let mut stdin = child.stdin.take().unwrap();
                write_bootstrap_line(
                    &mut stdin,
                    AcpBootstrapInput {
                        access_token: "secret-token-123",
                        domestic,
                        cli_path: &fixture,
                        model: "test-model",
                        effort: "medium",
                        persist_session: false,
                        web_search: false,
                        full_access: false,
                        client_capabilities: json!({
                            "fs": { "readTextFile": true, "writeTextFile": false },
                            "terminal": true
                        }),
                    },
                )
                .await
                .unwrap();
                drop(stdin);

                let mut stdout = child.stdout.take().unwrap();
                let mut out = String::new();
                stdout.read_to_string(&mut out).await.unwrap();
                let status = child.wait().await.unwrap();
                assert!(status.success(), "launcher exited with {status}");

                let parsed: Value = serde_json::from_str(out.trim()).unwrap();
                assert_eq!(parsed["jsonrpc"], "2.0");
                let res = &parsed["result"];
                assert_eq!(res["domesticEnv"].as_str(), expect_env);
                assert_eq!(res["copilotEnv"].as_str(), expect_env);
                assert_eq!(res["dataFolder"].as_str(), Some(expect_folder));
                assert_eq!(res["proxy"].as_str(), Some("http://127.0.0.1:34567"));
                assert_eq!(res["noProxy"].as_str(), Some("localhost,127.0.0.1,::1"));
                assert_eq!(res["foreignLeak"], json!(false));
                assert_eq!(res["tokenOk"], json!(true));
                assert_eq!(res["tools"], json!("DelegateTool,Read,Bash"));

                let settings = fs::read_to_string(profile.root().join("profile/settings.json"))
                    .unwrap();
                assert!(!settings.contains("secret-token-123"));
                assert!(!settings.contains("must-be-stripped"));
            }
        });
    }
}

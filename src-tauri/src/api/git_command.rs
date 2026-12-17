use crate::core::error::ManagerError;
use tokio::process::Command;
#[cfg(windows)]
const CREATE_NO_WINDOW:u32=0x08000000;
pub(in crate::api) async fn run_git(args: &[&str], cwd: &str) -> Result<String, ManagerError> {
    Ok(run_git_raw(args, cwd).await?.trim().to_string())
}

async fn run_git_raw(args: &[&str], cwd: &str) -> Result<String, ManagerError> {
    let args = args
        .iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>();
    let output = run_git_output(&args, cwd).await?;

    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();

        return Err(ManagerError::System(if message.is_empty() {
            "Git 命令执行失败".to_string()
        } else {
            message
        }));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

async fn run_git_output(args: &[String], cwd: &str) -> Result<std::process::Output, ManagerError> {
    let mut command = Command::new("git");

    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);

    // 桌面操作使用已有凭据，避免等待终端输入或 Git 编辑器。
    Ok(command
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", ":")
        .env("GIT_SEQUENCE_EDITOR", ":")
        .env("GIT_MERGE_AUTOEDIT", "no")
        .stdin(std::process::Stdio::null())
        .current_dir(cwd)
        .output()
        .await?)
}

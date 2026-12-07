use crate::core::error::ManagerError;
use serde::Deserialize;
use serde_json::{json, Value};

#[cfg(target_os = "windows")]
pub async fn snapshot() -> Result<Value, ManagerError> {
    windows_query(r#"
$processes = @{}
$tcp = @(Get-NetTCPConnection | Where-Object { $_.RemotePort -gt 0 })
$ownerIds = @($tcp | Select-Object -ExpandProperty OwningProcess -Unique)
if ($ownerIds.Count -gt 0) {
    Get-Process -Id $ownerIds -ErrorAction SilentlyContinue | ForEach-Object {
        $appPath = [string]$_.Path
        $processes[[int]$_.Id] = @{
            application = if ($appPath) { [IO.Path]::GetFileName($appPath) } else { $_.ProcessName }
            appPath = $appPath
            desktopProcess = $_.SessionId -gt 0
        }
    }
}
$connections = @(
    $tcp | ForEach-Object {
        $process = $processes[[int]$_.OwningProcess]
        $startedAt = $null
        if ($_.CreationTime -and $_.CreationTime.Year -gt 1970) {
            $startedAt = ([DateTimeOffset]$_.CreationTime).ToUnixTimeMilliseconds()
        }
        [PSCustomObject]@{
            pid = [int]$_.OwningProcess
            application = [string]$process.application
            appPath = [string]$process.appPath
            desktopProcess = [bool]$process.desktopProcess
            localAddress = [string]$_.LocalAddress
            localPort = [int]$_.LocalPort
            remoteAddress = [string]$_.RemoteAddress
            remotePort = [int]$_.RemotePort
            state = [string]$_.State
            startedAt = $startedAt
        }
    }
)
$adapters = $null
try {
    $adapters = @(Get-NetAdapterStatistics | ForEach-Object {
        [PSCustomObject]@{ name = $_.Name; sent = $_.SentBytes; received = $_.ReceivedBytes }
    })
} catch {}
[PSCustomObject]@{ connections = $connections; adapters = $adapters } | ConvertTo-Json -Depth 5 -Compress
"#, "").await
}

#[cfg(target_os = "windows")]
pub async fn installed_apps() -> Result<Value, ManagerError> {
    windows_query(r#"
$uninstallKeys = @(
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
    'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
)
$appPathKeys = @(
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\*'
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths\*'
    'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\*'
)
$executables = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
$directories = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
$sharedRoots = @(
    $env:SystemRoot, $env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:ProgramW6432,
    $env:ProgramData, $env:USERPROFILE, $env:LOCALAPPDATA, $env:APPDATA,
    $env:CommonProgramFiles, ${env:CommonProgramFiles(x86)}, $env:CommonProgramW6432,
    (Join-Path $env:LOCALAPPDATA 'Programs'), (Join-Path $env:ProgramFiles 'WindowsApps')
)
function Get-LocalPath([string]$value) {
    $expanded = [Environment]::ExpandEnvironmentVariables($value).Trim().Trim('"')
    if ($expanded -notmatch '^[A-Za-z]:\\') { return }
    try { [IO.Path]::GetFullPath($expanded).TrimEnd('\') } catch {}
}
function Add-Application([string]$value) {
    $path = Get-LocalPath ($value -replace ',\s*-?\d+\s*$', '')
    if ($path -and $path.EndsWith('.exe', [StringComparison]::OrdinalIgnoreCase)) {
        [void]$executables.Add($path)
    }
}
function Add-InstallDirectory([string]$value) {
    $path = Get-LocalPath $value
    if ($path -and $path.Length -gt 3 -and $path -notin $sharedRoots) {
        [void]$directories.Add($path)
    }
}
Get-ItemProperty -Path $uninstallKeys -ErrorAction SilentlyContinue |
    Where-Object { $_.DisplayName -and $_.SystemComponent -ne 1 -and -not $_.ParentKeyName } |
    ForEach-Object {
        Add-Application $_.DisplayIcon
        Add-InstallDirectory $_.InstallLocation
    }
Get-Item -Path $appPathKeys -ErrorAction SilentlyContinue |
    ForEach-Object { Add-Application ($_.GetValue('')) }
if (Get-Command Get-AppxPackage -ErrorAction SilentlyContinue) {
    Get-AppxPackage -ErrorAction SilentlyContinue |
        Where-Object { -not $_.IsFramework -and -not $_.IsResourcePackage -and -not $_.NonRemovable } |
        ForEach-Object { Add-InstallDirectory $_.InstallLocation }
}
[PSCustomObject]@{ executables = [string[]]@($executables); directories = [string[]]@($directories) } | ConvertTo-Json -Compress
"#, "").await
}

#[cfg(target_os = "windows")]
pub async fn app_icons(payload: Value) -> Result<Value, ManagerError> {
    let pids: Vec<i32> = serde_json::from_value(payload["pids"].clone())?;
    if pids.is_empty() || pids.len() > 48 || pids.iter().any(|pid| *pid <= 0) {
        return Err(ManagerError::System("图标查询进程无效".into()));
    }
    let ids = pids
        .iter()
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    windows_query(
        r#"
Add-Type -AssemblyName System.Drawing
$processIds = $env:AI_MANAGER_TRAFFIC_ICON_PIDS.Split(',') | ForEach-Object { [int]$_ }
$paths = @(Get-Process -Id $processIds -ErrorAction SilentlyContinue |
    Where-Object { $_.Path } | Select-Object -ExpandProperty Path -Unique)
$icons = @(
    foreach ($path in $paths) {
        $icon = $null
        $bitmap = $null
        $buffer = $null
        $png = $null
        try {
            $icon = [Drawing.Icon]::ExtractAssociatedIcon($path)
            if ($icon) {
                $bitmap = $icon.ToBitmap()
                $buffer = [IO.MemoryStream]::new()
                $bitmap.Save($buffer, [Drawing.Imaging.ImageFormat]::Png)
                $png = [Convert]::ToBase64String($buffer.ToArray())
            }
        } catch {} finally {
            if ($buffer) { $buffer.Dispose() }
            if ($bitmap) { $bitmap.Dispose() }
            if ($icon) { $icon.Dispose() }
        }
        [PSCustomObject]@{ path = $path; png = $png }
    }
)
[PSCustomObject]@{ icons = $icons } | ConvertTo-Json -Depth 3 -Compress
"#,
        &ids,
    )
    .await
}

#[cfg(target_os = "windows")]
async fn windows_query(script: &str, icon_pids: &str) -> Result<Value, ManagerError> {
    use std::os::windows::process::CommandExt;

    let script = format!(
        "$ErrorActionPreference = 'Stop'\n$ProgressPreference = 'SilentlyContinue'\n\
         [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)\n{script}"
    );
    let mut command = std::process::Command::new("powershell.exe");
    command.creation_flags(0x08000000);
    command.env("AI_MANAGER_TRAFFIC_ICON_PIDS", icon_pids);
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    let output = tokio::process::Command::from(command).output().await?;
    if !output.status.success() {
        return Err(ManagerError::System("读取 Windows 流量观测数据失败".into()));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|_| ManagerError::System("无法解析 Windows 流量观测数据".into()))
}

#[cfg(not(target_os = "windows"))]
pub async fn snapshot() -> Result<Value, ManagerError> {
    Err(ManagerError::System("连接观测目前支持 Windows".into()))
}

#[cfg(not(target_os = "windows"))]
pub async fn installed_apps() -> Result<Value, ManagerError> {
    Err(ManagerError::System(
        "已安装应用识别目前支持 Windows".into(),
    ))
}

#[cfg(not(target_os = "windows"))]
pub async fn app_icons(_payload: Value) -> Result<Value, ManagerError> {
    Err(ManagerError::System("应用图标读取目前支持 Windows".into()))
}

#[derive(Deserialize)]
struct ProxyAddress {
    address: String,
    port: u16,
}

pub async fn check_proxy(payload: Value) -> Result<Value, ManagerError> {
    let proxy: ProxyAddress = serde_json::from_value(payload)?;
    let address = proxy.address.trim();
    if address.is_empty() || proxy.port == 0 {
        return Err(ManagerError::System("请输入有效的代理地址与端口".into()));
    }
    tokio::net::TcpStream::connect((address, proxy.port))
        .await
        .map_err(|error| ManagerError::System(format!("代理端口连接失败：{error}")))?;
    Ok(json!(true))
}

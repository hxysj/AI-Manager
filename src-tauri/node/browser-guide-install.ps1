param(
    [Parameter(Mandatory = $true)][string]$Chrome,
    [Parameter(Mandatory = $true)][string]$Directory,
    [Parameter(Mandatory = $true)][string]$Marker,
    [Parameter(Mandatory = $true)][string]$ExtensionId
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

try {
    # 目录选择器使用普通盘符路径或 UNC 路径。
    if ($Directory.StartsWith('\\?\UNC\', [StringComparison]::OrdinalIgnoreCase)) {
        $Directory = '\\' + $Directory.Substring(8)
    } elseif ($Directory -match '^\\\\\?\\[A-Za-z]:\\') {
        $Directory = $Directory.Substring(4)
    }
    $Directory = (Get-Item -LiteralPath $Directory -ErrorAction Stop).FullName

    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class BrowserGuideWindows {
    delegate bool EnumChildCallback(IntPtr hwnd, IntPtr state);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr hwnd, uint relationship);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumChildCallback callback, IntPtr state);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, IntPtr processId);
    [DllImport("user32.dll", EntryPoint = "GetWindowThreadProcessId")]
    public static extern uint WindowProcessId(IntPtr hwnd, out uint processId);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint source, uint target, bool attach);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumChildCallback callback, IntPtr state);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetClassName(IntPtr hwnd, StringBuilder name, int maxCount);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int maxCount);
    [DllImport("user32.dll")]
    static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint message, IntPtr wParam, string text,
        uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    static string WindowClass(IntPtr hwnd) {
        var name = new StringBuilder(32);
        GetClassName(hwnd, name, name.Capacity);
        return name.ToString();
    }

    public static IntPtr[] VisibleFolderDialogs() {
        var dialogs = new List<IntPtr>();
        EnumWindows((hwnd, state) => {
            if (IsWindowVisible(hwnd) && WindowClass(hwnd) == "#32770" &&
                GetDlgItem(hwnd, 1152) != IntPtr.Zero && GetDlgItem(hwnd, 1) != IntPtr.Zero)
                dialogs.Add(hwnd);
            return true;
        }, IntPtr.Zero);
        return dialogs.ToArray();
    }

    static IntPtr FolderEditor(IntPtr dialog) {
        IntPtr folder = GetDlgItem(dialog, 1152);
        if (folder == IntPtr.Zero || WindowClass(folder) == "Edit") return folder;
        IntPtr result = IntPtr.Zero;
        EnumChildWindows(folder, (child, state) => {
            if (WindowClass(child) != "Edit") return true;
            result = child;
            return false;
        }, IntPtr.Zero);
        return result;
    }

    public static string FolderAddress(IntPtr dialog) {
        var text = new StringBuilder(32768);
        EnumChildWindows(dialog, (child, state) => {
            if (GetDlgCtrlID(child) != 1001 || WindowClass(child) != "ToolbarWindow32") return true;
            return GetWindowText(child, text, text.Capacity) == 0;
        }, IntPtr.Zero);
        return text.ToString();
    }

    public static bool SubmitFolder(IntPtr dialog, string path) {
        IntPtr editor = FolderEditor(dialog);
        IntPtr button = GetDlgItem(dialog, 1);
        IntPtr result;
        // 向对话框提交 IDOK，避免后台窗口的按钮忽略 BM_CLICK。
        return editor != IntPtr.Zero && button != IntPtr.Zero && IsWindowEnabled(button) &&
            SendMessageTimeout(editor, 12, IntPtr.Zero, path, 2, 1200, out result) != IntPtr.Zero &&
            result != IntPtr.Zero && PostMessage(dialog, 0x0111, new IntPtr(1), button);
    }

    public static bool Activate(IntPtr hwnd) {
        if (GetForegroundWindow() == hwnd || SetForegroundWindow(hwnd)) return true;
        uint current = GetCurrentThreadId();
        uint foreground = GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero);
        if (foreground == 0 || current == foreground || !AttachThreadInput(current, foreground, true))
            return false;
        try { return SetForegroundWindow(hwnd); }
        finally { AttachThreadInput(current, foreground, false); }
    }
}
'@

    $element = [System.Windows.Automation.AutomationElement]
    $scope = [System.Windows.Automation.TreeScope]
    $idProperty = $element::AutomationIdProperty
    $classProperty = $element::ClassNameProperty
    $valuePattern = [System.Windows.Automation.ValuePattern]::Pattern
    $togglePattern = [System.Windows.Automation.TogglePattern]::Pattern
    $invokePattern = [System.Windows.Automation.InvokePattern]::Pattern
    $chromeWindow = [System.Windows.Automation.PropertyCondition]::new($classProperty, 'Chrome_WidgetWin_1')
    $addressId = [System.Windows.Automation.PropertyCondition]::new($idProperty, 'view_1012')
    $documentId = [System.Windows.Automation.PropertyCondition]::new($idProperty, 'RootWebArea')
    $developerModeId = [System.Windows.Automation.PropertyCondition]::new($idProperty, 'devMode')
    $loadUnpackedId = [System.Windows.Automation.PropertyCondition]::new($idProperty, 'loadUnpacked')
    $extensionCardId = [System.Windows.Automation.PropertyCondition]::new($idProperty, $ExtensionId)
    $extensionLabel = [System.Windows.Automation.PropertyCondition]::new(
        $element::ControlTypeProperty, [System.Windows.Automation.ControlType]::Text)
    $extensionIdSuffix = '(?<![a-z0-9])' + [regex]::Escape($ExtensionId) + '\s*$'

    # 用唯一地址标记定位安装标签所在的 Chrome 窗口。
    $window = $null
    $address = $null
    $until = [DateTime]::UtcNow.AddSeconds(10)
    while (!$window -and [DateTime]::UtcNow -lt $until) {
        foreach ($candidate in $element::RootElement.FindAll($scope::Children, $chromeWindow)) {
            $candidateAddress = $candidate.FindFirst($scope::Descendants, $addressId)
            $value = $null
            if (!$candidateAddress -or !$candidateAddress.TryGetCurrentPattern($valuePattern, [ref]$value)) { continue }
            if (!$value.Current.Value.EndsWith("#$Marker", [StringComparison]::Ordinal)) { continue }
            $process = Get-Process -Id $candidate.Current.ProcessId -ErrorAction SilentlyContinue
            if (!$process -or $process.Path -ne $Chrome) { continue }
            $window = $candidate
            $address = $candidateAddress
            break
        }
        if (!$window) { Start-Sleep -Milliseconds 120 }
    }
    if (!$window) { throw 'WINDOW_MISSING' }
    $windowHandle = [IntPtr]$window.Current.NativeWindowHandle
    $chromePid = $window.Current.ProcessId
    $focused = $false
    for ($attempt = 0; $attempt -lt 8 -and !$focused; $attempt++) {
        [void][BrowserGuideWindows]::Activate($windowHandle)
        Start-Sleep -Milliseconds 100
        if ([BrowserGuideWindows]::GetForegroundWindow() -eq $windowHandle) {
            $address.SetFocus()
            $focused = $address.Current.HasKeyboardFocus
        }
    }
    if (!$focused) { throw 'WINDOW_FOCUS' }
    $pageAddress = "chrome://extensions/#$Marker"
    $address.GetCurrentPattern($valuePattern).SetValue($pageAddress)
    if ([BrowserGuideWindows]::GetForegroundWindow() -ne $windowHandle -or !$address.Current.HasKeyboardFocus) {
        throw 'WINDOW_FOCUS'
    }
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')

    $mode = $null
    $until = [DateTime]::UtcNow.AddSeconds(8)
    while (!$mode -and [DateTime]::UtcNow -lt $until) {
        $document = $window.FindFirst($scope::Descendants, $documentId)
        if ($document) { $mode = $document.FindFirst($scope::Descendants, $developerModeId) }
        if (!$mode) { Start-Sleep -Milliseconds 120 }
    }
    if (!$mode) { throw 'EXTENSIONS_PAGE' }
    if ($address.GetCurrentPattern($valuePattern).Current.Value -ne $pageAddress) { throw 'EXTENSIONS_PAGE' }

    $modeSwitch = $null
    if ($mode.TryGetCurrentPattern($togglePattern, [ref]$modeSwitch) -and
        $modeSwitch.Current.ToggleState -ne 'On') {
        if (!$mode.Current.IsEnabled) { throw 'DEVELOPER_MODE_BLOCKED' }
        $modeSwitch.Toggle()
    }

    $load = $null
    $until = [DateTime]::UtcNow.AddSeconds(4)
    while (!$load -and [DateTime]::UtcNow -lt $until) {
        $candidate = $document.FindFirst($scope::Descendants, $loadUnpackedId)
        if ($candidate -and $candidate.Current.IsEnabled -and !$candidate.Current.IsOffscreen) {
            $load = $candidate
        } else {
            Start-Sleep -Milliseconds 100
        }
    }
    if (!$load) { throw 'LOAD_BLOCKED' }
    if ($address.GetCurrentPattern($valuePattern).Current.Value -ne $pageAddress) { throw 'EXTENSIONS_PAGE' }

    # Windows 的原生目录选择器可能没有暴露在 UI Automation 的桌面子节点中。
    $openDialogs = [BrowserGuideWindows]::VisibleFolderDialogs()
    $load.GetCurrentPattern($invokePattern).Invoke()
    $dialogHandle = [IntPtr]::Zero
    $until = [DateTime]::UtcNow.AddSeconds(8)
    while ($dialogHandle -eq [IntPtr]::Zero -and [DateTime]::UtcNow -lt $until) {
        foreach ($handle in [BrowserGuideWindows]::VisibleFolderDialogs()) {
            if ($handle -in $openDialogs -or [BrowserGuideWindows]::IsWindowEnabled($windowHandle)) { continue }
            if ([BrowserGuideWindows]::GetWindow($handle, 4) -ne $windowHandle) {
                if ([BrowserGuideWindows]::GetForegroundWindow() -ne $handle) { continue }
                # 某些 Chrome 版本通过文件对话框子进程显示未直接绑定父窗口的选择器。
                [uint32]$dialogPid = 0
                [void][BrowserGuideWindows]::WindowProcessId($handle, [ref]$dialogPid)
                if (!$dialogPid) { continue }
                $process = Get-CimInstance Win32_Process -Filter "ProcessId = $dialogPid"
                if (!$process -or $process.ExecutablePath -ne $Chrome -or
                    ($dialogPid -ne $chromePid -and $process.ParentProcessId -ne $chromePid)) { continue }
            }
            $dialogHandle = $handle
            break
        }
        if ($dialogHandle -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 130 }
    }
    if ($dialogHandle -eq [IntPtr]::Zero) { throw 'FOLDER_DIALOG' }

    $folderAddress = '(?:^|[:：]\s*)' + [regex]::Escape($Directory.TrimEnd('\')) + '\\?$'
    $confirmedFolder = [BrowserGuideWindows]::FolderAddress($dialogHandle) -match $folderAddress
    $inputPath = if ($confirmedFolder) { '' } else { $Directory }
    if (![BrowserGuideWindows]::SubmitFolder($dialogHandle, $inputPath)) { throw 'FOLDER_PATH' }

    # 等 Chrome 在扩展页显示扩展标识。
    $until = [DateTime]::UtcNow.AddSeconds(9)
    while ([DateTime]::UtcNow -lt $until) {
        if ([BrowserGuideWindows]::IsWindow($dialogHandle)) {
            if (!$confirmedFolder -and [BrowserGuideWindows]::IsWindowEnabled($dialogHandle) -and
                [BrowserGuideWindows]::FolderAddress($dialogHandle) -match $folderAddress) {
                # Shell 可能只进入目录，确认地址后清空文件夹栏以选择当前目录。
                if (![BrowserGuideWindows]::SubmitFolder($dialogHandle, '')) { throw 'FOLDER_PATH' }
                $confirmedFolder = $true
            }
        } else {
            $document = $window.FindFirst($scope::Descendants, $documentId)
            if ($document -and $address.GetCurrentPattern($valuePattern).Current.Value -eq $pageAddress) {
                if ($document.FindFirst($scope::Descendants, $extensionCardId)) {
                    Write-Output 'INSTALLED'; exit 0
                }
                # 新版 Chrome 将扩展 ID 显示为普通文本，且前缀会随界面语言变化。
                foreach ($label in $document.FindAll($scope::Descendants, $extensionLabel)) {
                    if ($label.Current.Name -cmatch $extensionIdSuffix) {
                        Write-Output 'INSTALLED'; exit 0
                    }
                }
            }
        }
        Start-Sleep -Milliseconds 150
    }
    if ([BrowserGuideWindows]::IsWindow($dialogHandle)) { throw 'FOLDER_PATH' }
    throw 'INSTALL_NOT_CONFIRMED'
} catch {
    $code = $_.Exception.Message
    if ($code -cmatch '^[A-Z_]+$') { Write-Output $code } else { Write-Output 'AUTOMATION_FAILED' }
    exit 1
}

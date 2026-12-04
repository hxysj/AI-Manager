param(
    [Parameter(Mandatory = $true)][string]$Chrome,
    [Parameter(Mandatory = $true)][string]$Directory,
    [Parameter(Mandatory = $true)][string]$Marker,
    [Parameter(Mandatory = $true)][string]$ExtensionId
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

try {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class BrowserGuideWindows {
    delegate bool EnumChildCallback(IntPtr hwnd, IntPtr state);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr hwnd, uint relationship);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, IntPtr processId);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint source, uint target, bool attach);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumChildCallback callback, IntPtr state);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetClassName(IntPtr hwnd, StringBuilder name, int maxCount);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint message, IntPtr wParam, string text,
        uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    static bool IsEdit(IntPtr hwnd) {
        var name = new StringBuilder(32);
        GetClassName(hwnd, name, name.Capacity);
        return String.Equals(name.ToString(), "Edit", StringComparison.OrdinalIgnoreCase);
    }

    public static IntPtr FolderEditor(IntPtr dialog) {
        IntPtr folder = GetDlgItem(dialog, 1152);
        if (folder == IntPtr.Zero || IsEdit(folder)) return folder;
        IntPtr result = IntPtr.Zero;
        EnumChildWindows(folder, (child, state) => {
            if (!IsEdit(child)) return true;
            result = child;
            return false;
        }, IntPtr.Zero);
        return result;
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
    $fileDialog = [System.Windows.Automation.PropertyCondition]::new($classProperty, '#32770')
    $addressId = [System.Windows.Automation.PropertyCondition]::new($idProperty, 'view_1012')
    $documentId = [System.Windows.Automation.PropertyCondition]::new($idProperty, 'RootWebArea')
    $developerModeId = [System.Windows.Automation.PropertyCondition]::new($idProperty, 'devMode')
    $loadUnpackedId = [System.Windows.Automation.PropertyCondition]::new($idProperty, 'loadUnpacked')
    $extensionLabelId = [System.Windows.Automation.PropertyCondition]::new($idProperty, 'extension-id')
    $extensionCardId = [System.Windows.Automation.PropertyCondition]::new($idProperty, $ExtensionId)

    # 用唯一地址标记定位从指定配置打开的窗口。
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

    # 文件夹窗口可能由 Chrome 的文件对话框子进程持有。
    $openDialogs = @($element::RootElement.FindAll($scope::Children, $fileDialog) |
        ForEach-Object { $_.Current.NativeWindowHandle })
    $load.GetCurrentPattern($invokePattern).Invoke()
    $dialogHandle = [IntPtr]::Zero
    $until = [DateTime]::UtcNow.AddSeconds(8)
    while ($dialogHandle -eq [IntPtr]::Zero -and [DateTime]::UtcNow -lt $until) {
        foreach ($candidate in $element::RootElement.FindAll($scope::Children, $fileDialog)) {
            $handle = [IntPtr]$candidate.Current.NativeWindowHandle
            if ($handle -eq [IntPtr]::Zero -or $candidate.Current.NativeWindowHandle -in $openDialogs) { continue }
            if ([BrowserGuideWindows]::IsWindowEnabled($windowHandle)) { continue }
            $dialogPid = $candidate.Current.ProcessId
            if ([BrowserGuideWindows]::GetWindow($handle, 4) -ne $windowHandle) {
                if ([BrowserGuideWindows]::GetForegroundWindow() -ne $handle) { continue }
                $process = Get-CimInstance Win32_Process -Filter "ProcessId = $dialogPid"
                if (!$process -or $process.ExecutablePath -ne $Chrome -or
                    ($dialogPid -ne $chromePid -and $process.ParentProcessId -ne $chromePid)) { continue }
            }
            if ([BrowserGuideWindows]::GetDlgItem($handle, 1152) -eq [IntPtr]::Zero -or
                [BrowserGuideWindows]::GetDlgItem($handle, 1) -eq [IntPtr]::Zero) { continue }
            $dialogHandle = $handle
            break
        }
        if ($dialogHandle -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 130 }
    }
    if ($dialogHandle -eq [IntPtr]::Zero) { throw 'FOLDER_DIALOG' }

    $editor = [BrowserGuideWindows]::FolderEditor($dialogHandle)
    $button = [BrowserGuideWindows]::GetDlgItem($dialogHandle, 1)
    $messageResult = [IntPtr]::Zero
    if ($editor -eq [IntPtr]::Zero -or [BrowserGuideWindows]::SendMessageTimeout($editor, 12, [IntPtr]::Zero, $Directory, 2, 1200,
            [ref]$messageResult) -eq [IntPtr]::Zero -or $messageResult -eq [IntPtr]::Zero) {
        throw 'FOLDER_PATH'
    }
    if (![BrowserGuideWindows]::IsWindowEnabled($button) -or
        ![BrowserGuideWindows]::PostMessage($button, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)) {
        throw 'FOLDER_PATH'
    }

    # 等 Chrome 在扩展页显示扩展标识。
    $until = [DateTime]::UtcNow.AddSeconds(9)
    while ([DateTime]::UtcNow -lt $until) {
        if (![BrowserGuideWindows]::IsWindow($dialogHandle)) {
            $card = $document.FindFirst($scope::Descendants, $extensionCardId)
            if ($card) { Write-Output 'INSTALLED'; exit 0 }
            foreach ($label in $document.FindAll($scope::Descendants, $extensionLabelId)) {
                $labelText = $label.Current.Name
                $pattern = $null
                if ($label.TryGetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern, [ref]$pattern)) {
                    $labelText = $pattern.DocumentRange.GetText(200)
                }
                if ($labelText.Contains($ExtensionId)) { Write-Output 'INSTALLED'; exit 0 }
            }
        }
        Start-Sleep -Milliseconds 150
    }
    throw 'INSTALL_NOT_CONFIRMED'
} catch {
    $code = $_.Exception.Message
    if ($code -cmatch '^[A-Z_]+$') { Write-Output $code } else { Write-Output 'AUTOMATION_FAILED' }
    exit 1
}

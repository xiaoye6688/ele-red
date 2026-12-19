#requires -Version 7.0
# 手动测试。会向桌面发送真实组合键，请先关闭准星和游戏，测试期间勿操作键盘。
# 从项目根目录运行 pwsh -File tests/hotkeys.ps1，可用 -Name 指向其他版本。
param([string]$Name = (Join-Path $PSScriptRoot '..\dist\ele-red.exe'))
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -ne 'X64') {
    throw '仅支持 Windows x64 PowerShell 7。'
}
$exe = (Resolve-Path -LiteralPath $Name).ProviderPath

if (!('EleRedInputTest' -as [type])) {
    Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class EleRedInputTest {
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string name, IntPtr title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out int id);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);
    [DllImport("user32.dll", SetLastError=true)] static extern bool RegisterHotKey(IntPtr h, int id, uint mods, uint vk);
    [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr h, int id);
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int key);
    [DllImport("user32.dll")] static extern uint SendInput(uint count, Input[] data, int size);
    public struct Rect { public int left, top, right, bottom; }
    // x64 的 INPUT 联合体从第 8 字节开始，未指定的字段清零。
    [StructLayout(LayoutKind.Explicit, Size=40)] struct Input {
        [FieldOffset(0)] public uint type;
        [FieldOffset(8)] public ushort vk;
        [FieldOffset(12)] public uint flags;
    }
    public static void CheckOwner(IntPtr h, int expected) {
        int owner;
        if (GetWindowThreadProcessId(h, out owner) == 0 || owner != expected)
            throw new Exception("窗口不属于测试实例");
    }
    public static void Notify(IntPtr h, int expected, uint msg) {
        CheckOwner(h, expected);
        IntPtr result;
        if (SendMessageTimeout(h, msg, IntPtr.Zero, IntPtr.Zero, 2, 2000, out result) == IntPtr.Zero)
            throw new Exception("窗口未响应");
    }
    public static void CheckKey(uint key, uint mods, bool busy) {
        bool taken = !RegisterHotKey(IntPtr.Zero, 912, mods, key);
        if (taken && Marshal.GetLastWin32Error() != 1409) throw new Exception("探测热键失败");
        if (!taken && !UnregisterHotKey(IntPtr.Zero, 912)) throw new Exception("释放测试热键失败");
        if (taken != busy) throw new Exception($"热键状态不符，键码 {key}，修饰键 {mods}，实际占用 {taken}");
    }
    // 用独立 ID 模拟另一个程序占用 Ctrl+Shift+Alt+右，期间不发送该组合键。
    public static void BlockRight(bool block) {
        bool ok = block ? RegisterHotKey(IntPtr.Zero, 913, 7, 39) : UnregisterHotKey(IntPtr.Zero, 913);
        if (!ok) throw new Exception("模拟占用或释放方向键失败");
    }
    public static void Press(IntPtr h, int expected, ushort vk, bool fine, int repeats) {
        CheckOwner(h, expected);
        foreach (int key in new int[]{16,17,18,91,92,37,38,39,40,73,79,80})
            if (GetAsyncKeyState(key) < 0) throw new Exception("请松开按键后重试");
        CheckKey(vk, fine ? 7u : 6u, true);
        var data = new List<Input>();
        ushort[] keys = fine ? new ushort[]{17,16,18,vk} : new ushort[]{17,16,vk};
        // 方向键带扩展标志。按住时重复按下事件，最后按相反顺序释放。
        foreach (ushort key in keys)
            for (int n=0; n < (key==vk ? repeats : 1); n++)
                data.Add(new Input{type=1, vk=key, flags=(key>=37 && key<=40) ? 1u : 0u});
        Array.Reverse(keys);
        foreach (ushort key in keys)
            data.Add(new Input{type=1, vk=key, flags=(key>=37 && key<=40) ? 3u : 2u});
        if (SendInput((uint)data.Count, data.ToArray(), 40) != data.Count)
            throw new Exception("组合键发送不完整");
    }
}
'@
}

function Assert-Hotkeys([bool]$Busy) {
    foreach ($key in 37..40) {
        [EleRedInputTest]::CheckKey($key, 6, $Busy)
        [EleRedInputTest]::CheckKey($key, 7, $Busy)
    }
}

function Assert-AllKeys([bool]$Busy) {
    Assert-Hotkeys $Busy
    foreach ($key in 73,79,80) { [EleRedInputTest]::CheckKey($key, 6, $Busy) }
}

function Start-TestOverlay([switch]$Conflict) {
    if ((Get-Process ele-red,CrossFire,CF -ErrorAction SilentlyContinue) -or
        [EleRedInputTest]::FindWindow('EleRed.Native.2', 0) -ne [IntPtr]::Zero) {
        throw '请先退出已运行的准星和游戏。'
    }
    Assert-AllKeys $false
    if ($Conflict) { [EleRedInputTest]::BlockRight($true) }
    try {
        $script:proc = [Diagnostics.Process]::Start($startInfo)
        $deadline = [DateTime]::UtcNow.AddSeconds(5)
        do {
            if ($proc.HasExited -or [DateTime]::UtcNow -gt $deadline) { throw '测试窗口启动失败' }
            Start-Sleep -Milliseconds 50
            $script:hwnd = [EleRedInputTest]::FindWindow('EleRed.Native.2', 0)
        } until ([EleRedInputTest]::IsWindowVisible($hwnd))
        [EleRedInputTest]::CheckOwner($hwnd, $proc.Id)
        Start-Sleep -Milliseconds 100
    } finally {
        if ($Conflict) { [EleRedInputTest]::BlockRight($false) }
    }
    if ($Conflict) {
        [EleRedInputTest]::CheckKey(39, 7, $false)
        Start-Sleep -Milliseconds 3400
    }
    Assert-AllKeys $true
}

function Stop-TestOverlay {
    [EleRedInputTest]::Notify($hwnd, $proc.Id, 0x10) # WM_CLOSE
    if (!$proc.WaitForExit(2500) -or $proc.ExitCode -ne 0) { throw '测试实例未正常退出' }
    Assert-AllKeys $false
}

function Assert-Offset([double]$X, [double]$Y) {
    $r = [EleRedInputTest+Rect]::new()
    $deadline = [DateTime]::UtcNow.AddSeconds(2)
    do {
        Start-Sleep -Milliseconds 20
        [EleRedInputTest]::CheckOwner($hwnd, $proc.Id)
        if (![EleRedInputTest]::GetWindowRect($hwnd, [ref]$r)) { throw '读取窗口位置失败' }
        $dx = ($r.left + $r.right - [EleRedInputTest]::GetSystemMetrics(0)) / 2
        $dy = ($r.top + $r.bottom - [EleRedInputTest]::GetSystemMetrics(1)) / 2
        if ($dx -eq $X -and $dy -eq $Y) { return }
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "预期偏移 ($X, $Y)，实际 ($dx, $dy)"
}

function Assert-Saved([double]$X, [double]$Y) {
    $values = Get-Content -LiteralPath $config -Raw | ConvertFrom-Json
    if ($values.Count -ne 2 -or $values[0] -ne $X -or $values[1] -ne $Y) {
        throw "预期保存 ($X, $Y)，实际 ($values)"
    }
}

function Send-TestKey([int]$Key, [bool]$Fine = $false, [int]$Repeat = 1) {
    [EleRedInputTest]::Press($hwnd, $proc.Id, $Key, $Fine, $Repeat)
}

# 只对子进程设置独立配置目录，重启测试复用同一目录。
$temp = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) "ele-red-$([guid]::NewGuid())")
$config = Join-Path $temp.FullName 'ele-red\offset.json'
$startInfo = [Diagnostics.ProcessStartInfo]::new($exe)
$startInfo.UseShellExecute = $false
$startInfo.WindowStyle = 'Hidden'
$startInfo.Environment['LOCALAPPDATA'] = $temp.FullName
$proc = $null
$oldDpi = [EleRedInputTest]::SetThreadDpiAwarenessContext(-4)
try {
    Start-TestOverlay
    Assert-Offset 0.5 0.5
    Send-TestKey 37 $true
    Assert-Offset 0 0.5
    Send-TestKey 38 $true
    Assert-Offset 0 0
    Send-TestKey 39 $true
    Assert-Offset 0.5 0
    Send-TestKey 40 $true
    Assert-Offset 0.5 0.5
    Send-TestKey 39 $true 8
    Assert-Offset 4.5 0.5
    [EleRedInputTest]::Notify($hwnd, $proc.Id, 0x7E) # WM_DISPLAYCHANGE
    Assert-Offset 4.5 0.5
    Send-TestKey 38
    Assert-Offset 4.5 -0.5
    Start-Sleep -Milliseconds 650 # 等待 250 ms 自动保存及文件写入
    Assert-Saved 4.5 -0.5

    Send-TestKey 79 # Ctrl+Shift+O
    Start-Sleep -Milliseconds 150
    if ([EleRedInputTest]::IsWindowVisible($hwnd)) { throw '隐藏失败' }
    Assert-Hotkeys $false
    foreach ($key in 73,80) { [EleRedInputTest]::CheckKey($key, 6, $false) }
    Send-TestKey 79
    Start-Sleep -Milliseconds 150
    if (![EleRedInputTest]::IsWindowVisible($hwnd)) { throw '恢复显示失败' }
    Assert-AllKeys $true
    Assert-Offset 4.5 -0.5

    # 更改后立即退出，不等自动保存计时器触发。
    Send-TestKey 37 $true
    Assert-Offset 4 -0.5
    Stop-TestOverlay
    Assert-Saved 4 -0.5
    Start-TestOverlay -Conflict
    Assert-Offset 4 -0.5
    Send-TestKey 39 $true
    Assert-Offset 4.5 -0.5
    Send-TestKey 80 # Ctrl+Shift+P
    Assert-Offset 0.5 0.5
    Stop-TestOverlay
    Assert-Saved 0.5 0.5
    '热键、冲突恢复、位置恢复和自动保存测试通过。'
} finally {
    [void][EleRedInputTest]::SetThreadDpiAwarenessContext($oldDpi)
    # 异常时只清理本次启动的进程和新建的临时目录。
    if ($proc -and !$proc.HasExited) {
        $proc.Kill()
        [void]$proc.WaitForExit(2000)
    }
    if (Test-Path -LiteralPath $config) { Remove-Item -LiteralPath $config -Force }
    $dir = Join-Path $temp.FullName 'ele-red'
    if (Test-Path -LiteralPath $dir) { [IO.Directory]::Delete($dir) }
    [IO.Directory]::Delete($temp.FullName)
}

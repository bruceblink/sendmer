param(
    [Parameter(Mandatory=$true)][uint32]$ProcessId,
    [Parameter(Mandatory=$true)][string]$ReadyPath,
    [Parameter(Mandatory=$true)][string]$ReleasePath,
    [Parameter(Mandatory=$true)][string]$ErrorPath
)

$ErrorActionPreference = 'Stop'
$source = @'
using System;
using System.Runtime.InteropServices;

public static class SendmerDebugPause
{
    [StructLayout(LayoutKind.Sequential)]
    public struct DebugEvent
    {
        public UInt32 Code;
        public UInt32 ProcessId;
        public UInt32 ThreadId;
        public UInt32 AlignmentPadding;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst=160)]
        public Byte[] Data;
    }

    [DllImport("kernel32.dll", SetLastError=true)]
    public static extern bool DebugActiveProcess(UInt32 processId);

    [DllImport("kernel32.dll", SetLastError=true)]
    public static extern bool DebugActiveProcessStop(UInt32 processId);

    [DllImport("kernel32.dll", SetLastError=true)]
    public static extern bool DebugSetProcessKillOnExit(bool killOnExit);

    [DllImport("kernel32.dll", SetLastError=true)]
    public static extern bool WaitForDebugEvent(out DebugEvent debugEvent, UInt32 milliseconds);

    [DllImport("kernel32.dll", SetLastError=true)]
    public static extern bool ContinueDebugEvent(UInt32 processId, UInt32 threadId, UInt32 continueStatus);
}
'@

try {
    Add-Type -TypeDefinition $source
    if (-not [SendmerDebugPause]::DebugActiveProcess($ProcessId)) {
        throw "DebugActiveProcess failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    }
    [void][SendmerDebugPause]::DebugSetProcessKillOnExit($true)

    $event = New-Object SendmerDebugPause+DebugEvent
    $event.Data = New-Object byte[] 160
    while ($true) {
        if (-not [SendmerDebugPause]::WaitForDebugEvent([ref]$event, 10000)) {
            throw "WaitForDebugEvent failed or timed out: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
        }
        if ($event.ProcessId -ne $ProcessId) {
            throw "unexpected debug process id $($event.ProcessId)"
        }
        $status = [uint32]0x00010002
        if ($event.Code -eq 1) {
            # DEBUG_EVENT.u.Exception is EXCEPTION_DEBUG_INFO. The managed
            # ByValArray may expose the native union at offset 0 or 4,
            # depending on the host's union alignment. Accept only a
            # first-chance EXCEPTION_BREAKPOINT in either x64 layout.
            $breakpoint = 2147483651
            $codeAtZero = [BitConverter]::ToUInt32($event.Data, 0)
            $firstAtZero = [BitConverter]::ToUInt32($event.Data, 152)
            $codeAtFour = [BitConverter]::ToUInt32($event.Data, 4)
            $firstAtFour = [BitConverter]::ToUInt32($event.Data, 156)
            $isBreakpoint = (($codeAtZero -eq $breakpoint) -and ($firstAtZero -ne 0)) -or
                (($codeAtFour -eq $breakpoint) -and ($firstAtFour -ne 0))
            if ($isBreakpoint) {
                [System.IO.File]::WriteAllText($ReadyPath, "breakpoint")
                while (-not [System.IO.File]::Exists($ReleasePath)) {
                    Start-Sleep -Milliseconds 10
                }
                if (-not [SendmerDebugPause]::ContinueDebugEvent($ProcessId, $event.ThreadId, ([uint32]0x00010002))) {
                    throw "ContinueDebugEvent failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
                }
                if (-not [SendmerDebugPause]::DebugActiveProcessStop($ProcessId)) {
                    throw "DebugActiveProcessStop failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
                }
                exit 0
            }
            $status = [uint32]2147549185
        }
        if (-not [SendmerDebugPause]::ContinueDebugEvent($ProcessId, $event.ThreadId, $status)) {
            throw "ContinueDebugEvent failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
        }
        if ($event.Code -eq 5) {
            throw "test-owned sender exited during attach"
        }
    }
} catch {
    try { [System.IO.File]::WriteAllText($ErrorPath, $_.Exception.ToString()) } catch {}
    exit 1
}

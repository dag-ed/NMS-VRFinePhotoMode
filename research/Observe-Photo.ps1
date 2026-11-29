# Windows x64, stock NMS 7.14. Writes a new CSV only if -Csv is supplied.
[CmdletBinding()]
param(
    [ValidateRange(1,3600)][int]$Seconds = 45,
    [string]$Csv,
    [switch]$CameraNodes,
    [switch]$CheckBuild,
    [string]$GameExe = "E:\SteamLibrary\steamapps\common\No Man's Sky\Binaries\NMS.exe"
)
$ErrorActionPreference = 'Stop'
if (![Environment]::Is64BitProcess) { throw 'Use 64-bit PowerShell.' }
$expected = '092236962EE050E419424699B5C343A0173F7773D5AD0866B7EC366D334C07D4'
$exe = (Get-Item -LiteralPath $GameExe).FullName
if ((Get-FileHash -LiteralPath $exe).Hash -ne $expected) { throw 'Unsupported NMS.exe build.' }

if (-not ('NmsPhoto714.Observer' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
namespace NmsPhoto714 {
    public sealed class Observer : IDisposable {
        [DllImport("kernel32", SetLastError=true)]
        private static extern SafeProcessHandle OpenProcess(uint access, bool inherit, int id);
        [DllImport("kernel32", SetLastError=true)]
        private static extern bool ReadProcessMemory(SafeProcessHandle process, IntPtr address,
            [Out] byte[] data, UIntPtr length, out UIntPtr read);
        private readonly SafeProcessHandle process;
        private readonly long image;
        public Observer(int pid, long baseAddress) {
            process = OpenProcess(0x0010, false, pid); // PROCESS_VM_READ
            if (process.IsInvalid) throw new Win32Exception(Marshal.GetLastWin32Error());
            image = baseAddress;
        }
        private byte[] Read(long address, int length) {
            var data = new byte[length];
            UIntPtr count;
            if (!ReadProcessMemory(process, new IntPtr(address), data, (UIntPtr)(uint)length, out count))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            if (count.ToUInt64() != (ulong)length) throw new Win32Exception(299); // ERROR_PARTIAL_COPY
            return data;
        }
        public uint[] Sample() {
            long app = BitConverter.ToInt64(Read(image + 0x6f6c288, 8), 0);
            if (app == 0) return null;
            long photo = app + 0x87f920 + 0x1ef60;
            byte[] ui = Read(photo + 0x9a4, 12);
            byte[] resources = Read(photo + 0x70, 8);
            byte[] pause = Read(image + 0x6f77b24, 7);
            uint mode = BitConverter.ToUInt32(Read(image + 0x6ef0160, 4), 0);
            uint allow = Read(image + 0x534c48b, 1)[0];
            if (app != BitConverter.ToInt64(Read(image + 0x6f6c288, 8), 0) ||
                BitConverter.ToUInt32(ui, 0) != BitConverter.ToUInt32(Read(photo + 0x9a4, 4), 0))
                return null;
            return new uint[] {mode, BitConverter.ToUInt32(ui, 0), BitConverter.ToUInt32(ui, 4),
                BitConverter.ToUInt32(ui, 8), allow, pause[1], pause[0], pause[2], pause[4],
                pause[6], BitConverter.ToUInt32(resources, 0), BitConverter.ToUInt32(resources, 4)};
        }
        private long Ptr(long address) { return BitConverter.ToInt64(Read(address, 8), 0); }
        private uint Word(long address) { return BitConverter.ToUInt32(Read(address, 4), 0); }
        private uint[] Node(long manager, uint handle) {
            uint invalid = 0x7ffff, index = handle & invalid;
            var absent = new uint[] {handle, 0, invalid};
            if (index == invalid || (handle >> 19) == 0) return absent;
            long indices = Ptr(manager + 0xe8), generations = Ptr(manager + 0xf0);
            if (indices == 0 || generations == 0) return absent;
            int slot = unchecked((int)Word(indices + index * 4L));
            if (slot < 0 || BitConverter.ToUInt16(Read(generations + index * 2L, 2), 0) != (handle >> 19))
                return absent;
            long component = Ptr(Ptr(manager + 0x90) + slot * 8L);
            if (component == 0 || Word(component + 8) != handle) return absent;
            uint type = Read(Ptr(manager + 0xa0) + slot, 1)[0];
            uint parent = Word(Ptr(manager + 0x70) + slot * 20L + 4);
            if (Word(indices + index * 4L) != (uint)slot || Word(component + 8) != handle) return absent;
            return new uint[] {handle, type, parent};
        }
        public uint[] SampleCameras() {
            long app = Ptr(image + 0x6f6c288), manager = Ptr(image + 0x6efe830);
            if (app == 0 || manager == 0) return null;
            long view = app + 0x930d18;
            byte[] handles = Read(view, 16);
            uint hdri = Word(image + 0x50f81c8);
            var values = new System.Collections.Generic.List<uint>();
            values.Add(Word(image + 0x6ef0160));
            values.Add(Read(image + 0x50f81cc, 1)[0]);
            for (int offset = 0; offset < 16; offset += 4)
                values.AddRange(Node(manager, BitConverter.ToUInt32(handles, offset)));
            values.AddRange(Node(manager, hdri));
            long photo = app + 0x87f920 + 0x1ef60;
            values.Add(Word(photo + 0x9a4));
            values.Add(Word(photo + 0x70));
            values.Add(Word(photo + 0x74));
            values.Add(Word(app + 0x930d10 + 0x18));
            if (app != Ptr(image + 0x6f6c288) || manager != Ptr(image + 0x6efe830) ||
                hdri != Word(image + 0x50f81c8) || !BitConverter.ToString(handles).Equals(BitConverter.ToString(Read(view, 16))))
                return null;
            return values.ToArray();
        }
        public void Dispose() { process.Dispose(); }
    }
}
'@
}
if ($CheckBuild) {
    'Observer compiled. Stock 7.14 executable verified. No game process opened.'
    return
}
$matchesGame = @(Get-Process -Name NMS -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe })
if ($matchesGame.Count -ne 1) { throw 'Expected one running instance of the verified NMS.exe.' }
$game = $matchesGame[0]
$observer = [NmsPhoto714.Observer]::new($game.Id, $game.MainModule.BaseAddress.ToInt64())
$names = 'mode','ui_state','ui_previous','ui_requested','allow_pause','pause_request',
         'engine_pause_result','flag_26','flag_28','flag_2a','photo_target','photo_pipeline'
if ($CameraNodes) {
    $names = @('mode','hdri_initialized')
    foreach ($node in 'main','left','right','group','hdri') {
        $names += @("${node}_handle","${node}_type","${node}_parent")
    }
    $names += @('ui_state','photo_target','photo_pipeline','main_pipeline')
}
$collect = {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while (!$game.HasExited -and $timer.Elapsed.TotalSeconds -lt $Seconds) {
        $sample = $null
        try { $sample = if ($CameraNodes) { $observer.SampleCameras() } else { $observer.Sample() } }
        catch {
            if ($game.HasExited) { break }
            $cause = $_.Exception.GetBaseException()
            if ($cause -isnot [System.ComponentModel.Win32Exception] -or
                $cause.NativeErrorCode -notin 299,487,998) { throw }
        }
        $row = [ordered]@{elapsed_ms = $timer.ElapsedMilliseconds; valid = ($null -ne $sample)}
        for ($i = 0; $i -lt $names.Count; $i++) {
            $row[$names[$i]] = if ($null -ne $sample) { $sample[$i] }
        }
        [pscustomobject]$row
        Start-Sleep -Milliseconds 100
    }
}
try {
    if ($Csv) { & $collect | Export-Csv -LiteralPath $Csv -NoClobber -NoTypeInformation -Encoding utf8 }
    else { & $collect }
} finally { $observer.Dispose(); $game.Dispose() }

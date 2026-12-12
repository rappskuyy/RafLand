# rafLand system helper.
# Long-running: prints one JSON line per tick (media, volume, camera/mic) to stdout,
# reads commands from stdin: play | next | prev | seek <sec> | vol <0..1> | mute | wall <path> | theme <dark|light>
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

Add-Type -AssemblyName System.Runtime.WindowsRuntime
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
[Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioEndpointVolume {
  int f(); int g(); int h(); int i();
  int SetMasterVolumeLevelScalar(float fLevel, Guid pguidEventContext);
  int j();
  int GetMasterVolumeLevelScalar(out float pfLevel);
  int k(); int l(); int m(); int n();
  int SetMute([MarshalAs(UnmanagedType.Bool)] bool bMute, Guid pguidEventContext);
  int GetMute(out bool pbMute);
}
[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice { int Activate(ref Guid id, int clsCtx, int activationParams, out IAudioEndpointVolume aev); }
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator { int f(); int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint); }
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorComObject { }
public static class RafAudio {
  static IAudioEndpointVolume Vol() {
    var en = new MMDeviceEnumeratorComObject() as IMMDeviceEnumerator;
    IMMDevice dev = null; Marshal.ThrowExceptionForHR(en.GetDefaultAudioEndpoint(0, 1, out dev));
    IAudioEndpointVolume epv = null; var id = typeof(IAudioEndpointVolume).GUID;
    Marshal.ThrowExceptionForHR(dev.Activate(ref id, 23, 0, out epv)); return epv;
  }
  public static float Get() { float v = -1; Vol().GetMasterVolumeLevelScalar(out v); return v; }
  public static void Set(float v) { Vol().SetMasterVolumeLevelScalar(v, Guid.Empty); }
  public static bool Muted() { bool m = false; Vol().GetMute(out m); return m; }
  public static void Mute(bool m) { Vol().SetMute(m, Guid.Empty); }
}
public static class RafWall {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int SystemParametersInfo(int uAction, int uParam, string lpvParam, int fuWinIni);
  public static void Set(string p) { SystemParametersInfo(20, 0, p, 3); }
}
"@

$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
  $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Await($op, [Type]$t) { $task = $asTask.MakeGenericMethod($t).Invoke($null, @($op)); $task.Wait(4000) | Out-Null; $task.Result }

$mgr = $null
try {
  [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime] | Out-Null
  [Windows.Storage.Streams.IRandomAccessStreamWithContentType, Windows.Storage.Streams, ContentType = WindowsRuntime] | Out-Null
  [Windows.Storage.Streams.IInputStream, Windows.Storage.Streams, ContentType = WindowsRuntime] | Out-Null
  $script:asStreamForRead = [System.IO.WindowsRuntimeStreamExtensions].GetMethod('AsStreamForRead', [Type[]]@([Windows.Storage.Streams.IInputStream]))
  $mgr = Await ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
} catch {}

function Get-Thumb($props) {
  try {
    if (-not $props.Thumbnail) { return $null }
    $s = Await ($props.Thumbnail.OpenReadAsync()) ([Windows.Storage.Streams.IRandomAccessStreamWithContentType])
    # PowerShell can't resolve the overload on a WinRT RCW, so call it through reflection.
    $net = $script:asStreamForRead.Invoke($null, @($s))
    $ms = New-Object System.IO.MemoryStream; $net.CopyTo($ms)
    $b = $ms.ToArray(); $net.Dispose()
    if ($b.Length -gt 0 -and $b.Length -lt 1500000) { return 'data:image/png;base64,' + [Convert]::ToBase64String($b) }
  } catch {}
  return $null
}

function In-Use($cap) {
  $roots = @("HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\$cap",
             "HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\$cap\NonPackaged")
  foreach ($r in $roots) {
    foreach ($k in (Get-ChildItem $r -ErrorAction SilentlyContinue)) {
      $p = Get-ItemProperty $k.PSPath -ErrorAction SilentlyContinue
      if ($p -and $p.LastUsedTimeStart -gt 0 -and $p.LastUsedTimeStop -eq 0) { return $true }
    }
  }
  return $false
}

# Console.In.ReadLineAsync blocks on .NET Framework; a StreamReader over the raw stdin stream is truly async.
$reader = New-Object System.IO.StreamReader([Console]::OpenStandardInput(), [System.Text.Encoding]::UTF8)
$pending = $reader.ReadLineAsync()
$lastKey = ''; $thumb = $null; $tick = 0; $cam = $false; $mic = $false

while ($true) {
  # ---- commands ----
  while ($pending.IsCompleted) {
    $line = $pending.Result
    if ($null -eq $line) { exit 0 }
    $parts = $line.Trim().Split(' ', 2)
    $s = $null; if ($mgr) { $s = $mgr.GetCurrentSession() }
    switch ($parts[0]) {
      'play' { if ($s) { Await ($s.TryTogglePlayPauseAsync()) ([bool]) | Out-Null } }
      'next' { if ($s) { Await ($s.TrySkipNextAsync()) ([bool]) | Out-Null } }
      'prev' { if ($s) { Await ($s.TrySkipPreviousAsync()) ([bool]) | Out-Null } }
      'seek' { if ($s) { $ticks = [long]([double]$parts[1] * 10000000); Await ($s.TryChangePlaybackPositionAsync($ticks)) ([bool]) | Out-Null } }
      'vol'  { [RafAudio]::Set([float]$parts[1]) }
      'mute' { [RafAudio]::Mute(-not [RafAudio]::Muted()) }
      'wall' { [RafWall]::Set($parts[1]) }
      'theme' {
        $v = if ($parts[1] -eq 'dark') { 0 } else { 1 }
        $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
        Set-ItemProperty $key -Name AppsUseLightTheme -Value $v
        Set-ItemProperty $key -Name SystemUsesLightTheme -Value $v
      }
    }
    $pending = $reader.ReadLineAsync()
  }

  # ---- state ----
  $out = @{ t = 'state'; media = $null; vol = -1; muted = $false; cam = $cam; mic = $mic }
  try { $out.vol = [math]::Round([RafAudio]::Get(), 3); $out.muted = [RafAudio]::Muted() } catch {}
  if ($mgr) {
    try {
      $s = $mgr.GetCurrentSession()
      if ($s) {
        $props = Await ($s.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties])
        $info = $s.GetPlaybackInfo(); $tl = $s.GetTimelineProperties()
        $playing = ($info.PlaybackStatus.ToString() -eq 'Playing')
        $pos = $tl.Position.TotalSeconds
        if ($playing -and $tl.LastUpdatedTime.Year -gt 2000) { $pos += ([DateTimeOffset]::Now - $tl.LastUpdatedTime).TotalSeconds }
        $dur = ($tl.EndTime - $tl.StartTime).TotalSeconds
        $key = "$($props.Title)|$($props.Artist)"
        if ($key -ne $lastKey) { $lastKey = $key; $thumb = Get-Thumb $props }
        $out.media = @{ title = $props.Title; artist = $props.Artist; album = $props.AlbumTitle; app = $s.SourceAppUserModelId;
          playing = $playing; pos = [math]::Round([math]::Max(0, [math]::Min($pos, [math]::Max($dur, $pos))), 2); dur = [math]::Round($dur, 2); thumb = $thumb; key = $key }
      }
    } catch {}
  }
  if ($tick % 5 -eq 0) { $cam = In-Use 'webcam'; $mic = In-Use 'microphone'; $out.cam = $cam; $out.mic = $mic }
  $tick++
  [Console]::Out.WriteLine(($out | ConvertTo-Json -Compress -Depth 4))
  [Console]::Out.Flush()
  Start-Sleep -Milliseconds 700
}

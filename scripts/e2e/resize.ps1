# Pone el área útil de la ventana principal del proceso indicado en un tamaño lógico dado (el
# sistema solo respeta el mínimo de la ventana al arrastrar el borde, no al fijar el tamaño: por
# eso se pide el mínimo exacto). Escribe el área útil que quedó, en píxeles físicos (ancho x alto).
# Sale con 1 si no encuentra la ventana o si `SetWindowPos` falla.
# Uso: resize.ps1 -ProcessId <pid> -LogicalWidth 1216 -LogicalHeight 768
param([int]$ProcessId, [double]$LogicalWidth, [double]$LogicalHeight)
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Win {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", SetLastError = true)] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint flags);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
}
'@
[Win]::SetProcessDPIAware() | Out-Null
$p = Get-Process -Id $ProcessId
$h = [IntPtr]::Zero
for ($i = 0; $i -lt 40 -and $h -eq [IntPtr]::Zero; $i++) {
  $p.Refresh(); $h = $p.MainWindowHandle
  if ($h -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 250 }
}
if ($h -eq [IntPtr]::Zero) { Write-Output 'SIN VENTANA'; exit 1 }
$dpi = [Win]::GetDpiForWindow($h) / 96.0
$w = New-Object Win+RECT
$c = New-Object Win+RECT
[Win]::GetWindowRect($h, [ref]$w) | Out-Null
[Win]::GetClientRect($h, [ref]$c) | Out-Null
$frameW = ($w.R - $w.L) - ($c.R - $c.L)
$frameH = ($w.B - $w.T) - ($c.B - $c.T)
$outW = [int][Math]::Round($LogicalWidth * $dpi) + $frameW
$outH = [int][Math]::Round($LogicalHeight * $dpi) + $frameH
# SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE
if (-not [Win]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, $outW, $outH, 0x0016)) {
  Write-Output ("SetWindowPos falló (error {0})" -f [Runtime.InteropServices.Marshal]::GetLastWin32Error())
  exit 1
}
Start-Sleep -Milliseconds 400
[Win]::GetClientRect($h, [ref]$c) | Out-Null
Write-Output ("{0}x{1} (dpi {2})" -f ($c.R - $c.L), ($c.B - $c.T), $dpi)

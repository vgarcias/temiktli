# Pasa a otra ventana (la barra de tareas) y vuelve a la principal del proceso indicado, como al
# cambiar de programa. Escribe si quedó delante.
# Uso: focus.ps1 -ProcessId <pid>
param([int]$ProcessId)
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Win {
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string name);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  // Windows solo deja cambiar la ventana de delante a quien acaba de recibir una pulsación: se
  // simula una de una tecla que no hace nada (F24).
  public static void Front(IntPtr h) {
    keybd_event(0x87, 0, 0, UIntPtr.Zero);
    keybd_event(0x87, 0, 2, UIntPtr.Zero);
    SetForegroundWindow(h);
  }
}
'@
$h = (Get-Process -Id $ProcessId).MainWindowHandle
if ($h -eq [IntPtr]::Zero) { Write-Output 'SIN VENTANA'; exit 1 }
[Win]::Front([Win]::FindWindow('Shell_TrayWnd', $null))
Start-Sleep -Milliseconds 400
$left = [Win]::GetForegroundWindow() -ne $h
[Win]::Front($h)
Start-Sleep -Milliseconds 400
Write-Output ('fuera: ' + $left + ', delante: ' + ([Win]::GetForegroundWindow() -eq $h))

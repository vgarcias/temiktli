# Responde al siguiente diálogo nativo (#32770) del proceso indicado: en uno de archivo pone
# la ruta y pulsa Abrir/Guardar; en una confirmación pulsa el botón dado (6 = Sí, 7 = No).
# Uso: dialog.ps1 -ProcessId <pid> [-Path <ruta>] [-Button <id>] [-TimeoutSec 15]
param([int]$ProcessId, [string]$Path = '', [string]$Button = '1', [int]$TimeoutSec = 15)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Dlg {
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
}
'@
$A = [System.Windows.Automation.AutomationElement]
$root = $A::RootElement
$cond = New-Object System.Windows.Automation.AndCondition(
  (New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, $ProcessId)),
  (New-Object System.Windows.Automation.PropertyCondition($A::ClassNameProperty, '#32770')))
$mine = New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, $ProcessId)
$window = New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Window)
# Un diálogo suelto cuelga del escritorio; el que tiene dueña, de la ventana de la aplicación.
$find = {
  $d = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
  if (-not $d) {
    foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $mine)) {
      $d = $w.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
      if ($d) { break }
      # El de una ventana de herramienta, que a su vez es de la principal, cuelga un nivel más abajo.
      foreach ($o in $w.FindAll([System.Windows.Automation.TreeScope]::Children, $window)) {
        $d = $o.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
        if ($d) { break }
      }
      if ($d) { break }
    }
  }
  $d
}
$end = (Get-Date).AddSeconds($TimeoutSec)
$dlg = $null
while (-not $dlg -and (Get-Date) -lt $end) {
  $dlg = & $find
  if (-not $dlg) { Start-Sleep -Milliseconds 200 }
}
if (-not $dlg) { Write-Output 'SIN DIALOGO'; exit 1 }
Start-Sleep -Milliseconds 400
$name = $dlg.Current.Name
# ¿Bloquea la ventana de la aplicación mientras está abierto?
$owner = [Dlg]::GetWindow([IntPtr]$dlg.Current.NativeWindowHandle, 4)
$note = if ($owner -ne [IntPtr]::Zero -and -not [Dlg]::IsWindowEnabled($owner)) { ' (ventana bloqueada)' } else { '' }
# Todo va por mensajes a este diálogo, nunca con pulsaciones de teclado: si no está delante, las
# pulsaciones las recibiría otro programa del escritorio.
$hwnd = [IntPtr]$dlg.Current.NativeWindowHandle
if ($Path) {
  # El cuadro del nombre: 1148 en «Abrir», 1001 en «Guardar como».
  $edit = $null
  foreach ($id in '1148', '1001') {
    $edit = $dlg.FindFirst([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.AndCondition(
      (New-Object System.Windows.Automation.PropertyCondition($A::AutomationIdProperty, $id)),
      (New-Object System.Windows.Automation.PropertyCondition($A::ClassNameProperty, 'Edit')))))
    if ($edit) { break }
  }
  if (-not $edit) { Write-Output ('SIN CUADRO DE NOMBRE ' + $name); exit 1 }
  $box = [IntPtr]$edit.Current.NativeWindowHandle
  [Dlg]::SendMessage($box, 0x000C, [IntPtr]::Zero, $Path) | Out-Null   # WM_SETTEXT
  Start-Sleep -Milliseconds 300
  [Dlg]::PostMessage($hwnd, 0x0111, [IntPtr]1, [Dlg]::GetDlgItem($hwnd, 1)) | Out-Null   # WM_COMMAND, IDOK
} elseif (($item = [Dlg]::GetDlgItem($hwnd, [int]$Button)) -ne [IntPtr]::Zero) {
  # Un cuadro de mensaje corriente.
  [Dlg]::PostMessage($hwnd, 0x0111, [IntPtr][int]$Button, $item) | Out-Null
} else {
  # Un diálogo de tareas: TDM_CLICK_BUTTON.
  [Dlg]::PostMessage($hwnd, 0x0466, [IntPtr][int]$Button, [IntPtr]::Zero) | Out-Null
}
# Que el diálogo se haya cerrado de verdad.
$end = (Get-Date).AddSeconds(5)
while ((Get-Date) -lt $end) {
  $still = & $find
  if (-not $still -or $still.Current.Name -ne $name) { Write-Output ('OK ' + $name + $note); exit 0 }
  Start-Sleep -Milliseconds 200
}
Write-Output ('SIGUE ABIERTO ' + $name); exit 1

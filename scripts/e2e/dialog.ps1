# Responde al siguiente diálogo nativo (#32770) del proceso indicado: en uno de archivo escribe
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
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
}
'@
$A = [System.Windows.Automation.AutomationElement]
$root = $A::RootElement
$cond = New-Object System.Windows.Automation.AndCondition(
  (New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, $ProcessId)),
  (New-Object System.Windows.Automation.PropertyCondition($A::ClassNameProperty, '#32770')))
$mine = New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, $ProcessId)
# Un diálogo suelto cuelga del escritorio; el que tiene dueña, de la ventana de la aplicación.
$find = {
  $d = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
  if (-not $d) {
    foreach ($w in $root.FindAll([System.Windows.Automation.TreeScope]::Children, $mine)) {
      $d = $w.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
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
$byId = { param($id) $dlg.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
  (New-Object System.Windows.Automation.PropertyCondition($A::AutomationIdProperty, $id))) }
$name = $dlg.Current.Name
# ¿Bloquea la ventana de la aplicación mientras está abierto?
$owner = [Dlg]::GetWindow([IntPtr]$dlg.Current.NativeWindowHandle, 4)
$note = if ($owner -ne [IntPtr]::Zero -and -not [Dlg]::IsWindowEnabled($owner)) { ' (ventana bloqueada)' } else { '' }
if ($Path) {
  # El diálogo de archivos abre con el foco en el nombre: se escribe como lo haría una persona.
  Add-Type -AssemblyName System.Windows.Forms
  try { $dlg.SetFocus() } catch { }   # algunos no aceptan el foco por automatización: ya lo tienen
  Start-Sleep -Milliseconds 300
  $keys = ($Path -replace '([+^%~(){}\[\]])', '{$1}')
  [System.Windows.Forms.SendKeys]::SendWait('^a')
  [System.Windows.Forms.SendKeys]::SendWait($keys)
  Start-Sleep -Milliseconds 200
  [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
} elseif (($hwnd = [IntPtr]$dlg.Current.NativeWindowHandle) -ne [IntPtr]::Zero -and ($item = [Dlg]::GetDlgItem($hwnd, [int]$Button)) -ne [IntPtr]::Zero) {
  # Un cuadro de mensaje corriente: se le manda la pulsación (WM_COMMAND) sin depender del foco.
  [Dlg]::PostMessage($hwnd, 0x0111, [IntPtr][int]$Button, $item) | Out-Null
} else {
  $btn = & $byId $Button
  if (-not $btn) { Write-Output "SIN BOTON $Button"; exit 1 }
  try {
    $btn.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
  } catch {
    # Diálogo de tareas: sus botones no se pueden pulsar por automatización. Se enfoca el
    # botón pedido y se pulsa Espacio, como con el teclado.
    Add-Type -AssemblyName System.Windows.Forms
    try { $btn.SetFocus() } catch { }
    Start-Sleep -Milliseconds 200
    [System.Windows.Forms.SendKeys]::SendWait(' ')
  }
}
# Que el diálogo se haya cerrado de verdad.
$end = (Get-Date).AddSeconds(5)
while ((Get-Date) -lt $end) {
  $still = & $find
  if (-not $still -or $still.Current.Name -ne $name) { Write-Output ('OK ' + $name + $note); exit 0 }
  Start-Sleep -Milliseconds 200
}
Write-Output ('SIGUE ABIERTO ' + $name); exit 1

# SPDX-License-Identifier: GPL-3.0-or-later
# Diálogos nativos do aplicativo (classe #32770): lista e envia teclas.
# Uso: janelas.ps1 [listar] | janelas.ps1 teclas <janela> "{ENTER}"
param([string]$acao = "listar", [long]$janela = 0, [string]$teclas = "")
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public class Jan { public delegate bool E(IntPtr h, IntPtr l);
[DllImport("user32.dll")] static extern bool EnumWindows(E f, IntPtr l);
[DllImport("user32.dll")] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
[DllImport("user32.dll")] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
[DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
public static List<string> Lista(uint[] pids){ var r=new List<string>(); EnumWindows((h,l)=>{ if(IsWindowVisible(h)){ uint p; GetWindowThreadProcessId(h,out p); if(Array.IndexOf(pids,p)>=0){ var t=new StringBuilder(256); var c=new StringBuilder(256); GetWindowText(h,t,256); GetClassName(h,c,256); r.Add(h+" | "+c+" | "+t);} } return true;}, IntPtr.Zero); return r; } }
"@
if ($acao -eq "teclas") {
  [Jan]::SetForegroundWindow([IntPtr]$janela) | Out-Null
  Start-Sleep -Milliseconds 400
  (New-Object -ComObject WScript.Shell).SendKeys($teclas)
  Start-Sleep -Milliseconds 1500
}
[Jan]::Lista([uint32[]](Get-Process meu-leitor-pdf).Id) | Where-Object { $_ -like "*#32770*" }

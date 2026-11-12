param([int]$ProcId)
# Private working set (Task Manager "Memory" column) and private bytes of one process, in MB.
$ws = (Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$ProcId").WorkingSetPrivate
$p = Get-Process -Id $ProcId
"专用工作集 {0:N1} MB / 私有内存 {1:N1} MB / 工作集 {2:N1} MB" -f ($ws / 1MB), ($p.PrivateMemorySize64 / 1MB), ($p.WorkingSet64 / 1MB)

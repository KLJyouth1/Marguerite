<#
.SYNOPSIS
  C / D / E 三盘清盘工具。默认 dry-run，只有显式 -Apply 才删除。

.DESCRIPTION
  白名单（只删「归属明确、确定是垃圾」的东西）：
    cargo_target   cargo/rustc 构建产物目录（结构校验：.rustc_info.json 或 debug\release 下的 deps）
    pycache        __pycache__
    pytest_cache   .pytest_cache
    web_dist       package.json 同级的 dist（前端构建输出）
    temp_expired   系统/用户 TEMP 下 7 天以上未写入且未访问的残留文件
    temp_log       系统/用户 TEMP 下 30 天以上的 .log/.tmp
    node_modules   只统计、不删除（依赖目录不属于「旧副本」，除非人工确认）

  绝对不删：git 工作树本体 / .git / 源码 / 用户文档 / 已安装程序目录 /
            被文档引用的证据（artifacts/）/ 正被占用或最近写入的目录 / 不认识的东西。

  默认盘位：C、D。E 盘 2026-11-10 起已从默认值摘除 —— 实测原始读 4 MB @offset 0
  在 300 s 内不返回（进程只能被杀），根目录枚举 1–7 s/次，属硬件层不可用，不是「慢」。
  脚本因此不对默认集合做任何 E 盘枚举；E 盘恢复后必须显式 `-Drives C,D,E`，
  且当前纪律是恢复并确认「盘上有没有必须保住的东西」之前，对 E 只允许只读探测。

  占用检测（三重，任一命中即跳过并点名）：
    1. cargo/rustc/link/cl/node/python 等进程的命令行包含该路径；
    2. 目录内最近 IdleMinutes 分钟内有写入；
    3. cargo 锁文件（.cargo-lock）无法独占打开。

  删除模式（2026-11-11 收紧，事故驱动）：
    -Apply                    默认「移入回收站」，与资源管理器 Delete 同语义，可还原；
    -Apply -Yes               非交互式下确认「移入回收站」（交互式下会当场要求输入 yes）；
    -Apply -Permanent -ConfirmPermanent
                              永久删除。确认口令与回收站模式完全分离：-Yes 不能授权永久删除；
                              交互式下要求逐字输入 DELETE PERMANENTLY。
    每次删除前都打印「绝对路径 + 体积 + 文件数」清单并等确认；拿不到确认就一个文件都不删。

  硬拦截名单（命中即整轮终止，-Apply 与 dry-run 都不例外）：
    .git / 敏感目录 / 已安装运行时 / 受保护根、third_party\external、证据链、
    以及「处于含未提交改动的 worktree 内的源码路径」。

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts/disk-hygiene.ps1
  powershell -ExecutionPolicy Bypass -File scripts/disk-hygiene.ps1 -Apply -Yes          # 移入回收站
  powershell -ExecutionPolicy Bypass -File scripts/disk-hygiene.ps1 -Apply -Permanent -ConfirmPermanent
  powershell -ExecutionPolicy Bypass -File scripts/disk-hygiene.ps1 -Paths D:\x\node_modules -Apply -Yes
  powershell -ExecutionPolicy Bypass -File scripts/disk-hygiene.ps1 -GuardTest D:\x\证据链\a   # 只判护栏
  powershell -ExecutionPolicy Bypass -File scripts/disk-hygiene.ps1 -Report      # 兼容旧快照模式
#>
[CmdletBinding()]
param(
  [switch]$Apply,
  [switch]$Permanent,
  [switch]$Yes,
  [switch]$ConfirmPermanent,
  [string[]]$Paths = @(),
  [string[]]$GuardTest = @(),
  [switch]$Report,
  [string]$ReportPath = '',
  [string[]]$Drives = @('C', 'D'),
  [int]$KeepDays = 7,
  [int]$LogKeepDays = 30,
  [int]$IdleMinutes = 30,
  [int]$Top = 50,
  [int]$MapDepth = 4,
  [ValidateSet('auto', 'walk', 'mft')]
  [string]$Engine = 'auto',
  [string]$LogDir = ''
)

$ErrorActionPreference = 'Stop'
if ($Apply -and $Report) { throw 'Use -Apply or -Report, not both.' }
if ($KeepDays -lt 3) { throw 'KeepDays must be at least 3.' }
if ($LogKeepDays -lt $KeepDays) { throw 'LogKeepDays must be >= KeepDays.' }

# ---------------------------------------------------------------- 删除模式（2026-11-11 收紧）
# 事故背景：旧版 -Apply 直接走自写 Directory.Delete —— 永久删除、不可撤销，回收站里没有记录。
# 2026-11-11 08:29:37 那次就是这样把两个游离 target（111.34 GB / 882 目录 / 105,686 文件）干掉的。
# 现在的规矩：
#   1) -Apply 默认「移入回收站」，可还原；
#   2) 永久删除必须额外 -Permanent，且确认口令与默认行为完全分离
#      （-Yes 只授权回收站；永久删除只认 -ConfirmPermanent 或交互式逐字输入 DELETE PERMANENTLY）；
#   3) 无论哪种模式，删除前都必须先打印「绝对路径 + 体积 + 文件数」清单并拿到确认。
if ($Permanent -and -not $Apply) { throw '-Permanent 只能与 -Apply 一起使用（dry-run 永远不删除任何东西）。' }
if ($Permanent -and -not $ConfirmPermanent) { throw '永久删除不可撤销：必须同时显式传 -ConfirmPermanent。-Yes 只授权回收站，不能授权永久删除。' }
if ($ConfirmPermanent -and -not $Permanent) { throw '-ConfirmPermanent 只在 -Permanent 模式下有效；回收站模式请用 -Yes。' }
if ($Yes -and $Permanent) { throw '-Yes 只授权「移入回收站」；永久删除必须改用 -ConfirmPermanent。' }
if ($Paths.Count -gt 0 -and $Report) { throw '-Paths 与 -Report 不能同时使用。' }

$now = Get-Date
$tempCutoffUnix = [int64](([DateTimeOffset]$now.AddDays(-$KeepDays)).ToUnixTimeSeconds())
$logCutoffUnix = [int64](([DateTimeOffset]$now.AddDays(-$LogKeepDays)).ToUnixTimeSeconds())
$idleCutoffUnix = [int64](([DateTimeOffset]$now.AddMinutes(-$IdleMinutes)).ToUnixTimeSeconds())
# TEMP 残留：主判据是「7 天以上未修改」，同时要求最近 24h 没被访问（防杀毒/索引刚扫过又恰好被打开）。
# 严格口径（写与访问都超 7 天）单独统计，两个数都会写进报告，便于复核。
$tempAccessCutoffUnix = [int64](([DateTimeOffset]$now.AddDays(-1)).ToUnixTimeSeconds())
$repoRoot = Split-Path -Parent $PSScriptRoot
$homeDir = $env:USERPROFILE

function ConvertTo-DriveRoot([string]$value) {
  $v = $value.Trim().TrimEnd('\', ':')
  if ($v.Length -eq 1) { $v = $v + ':' }
  return ($v + '\')
}
$driveRoots = @($Drives | ForEach-Object { $_ -split '[,;]' } | ForEach-Object { ConvertTo-DriveRoot $_ } | Where-Object { Test-Path -LiteralPath $_ -PathType Container } | Select-Object -Unique)
if ($driveRoots.Count -eq 0) { throw 'No accessible drive root.' }

# ---------------------------------------------------------------- 日志
if (-not $LogDir) { $LogDir = Join-Path $repoRoot 'artifacts\disk-hygiene' }
if (-not (Test-Path -LiteralPath $LogDir)) { New-Item -ItemType Directory -Force -Path $LogDir | Out-Null }
$stamp = $now.ToString('yyyyMMdd-HHmmss')
$mode = 'DRY-RUN'
if ($Apply) { $mode = 'APPLY' }
if ($Apply -and $Permanent) { $mode = 'APPLY-PERMANENT' }
$deleteMode = 'recycle'
if ($Permanent) { $deleteMode = 'permanent' }
$logPath = Join-Path $LogDir ("$mode-$stamp.log")
$script:utf8 = New-Object Text.UTF8Encoding($false)
[IO.File]::WriteAllText($logPath, '', $script:utf8)
$script:logLines = New-Object System.Collections.Generic.List[string]
function Write-Log([string]$text) {
  $script:logLines.Add($text)
  [IO.File]::AppendAllText($logPath, $text + [Environment]::NewLine, $script:utf8)
  Write-Output $text
}
function Save-Log {
  [IO.File]::WriteAllLines($logPath, $script:logLines, $script:utf8)
}

# ---------------------------------------------------------------- 原生扫描器（PS 5.1 纯托管枚举只有 ~1.7k 项/秒，必须走 Win32）
$csSource = @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

public static class DiskHygieneNative
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct FILETIME { public uint Low; public uint High; }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct FIND_DATA
    {
        public uint Attributes;
        public FILETIME Creation;
        public FILETIME Access;
        public FILETIME Write;
        public uint SizeHigh;
        public uint SizeLow;
        public uint Reserved0;
        public uint Reserved1;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 14)] public string ShortName;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr FindFirstFileW(string pattern, out FIND_DATA data);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool FindNextFileW(IntPtr handle, out FIND_DATA data);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool FindClose(IntPtr handle);

    const uint ATTR_DIRECTORY = 0x10;
    const uint ATTR_REPARSE = 0x400;

    class Node
    {
        public string Path;
        public int Depth;
        public long Bytes;
        public long Files;
        public long Newest;
        public Node Parent;
    }

    struct Frame
    {
        public Node Node;
        public bool Expanded;
    }

    static string LongPath(string p)
    {
        if (p.Length >= 240 && !p.StartsWith(@"\\?\")) { return @"\\?\" + p; }
        return p;
    }

    static long ToUnix(uint high, uint low)
    {
        long ft = ((long)high << 32) | (long)low;
        if (ft <= 0) { return 0; }
        try
        {
            DateTime t = DateTime.FromFileTimeUtc(ft);
            return (long)(t - new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc)).TotalSeconds;
        }
        catch { return 0; }
    }

    static string Classify(string path)
    {
        string name = Path.GetFileName(path);
        string parent = Path.GetDirectoryName(path);
        if (string.IsNullOrEmpty(name)) { return null; }
        if (name.Equals("__pycache__", StringComparison.OrdinalIgnoreCase)) { return "pycache"; }
        if (name.Equals(".pytest_cache", StringComparison.OrdinalIgnoreCase)) { return "pytest_cache"; }
        if (name.Equals("node_modules", StringComparison.OrdinalIgnoreCase)) { return "node_modules"; }
        if (name.Equals("target", StringComparison.OrdinalIgnoreCase) && parent != null &&
            File.Exists(Path.Combine(parent, "Cargo.toml"))) { return "cargo_target"; }
        if (name.Equals("dist", StringComparison.OrdinalIgnoreCase) && parent != null &&
            File.Exists(Path.Combine(parent, "package.json"))) { return "web_dist"; }
        // 自定义 CARGO_TARGET_DIR（D:\cargo-target-*、D:\mgt-target-* 等）：名字含 target 再做结构校验
        if (name.IndexOf("target", StringComparison.OrdinalIgnoreCase) >= 0)
        {
            if (File.Exists(Path.Combine(path, ".rustc_info.json"))) { return "cargo_target"; }
            if (Directory.Exists(Path.Combine(path, "debug\\deps"))) { return "cargo_target"; }
            if (Directory.Exists(Path.Combine(path, "release\\deps"))) { return "cargo_target"; }
        }
        return null;
    }

    // 一次 DFS 同时产出：盘汇总(D) / 深度<=mapDepth 且体积>=minMapBytes 的目录(M) / 候选目录(C)。TSV 写盘，避免大对象穿越 PS 边界。
    public static string Scan(string root, int mapDepth, long minMapBytes, string outFile)
    {
        var w = new StreamWriter(outFile, false, new UTF8Encoding(false));
        long dirCount = 0;
        var rootNode = new Node { Path = root, Depth = 0 };
        var stack = new Stack<Frame>();
        stack.Push(new Frame { Node = rootNode, Expanded = false });
        try
        {
            while (stack.Count > 0)
            {
                Frame f = stack.Pop();
                Node n = f.Node;
                if (f.Expanded)
                {
                    if (n.Parent != null)
                    {
                        n.Parent.Bytes += n.Bytes;
                        n.Parent.Files += n.Files;
                        if (n.Newest > n.Parent.Newest) { n.Parent.Newest = n.Newest; }
                        dirCount++;
                    }
                    if (n.Depth > 0 && n.Depth <= mapDepth && n.Bytes >= minMapBytes)
                    {
                        w.WriteLine("M\t" + n.Path + "\t" + n.Bytes + "\t" + n.Files + "\t" + n.Newest);
                    }
                    string cat = Classify(n.Path);
                    if (cat != null)
                    {
                        w.WriteLine("C\t" + cat + "\t" + n.Path + "\t" + n.Bytes + "\t" + n.Files + "\t" + n.Newest);
                    }
                    continue;
                }
                stack.Push(new Frame { Node = n, Expanded = true });
                FIND_DATA fd;
                IntPtr h = FindFirstFileW(LongPath(n.Path + "\\*"), out fd);
                if (h == IntPtr.Zero || h == new IntPtr(-1)) { continue; }
                do
                {
                    string name = fd.Name;
                    if (name == "." || name == "..") { continue; }
                    string child = n.Path + "\\" + name;
                    if ((fd.Attributes & ATTR_DIRECTORY) != 0)
                    {
                        if ((fd.Attributes & ATTR_REPARSE) != 0) { continue; } // 不跟随 junction / 符号链接
                        stack.Push(new Frame { Node = new Node { Path = child, Depth = n.Depth + 1, Parent = n }, Expanded = false });
                    }
                    else
                    {
                        n.Bytes += ((long)fd.SizeHigh << 32) + (long)fd.SizeLow;
                        n.Files += 1;
                        long t = ToUnix(fd.Write.High, fd.Write.Low);
                        if (t > n.Newest) { n.Newest = t; }
                    }
                } while (FindNextFileW(h, out fd));
                FindClose(h);
            }
        }
        finally { w.Close(); }
        return root + "\t" + rootNode.Bytes + "\t" + rootNode.Files + "\t" + dirCount + "\t" + rootNode.Newest;
    }

    // TEMP 下过期文件清单（只列不删）
    public static long ScanOldFiles(string root, long writeCutoff, long accessCutoff, string outFile)
    {
        long count = 0;
        var w = new StreamWriter(outFile, false, new UTF8Encoding(false));
        var stack = new Stack<string>();
        stack.Push(root);
        try
        {
            while (stack.Count > 0)
            {
                string d = stack.Pop();
                FIND_DATA fd;
                IntPtr h = FindFirstFileW(LongPath(d + "\\*"), out fd);
                if (h == IntPtr.Zero || h == new IntPtr(-1)) { continue; }
                do
                {
                    string name = fd.Name;
                    if (name == "." || name == "..") { continue; }
                    string child = d + "\\" + name;
                    if ((fd.Attributes & ATTR_DIRECTORY) != 0)
                    {
                        if ((fd.Attributes & ATTR_REPARSE) != 0) { continue; }
                        stack.Push(child);
                    }
                    else
                    {
                        long wt = ToUnix(fd.Write.High, fd.Write.Low);
                        long at = ToUnix(fd.Access.High, fd.Access.Low);
                        if (wt > 0 && at > 0 && wt < writeCutoff && at < accessCutoff)
                        {
                            long size = ((long)fd.SizeHigh << 32) + (long)fd.SizeLow;
                            w.WriteLine(child + "\t" + size + "\t" + wt + "\t" + at);
                            count++;
                        }
                    }
                } while (FindNextFileW(h, out fd));
                FindClose(h);
            }
        }
        finally { w.Close(); }
        return count;
    }

    // 安全删除：不跟随 reparse point（只删链接本身），不递归删除符号链接目标，返回实际删除的字节/文件/错误。
    public static string DeleteTree(string path, out long deletedBytes, out long deletedFiles, out int errors)
    {
        deletedBytes = 0; deletedFiles = 0; errors = 0;
        var err = new StringBuilder();
        DeleteRec(path, ref deletedBytes, ref deletedFiles, ref errors, err);
        return err.ToString();
    }

    static void DeleteRec(string dir, ref long bytes, ref long files, ref int errors, StringBuilder err)
    {
        FIND_DATA fd;
        IntPtr h = FindFirstFileW(LongPath(dir + "\\*"), out fd);
        if (h == IntPtr.Zero || h == new IntPtr(-1))
        {
            try { Directory.Delete(LongPath(dir), false); }
            catch (Exception ex) { errors++; if (err.Length < 4000) { err.Append(dir + ": " + ex.Message + "; "); } }
            return;
        }
        do
        {
            string name = fd.Name;
            if (name == "." || name == "..") { continue; }
            string child = dir + "\\" + name;
            bool isDir = (fd.Attributes & ATTR_DIRECTORY) != 0;
            bool isLink = (fd.Attributes & ATTR_REPARSE) != 0;
            if (isDir)
            {
                if (isLink)
                {
                    try { Directory.Delete(LongPath(child), false); }
                    catch (Exception ex) { errors++; if (err.Length < 4000) { err.Append(child + ": " + ex.Message + "; "); } }
                    continue;
                }
                DeleteRec(child, ref bytes, ref files, ref errors, err);
            }
            else
            {
                long size = ((long)fd.SizeHigh << 32) + (long)fd.SizeLow;
                try
                {
                    if (isLink) { File.Delete(LongPath(child)); }
                    else
                    {
                        try { File.Delete(LongPath(child)); }
                        catch
                        {
                            File.SetAttributes(child, FileAttributes.Normal);
                            File.Delete(LongPath(child));
                        }
                        bytes += size;
                    }
                    files++;
                }
                catch (Exception ex)
                {
                    errors++;
                    if (err.Length < 4000) { err.Append(child + ": " + ex.Message + "; "); }
                }
            }
        } while (FindNextFileW(h, out fd));
        FindClose(h);
        try { Directory.Delete(LongPath(dir), false); }
        catch (Exception ex) { errors++; if (err.Length < 4000) { err.Append(dir + ": " + ex.Message + "; "); } }
    }
}

// NTFS MFT 直读：一次顺序读卷即可得到全部目录体积。用于 USB/近乎写满的慢盘（逐目录遍历不可行）。
public static class NtfsMftScan
{
    static void ReadExact(FileStream fs, long offset, byte[] buf, int count)
    {
        fs.Position = offset;
        int read = 0;
        while (read < count)
        {
            int n = fs.Read(buf, read, count - read);
            if (n <= 0) { break; }
            read += n;
        }
    }

    static bool ApplyFixup(byte[] buf, int off, int bytesPerSector, int recordSize)
    {
        ushort usaOff = BitConverter.ToUInt16(buf, off + 4);
        ushort usaCount = BitConverter.ToUInt16(buf, off + 6);
        if (usaOff == 0 || usaCount < 2 || usaOff + usaCount * 2 > recordSize) { return false; }
        int sectors = recordSize / bytesPerSector;
        ushort seq = BitConverter.ToUInt16(buf, off + usaOff);
        for (int i = 0; i < sectors && i + 1 < usaCount; i++)
        {
            int pos = off + (i + 1) * bytesPerSector - 2;
            if (pos + 2 > off + recordSize) { break; }
            if (BitConverter.ToUInt16(buf, pos) != seq) { return false; }
            buf[pos] = buf[off + usaOff + (i + 1) * 2];
            buf[pos + 1] = buf[off + usaOff + (i + 1) * 2 + 1];
        }
        return true;
    }

    static List<long[]> ParseMftRuns(byte[] rec, int recordSize)
    {
        var runs = new List<long[]>();
        int attrOff = BitConverter.ToUInt16(rec, 0x14);
        int guard = 0;
        while (attrOff + 8 < recordSize && guard++ < 128)
        {
            uint type = BitConverter.ToUInt32(rec, attrOff);
            if (type == 0xFFFFFFFF) { break; }
            int len = (int)BitConverter.ToUInt32(rec, attrOff + 4);
            if (len < 8 || attrOff + len > recordSize) { break; }
            if (type == 0x80 && rec[attrOff + 8] == 1)
            {
                int runOff = BitConverter.ToUInt16(rec, attrOff + 0x20);
                int p = attrOff + runOff;
                long lcn = 0;
                while (p < attrOff + len && rec[p] != 0)
                {
                    int header = rec[p]; p++;
                    int lenBytes = header & 0x0F;
                    int offBytes = (header >> 4) & 0x0F;
                    if (lenBytes == 0) { break; }
                    long count = 0;
                    for (int i = 0; i < lenBytes; i++) { count |= (long)rec[p + i] << (8 * i); }
                    p += lenBytes;
                    if (offBytes > 0)
                    {
                        long delta = 0;
                        for (int i = 0; i < offBytes; i++) { delta |= (long)rec[p + i] << (8 * i); }
                        long signBit = 1L << (8 * offBytes - 1);
                        if ((delta & signBit) != 0) { delta |= -(1L << (8 * offBytes)); }
                        lcn += delta;
                        p += offBytes;
                        if (count > 0 && lcn >= 0) { runs.Add(new long[] { lcn, count }); }
                    }
                    else { break; }
                }
                break;
            }
            attrOff += len;
        }
        return runs;
    }

    struct RecInfo
    {
        public uint RecNum;
        public bool InUse;
        public bool IsDir;
        public uint Parent;
        public long Size;
        public long Written;
        public string Name;     // 非 DOS 命名空间（Win32 / Win32&DOS / POSIX），优先使用
        public string NameDos;  // DOS 8.3 别名，仅在只有别名时兜底
        public bool ParentSet;
    }

    static long FileTimeToUnix(long ft)
    {
        if (ft <= 0) { return 0; }
        try { return (long)(DateTime.FromFileTimeUtc(ft) - new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc)).TotalSeconds; }
        catch { return 0; }
    }

    static RecInfo ParseRecord(byte[] buf, int off, int recordSize, int bytesPerSector)
    {
        var info = new RecInfo();
        if (buf[off] != (byte)'F' || buf[off + 1] != (byte)'I' || buf[off + 2] != (byte)'L' || buf[off + 3] != (byte)'E') { return info; }
        if (!ApplyFixup(buf, off, bytesPerSector, recordSize)) { return info; }
        info.RecNum = BitConverter.ToUInt32(buf, off + 0x2C);
        ushort flags = BitConverter.ToUInt16(buf, off + 0x16);
        info.InUse = (flags & 1) != 0;
        info.IsDir = (flags & 2) != 0;
        int attrOff = BitConverter.ToUInt16(buf, off + 0x14);
        int guard = 0;
        while (attrOff + 8 < recordSize && guard++ < 128)
        {
            int a = off + attrOff;
            uint type = BitConverter.ToUInt32(buf, a);
            if (type == 0xFFFFFFFF) { break; }
            int len = (int)BitConverter.ToUInt32(buf, a + 4);
            if (len < 8 || attrOff + len > recordSize) { break; }
            int nonRes = buf[a + 8];
            int nameLenAttr = buf[a + 9];
            if (nonRes == 0)
            {
                int valOff = BitConverter.ToUInt16(buf, a + 20);
                int v = a + valOff;
                if (type == 0x10 && valOff + 0x30 <= len)
                {
                    info.Written = FileTimeToUnix(BitConverter.ToInt64(buf, v + 0x08));
                }
                else if (type == 0x30 && valOff + 0x42 <= len)
                {
                    // $FILE_NAME 可能有两条：Win32 长名（ns=1/3）与 DOS 8.3 别名（ns=2）。优先长名，别名只兜底。
                    if (!info.ParentSet)
                    {
                        info.Parent = (uint)(BitConverter.ToInt64(buf, v) & 0xFFFFFFFFFFFFL);
                        info.ParentSet = true;
                    }
                    int nl = buf[v + 0x40];
                    int ns = buf[v + 0x41];
                    if (nl > 0 && nl < 256 && valOff + 0x42 + nl * 2 <= len)
                    {
                        string fname = Encoding.Unicode.GetString(buf, v + 0x42, nl * 2);
                        if (ns == 2) { if (info.NameDos == null) { info.NameDos = fname; } }
                        else { if (info.Name == null) { info.Name = fname; } }
                    }
                }
                else if (type == 0x80 && nameLenAttr == 0 && info.Size == 0)
                {
                    int valLen = (int)BitConverter.ToUInt32(buf, a + 16);
                    if (valLen > 0) { info.Size = valLen; }
                }
            }
            else if (type == 0x80 && nameLenAttr == 0 && info.Size == 0 && len >= 0x38)
            {
                // 非驻留 $DATA：RealSize 位于属性 + 0x30
                long realSize = BitConverter.ToInt64(buf, a + 0x30);
                if (realSize > 0 && realSize < (1L << 44)) { info.Size = realSize; }
            }
            attrOff += len;
        }
        return info;
    }

    static string BuildPath(uint rec, uint[] parent, uint[] nameOff, ushort[] nameLen, byte[] blob, byte[] st)
    {
        if (rec == 5) { return ""; }
        var parts = new List<string>();
        uint cur = rec;
        int guard = 0;
        while (cur != 0 && cur != 5 && cur < (uint)parent.Length && guard++ < 128)
        {
            if (nameLen[cur] == 0) { break; }
            parts.Add(Encoding.Unicode.GetString(blob, (int)nameOff[cur], nameLen[cur] * 2));
            uint p = parent[cur];
            if (p == cur) { break; }
            cur = p;
        }
        parts.Reverse();
        return string.Join("\\", parts.ToArray());
    }

    public static string Scan(string volume, int mapDepth, long minMapBytes, int topDirs, string outFile)
    {
        using (var fs = new FileStream(volume, FileMode.Open, FileAccess.Read, FileShare.ReadWrite, 1 << 20))
        {
            byte[] boot = new byte[512];
            ReadExact(fs, 0, boot, 512);
            int bytesPerSector = BitConverter.ToUInt16(boot, 0x0B);
            int sectorsPerCluster = boot[0x0D];
            long mftCluster = BitConverter.ToInt64(boot, 0x30);
            sbyte clustersPerRecord = (sbyte)boot[0x40];
            if (bytesPerSector <= 0 || sectorsPerCluster <= 0) { throw new Exception("bad boot sector"); }
            int bytesPerCluster = bytesPerSector * sectorsPerCluster;
            int recordSize = clustersPerRecord > 0 ? clustersPerRecord * bytesPerCluster : 1 << (-clustersPerRecord);
            if (recordSize < 512 || recordSize > 65536) { throw new Exception("bad record size " + recordSize); }
            long mftOffset = mftCluster * bytesPerCluster;

            byte[] rec0 = new byte[recordSize];
            ReadExact(fs, mftOffset, rec0, recordSize);
            List<long[]> runs = ParseMftRuns(rec0, recordSize);
            if (runs.Count == 0) { throw new Exception("cannot parse $MFT runlist"); }

            long capacity = 0;
            foreach (long[] r in runs) { capacity += r[1]; }
            long maxRec = (capacity * bytesPerCluster) / recordSize + 8;
            if (maxRec < 1024 || maxRec > 200000000L) { throw new Exception("implausible MFT size " + maxRec); }
            int n = (int)maxRec;

            uint[] parent = new uint[n];
            long[] size = new long[n];
            long[] written = new long[n];
            byte[] st = new byte[n];
            uint[] nameOff = new uint[n];
            ushort[] nameLen = new ushort[n];
            var blob = new MemoryStream(64 << 20);

            byte[] chunk = new byte[recordSize * 2048];
            foreach (long[] run in runs)
            {
                long runByteOffset = run[0] * bytesPerCluster;
                long runBytes = run[1] * bytesPerCluster;
                long done = 0;
                while (done < runBytes)
                {
                    int toRead = (int)Math.Min((long)chunk.Length, runBytes - done);
                    ReadExact(fs, runByteOffset + done, chunk, toRead);
                    for (int o = 0; o + recordSize <= toRead; o += recordSize)
                    {
                        RecInfo info = ParseRecord(chunk, o, recordSize, bytesPerSector);
                        if (!info.InUse || info.RecNum == 0 || info.RecNum >= n) { continue; }
                        uint r = info.RecNum;
                        st[r] = (byte)(info.IsDir ? 2 : 1);
                        parent[r] = info.Parent;
                        if (!info.IsDir) { size[r] = info.Size; written[r] = info.Written; }
                        else
                        {
                            string dirName = info.Name != null ? info.Name : info.NameDos;
                            if (dirName != null)
                            {
                                byte[] nb = Encoding.Unicode.GetBytes(dirName);
                                if (blob.Length + nb.Length < int.MaxValue - 1024)
                                {
                                    nameOff[r] = (uint)blob.Length;
                                    nameLen[r] = (ushort)dirName.Length;
                                    blob.Write(nb, 0, nb.Length);
                                }
                            }
                        }
                    }
                    done += toRead;
                }
            }

            byte[] nameBlob = blob.ToArray();
            blob.Dispose();

            // 自底向上累加体积：每个记录把自己的体积加到所有祖先
            long[] agg = new long[n];
            int[] fileCnt = new int[n];
            long totalBytes = 0; long totalFiles = 0; long totalDirs = 0;
            for (int r = 1; r < n; r++)
            {
                if (st[r] == 0) { continue; }
                if ((st[r] & 1) != 0) { totalFiles++; totalBytes += size[r]; }
                else { totalDirs++; }
                long s = size[r];
                if (s == 0) { continue; }
                long tw = written[r];
                uint p = parent[r];
                int guard = 0;
                while (p != 0 && p < (uint)n && guard++ < 128)
                {
                    agg[p] += s;
                    fileCnt[p]++;
                    if (tw > written[p]) { written[p] = tw; }
                    uint pp = parent[p];
                    if (pp == p) { break; }
                    p = pp;
                }
            }

            // 深度（相对卷根）
            byte[] depth = new byte[n];
            for (int r = 1; r < n; r++)
            {
                if (st[r] == 0) { continue; }
                uint cur = (uint)r;
                int d = 0;
                int guard = 0;
                while (cur != 5 && cur != 0 && cur < (uint)n && guard++ < 128)
                {
                    cur = parent[cur];
                    d++;
                }
                depth[r] = (byte)Math.Min(d, 255);
            }

            var w = new StreamWriter(outFile, false, new UTF8Encoding(false));
            try
            {
                var tops = new List<long[]>();
                for (int r = 1; r < n; r++)
                {
                    if ((st[r] & 2) == 0) { continue; }
                    if (depth[r] == 0 || depth[r] > mapDepth) { continue; }
                    if (agg[r] < minMapBytes) { continue; }
                    tops.Add(new long[] { r, agg[r], depth[r] });
                }
                tops.Sort(delegate(long[] x, long[] y) { return y[1].CompareTo(x[1]); });
                int limit = Math.Min(topDirs, tops.Count);
                for (int i = 0; i < limit; i++)
                {
                    uint r = (uint)tops[i][0];
                    string rel = BuildPath(r, parent, nameOff, nameLen, nameBlob, st);
                    w.WriteLine("M\t" + volume.Substring(4, 2) + "\\" + rel + "\t" + tops[i][1] + "\t" + fileCnt[r] + "\t" + written[r]);
                }
                // 候选目录：名字命中白名单模式
                for (int r = 1; r < n; r++)
                {
                    if ((st[r] & 2) == 0 || nameLen[r] == 0) { continue; }
                    string nm = Encoding.Unicode.GetString(nameBlob, (int)nameOff[r], nameLen[r] * 2);
                    string cat = null;
                    if (string.Equals(nm, "__pycache__", StringComparison.OrdinalIgnoreCase)) { cat = "pycache"; }
                    else if (string.Equals(nm, ".pytest_cache", StringComparison.OrdinalIgnoreCase)) { cat = "pytest_cache"; }
                    else if (string.Equals(nm, "node_modules", StringComparison.OrdinalIgnoreCase)) { cat = "node_modules"; }
                    else if (nm.IndexOf("target", StringComparison.OrdinalIgnoreCase) >= 0) { cat = "cargo_target"; }
                    else if (string.Equals(nm, "dist", StringComparison.OrdinalIgnoreCase)) { cat = "web_dist"; }
                    if (cat == null) { continue; }
                    string rel = BuildPath((uint)r, parent, nameOff, nameLen, nameBlob, st);
                    w.WriteLine("C\t" + cat + "\t" + volume.Substring(4, 2) + "\\" + rel + "\t" + agg[r] + "\t" + fileCnt[r] + "\t" + written[r]);
                }
                w.WriteLine("D\t" + volume.Substring(4, 2) + "\\\t" + totalBytes + "\t" + totalFiles + "\t" + totalDirs + "\t" + 0);
            }
            finally { w.Close(); }

            return volume.Substring(4, 2) + "\\\t" + totalBytes + "\t" + totalFiles + "\t" + totalDirs + "\t0";
        }
    }
}
'@
if (-not ('DiskHygieneNative' -as [type])) {
  Add-Type -TypeDefinition $csSource -ErrorAction Stop
}

# ---------------------------------------------------------------- 保护规则
$protectedRoots = @(
  (Join-Path $repoRoot 'target'),
  (Join-Path $repoRoot 'artifacts'),
  (Join-Path $homeDir '.trae-cn\memory'),
  (Join-Path $homeDir '.trae-cn\attachments'),
  (Join-Path $homeDir 'AppData\Local\Marguerite\.qa-tmp'),
  (Join-Path $homeDir 'AppData\Local\Marguerite'),
  (Join-Path $homeDir '.marguerite-upgrade-backups'),
  (Join-Path $homeDir 'AppData\Local\Temp'),
  (Join-Path $homeDir 'AppData\Roaming'),
  (Join-Path $homeDir 'Documents'),
  (Join-Path $homeDir 'Desktop'),
  (Join-Path $homeDir 'Pictures'),
  (Join-Path $homeDir 'Videos'),
  'C:\Windows', 'C:\Program Files', 'C:\Program Files (x86)', 'C:\ProgramData',
  'D:\Program Files', 'D:\ProgramData',
  'E:\Program Files', 'E:\ProgramData'
)
foreach ($name in @('MARGUERITE_CARGO_TARGET_ROOT', 'CARGO_TARGET_DIR')) {
  $value = [Environment]::GetEnvironmentVariable($name)
  if ($value) { $protectedRoots += $value }
}

function Test-Protected([string]$Path) {
  $p = $Path.TrimEnd('\')
  if ($p -match '(^|\\)\.git$' -or $p -match '(^|\\)\.git\\') { return 'git 对象库' }
  if ($p -match '(^|\\)(\.ssh|\.gnupg|\.aws|saved games)(\\|$)') { return '敏感/系统目录' }
  # 已安装运行时/第三方包目录：__pycache__ 虽可再生，但属于「已安装程序目录」范畴，按要求不动
  if ($p -match '\\(site-packages|dist-packages)(\\|$)') { return '已安装第三方包目录' }
  if ($p -match '^[A-Z]:\\Python\d{2,3}(\\|$)') { return '已安装 Python 运行时' }
  # 硬拦截名单（2026-11-11）：这三类东西删掉就找不回来 —— 第三方 vendor 树、证据链、.git。
  # 刻意用「路径分量」匹配，避免 `...\docs\third_party_notes.md` 这类名字被误伤。
  if ($p -match '(^|\\)third_party\\external(\\|$)') { return '第三方 vendor 目录（third_party\external）' }
  if ($p -match '(^|\\)证据链(\\|$)') { return '证据链目录' }
  foreach ($root in $protectedRoots) {
    $r = $root.TrimEnd('\')
    if ($p.Equals($r, [StringComparison]::OrdinalIgnoreCase) -or
        $p.StartsWith($r + '\', [StringComparison]::OrdinalIgnoreCase)) { return "受保护根：$r" }
  }
  return $null
}

function Test-InsideGitWorkTree([string]$Path) {
  $cur = Split-Path -Parent $Path
  for ($i = 0; $i -lt 6 -and $cur; $i++) {
    if (Test-Path -LiteralPath (Join-Path $cur '.git')) { return $true }
    $parent = Split-Path -Parent $cur
    if (-not $parent -or $parent -eq $cur) { break }
    $cur = $parent
  }
  return $false
}

# ---------------------------------------------------------------- 占用检测
$watchedProcesses = @('cargo', 'rustc', 'link', 'cl', 'node', 'python', 'python3', 'pip', 'vite', 'esbuild', 'tauri', 'msbuild', 'dotnet', 'java', 'msedge', 'chrome')
$procRows = @()
try {
  $procRows = @(Get-CimInstance Win32_Process -ErrorAction Stop |
    Where-Object { $_.Name -and ($watchedProcesses -contains ($_.Name -replace '\.exe$', '')) -and $_.CommandLine } |
    ForEach-Object { [pscustomobject]@{ pid = $_.ProcessId; name = $_.Name; cmd = $_.CommandLine.ToLowerInvariant() } })
} catch {
  Write-Log "[WARN] 进程列表读取失败（占用检测降级为写入时间 + 锁探测）：$($_.Exception.Message)"
}

function Find-Occupant([string]$Path, [switch]$Exact) {
  # 命令行是长字符串，直接 Contains 会把 C:\Users 判成「被 cargo 占用」（因为参数是 C:\Users\...\x）。
  # 这里要求命中位置左边界是引号/空格/等号，右边界是引号/空格/结尾；-Exact 时不接受子路径命中。
  $needle = $Path.ToLowerInvariant().TrimEnd('\')
  if ($needle.Length -lt 3) { return $null }
  foreach ($row in $procRows) {
    $start = 0
    while ($start -lt $row.cmd.Length) {
      $i = $row.cmd.IndexOf($needle, $start, [StringComparison]::Ordinal)
      if ($i -lt 0) { break }
      $before = ' '
      if ($i -gt 0) { $before = $row.cmd[$i - 1] }
      $afterIdx = $i + $needle.Length
      $after = ' '
      if ($afterIdx -lt $row.cmd.Length) { $after = $row.cmd[$afterIdx] }
      $leftOk = ($before -eq '"' -or $before -eq "'" -or $before -eq ' ' -or $before -eq '=' -or $before -eq [char]9)
      if ($leftOk) {
        if ($after -eq '"' -or $after -eq "'" -or $after -eq ' ' -or $after -eq '=' -or $after -eq [char]9) {
          return "$($row.name)#$($row.pid)"
        }
        if (-not $Exact -and ($after -eq '\' -or $after -eq '/')) {
          return "$($row.name)#$($row.pid)"
        }
      }
      $start = $i + 1
    }
  }
  return $null
}

function Get-Occupant([string]$Path) { return (Find-Occupant $Path) }

function Test-CargoLocked([string]$Path) {
  foreach ($sub in @('', '\debug', '\release')) {
    $lock = Join-Path ($Path + $sub) '.cargo-lock'
    if (Test-Path -LiteralPath $lock -PathType Leaf) {
      try {
        $fs = [IO.File]::Open($lock, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
        $fs.Close()
      } catch { return $true }
    }
  }
  return $false
}

function Test-Active([string]$Path, [int64]$newestUnix) {
  if ($newestUnix -gt $idleCutoffUnix) { return "近 $IdleMinutes 分钟内有写入" }
  $occ = Get-Occupant $Path
  if ($occ) { return "进程占用：$occ" }
  if ($Path -match 'target' -and (Test-CargoLocked $Path)) { return 'cargo 锁被占用' }
  return $null
}

# ---------------------------------------------------------------- 硬拦截：含未提交改动的 worktree 源码
$script:worktreeDirtyCache = @{}
function Get-PathClass([string]$Path) {
  # 按目录名判定「可再生」类别：-Paths 模式下候选的 category 恒为 explicit，
  # 若直接拿它判脏 worktree，连 node_modules 都会被拒 —— 这里按名字还原真实类别。
  $name = Split-Path -Leaf $Path
  if ($name -ieq 'node_modules') { return 'node_modules' }
  if ($name -ieq '__pycache__') { return 'pycache' }
  if ($name -ieq '.pytest_cache') { return 'pytest_cache' }
  if ($name -ieq 'dist') { return 'web_dist' }
  if ($name -match '(?i)target') { return 'cargo_target' }
  return 'other'
}

function Test-DirtyWorktreeSource([string]$Path) {
  # 构建产物 / 依赖目录不参与判定：target、dist、__pycache__、.pytest_cache、node_modules 都可重建，
  # 删掉不影响正在改的源码。其余路径一旦落在「脏 worktree」里就整轮拒绝。
  if (@('cargo_target', 'pycache', 'pytest_cache', 'web_dist', 'node_modules') -contains (Get-PathClass $Path)) { return $null }
  $cur = Split-Path -Parent $Path
  for ($i = 0; $i -lt 8 -and $cur; $i++) {
    $marker = Join-Path $cur '.git'
    if (Test-Path -LiteralPath $marker) {
      $key = $cur.ToLowerInvariant()
      if (-not $script:worktreeDirtyCache.ContainsKey($key)) {
        $dirty = $false
        try {
          $oldLocks = $env:GIT_OPTIONAL_LOCKS
          $env:GIT_OPTIONAL_LOCKS = '0'
          $st = @(& git -C $cur --no-optional-locks status --porcelain 2>$null)
          if ($LASTEXITCODE -eq 0 -and $st.Count -gt 0) { $dirty = $true }
          $env:GIT_OPTIONAL_LOCKS = $oldLocks
        } catch { }
        $script:worktreeDirtyCache[$key] = $dirty
      }
      if ($script:worktreeDirtyCache[$key]) {
        return "位于含未提交改动的 worktree（$cur），源码路径不得删除"
      }
      return $null
    }
    $parent = Split-Path -Parent $cur
    if (-not $parent -or $parent -eq $cur) { break }
    $cur = $parent
  }
  return $null
}

# ---------------------------------------------------------------- 回收站策略（fail-closed）
$script:recyclePolicyCache = @{}
function Get-RecyclePolicy([string]$Path) {
  # 关键风险：Windows 允许把回收站配额设成 0、或整体关掉（NukeOnDelete=1）。
  # 这两种情况下「移入回收站」会静默退化成永久删除 —— 与 2026-11-11 那次事故是同一类风险。
  # 所以先读策略；读不到就按保守默认配额估算；被关掉或超配额一律拒绝，要求显式 -Permanent。
  $letter = ([IO.Path]::GetPathRoot($Path)).Substring(0, 2).ToUpperInvariant()
  if ($script:recyclePolicyCache.ContainsKey($letter)) { return $script:recyclePolicyCache[$letter] }
  $nuke = $false
  $capBytes = [int64]-1
  $source = ''
  try {
    $vol = @(Get-CimInstance -ClassName Win32_Volume -Filter "DriveLetter='$letter'" -ErrorAction Stop)[0]
    if ($vol -and $vol.DeviceID) {
      $m = [regex]::Match([string]$vol.DeviceID, '\{([0-9a-fA-F\-]{36})\}')
      if ($m.Success) {
        $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{' + $m.Groups[1].Value + '}'
        if (Test-Path -LiteralPath $key) {
          $props = Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue
          if ($props) {
            if (($props.PSObject.Properties.Name -contains 'NukeOnDelete') -and ([int]$props.NukeOnDelete -ne 0)) {
              $nuke = $true; $source = '注册表 NukeOnDelete=1（该卷不经过回收站）'
            }
            if (($props.PSObject.Properties.Name -contains 'MaxCapacity') -and ([int64]$props.MaxCapacity -gt 0)) {
              $capBytes = [int64]$props.MaxCapacity * 1MB
              if (-not $source) { $source = "注册表 MaxCapacity=$($props.MaxCapacity) MB" }
            }
          }
        }
      }
    }
  } catch { }
  $globalKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket'
  if (-not $nuke -and (Test-Path -LiteralPath $globalKey)) {
    $g = Get-ItemProperty -LiteralPath $globalKey -ErrorAction SilentlyContinue
    if ($g -and ($g.PSObject.Properties.Name -contains 'NukeOnDelete') -and ([int]$g.NukeOnDelete -ne 0)) {
      $nuke = $true; $source = '注册表全局 NukeOnDelete=1（不经过回收站）'
    }
  }
  if ($capBytes -lt 0) {
    $di = [IO.DriveInfo]::new($letter)
    $capBytes = [int64][math]::Min([double]$di.TotalSize * 0.05, [double](40GB))
    $source = '默认配额估算（卷容量 5%，上限 40 GB；注册表无显式 MaxCapacity）'
  }
  $policy = [pscustomobject]@{ drive = $letter; nuke = $nuke; maxBytes = $capBytes; source = $source }
  $script:recyclePolicyCache[$letter] = $policy
  return $policy
}

function Remove-ToRecycleBin([string]$Path, [switch]$Directory) {
  if ($Directory) {
    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($Path, [Microsoft.VisualBasic.FileIO.UIOption]::OnlyErrorDialogs, [Microsoft.VisualBasic.FileIO.RecycleOption]::SendToRecycleBin, [Microsoft.VisualBasic.FileIO.UICancelOption]::DoNothing)
  } else {
    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($Path, [Microsoft.VisualBasic.FileIO.UIOption]::OnlyErrorDialogs, [Microsoft.VisualBasic.FileIO.RecycleOption]::SendToRecycleBin, [Microsoft.VisualBasic.FileIO.UICancelOption]::DoNothing)
  }
}

# ---------------------------------------------------------------- 护栏自检（-GuardTest：只判定，不扫描、不删除）
if ($GuardTest.Count -gt 0) {
  Write-Log "== 护栏自检（只读，不删除任何东西）=="
  $bad = 0
  foreach ($g in $GuardTest) {
    if (-not $g) { continue }
    $full = $g
    try { $full = [IO.Path]::GetFullPath($g) } catch { }
    $full = $full.TrimEnd('\')
    $why = Test-Protected $full
    if (-not $why) { $why = Test-DirtyWorktreeSource $full }
    if ($why) { Write-Log "[BLOCK] $full :: $why"; $bad++ }
    else { Write-Log "[ALLOW] $full" }
  }
  Write-Log ("护栏自检结束：{0} 项被拒 / {1} 项放行（未删除任何文件）" -f $bad, ($GuardTest.Count - $bad))
  Save-Log
  if ($bad -gt 0) { exit 1 }
  exit 0
}

# ---------------------------------------------------------------- 扫描
Write-Log "== disk-hygiene $mode == $( $now.ToString('yyyy-MM-dd HH:mm:ss') )"
Write-Log "drives=$($driveRoots -join ', ') temp_keep_days=$KeepDays log_keep_days=$LogKeepDays idle_minutes=$IdleMinutes temp_access_grace_days=1"
$freeBefore = @{}
foreach ($root in $driveRoots) {
  $letter = $root.Substring(0, 2)
  $freeBefore[$letter] = [int64]([IO.DriveInfo]::new($letter)).AvailableFreeSpace
}

$map = New-Object System.Collections.Generic.List[object]
$cands = New-Object System.Collections.Generic.List[object]
$scanSummary = New-Object System.Collections.Generic.List[object]
$scanFiles = @()
$mapMinBytes = [int64]64MB
$skippedDrives = @()
if ($Paths.Count -gt 0) {
  # 显式路径模式（-Paths）：不扫盘，只测量给定目录，后续走同一套护栏 / 清单 / 确认 / 删除通道。
  foreach ($p in $Paths) {
    if (-not $p) { continue }
    $full = $p
    try { $full = [IO.Path]::GetFullPath($p) } catch { }
    $full = $full.TrimEnd('\')
    if (-not (Test-Path -LiteralPath $full -PathType Container)) {
      Write-Log "[SKIP] -Paths 项不存在或不是目录：$full"
      continue
    }
    $tmp = Join-Path $env:TEMP ('dh-path-' + [guid]::NewGuid().ToString('N') + '.tsv')
    $line = [DiskHygieneNative]::Scan($full, 0, [int64]0, $tmp)
    Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
    $f = $line.Split([char]9)
    $scanSummary.Add([pscustomobject]@{ root = $f[0]; bytes = [int64]$f[1]; files = [int64]$f[2]; dirs = [int64]$f[3]; newest = [int64]$f[4] })
    $cands.Add([pscustomobject]@{ category = 'explicit'; path = $full; bytes = [int64]$f[1]; files = [int64]$f[2]; newest = [int64]$f[4] })
    Write-Log ("[PATH] {0:N2} MB / {1} files | {2}" -f ([int64]$f[1] / 1MB), $f[2], $full)
  }
} else {
foreach ($root in $driveRoots) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $out = Join-Path $env:TEMP ('dh-scan-' + [guid]::NewGuid().ToString('N') + '.tsv')
  $done = $false
  if ($Engine -ne 'walk') {
    $di = [IO.DriveInfo]::new($root.Substring(0, 2))
    $usedBytes = $di.TotalSize - $di.AvailableFreeSpace
    try {
      $mftLine = [NtfsMftScan]::Scan('\\.\' + $root.Substring(0, 2), $MapDepth, $mapMinBytes, 4000, $out)
      $mf = $mftLine.Split([char]9)
      $mftBytes = [int64]$mf[1]
      if ($usedBytes -gt 0 -and ($mftBytes -lt ($usedBytes * 0.5) -or $mftBytes -gt ($usedBytes * 3))) {
        Write-Log ("[WARN] {0} MFT 自检不通过：合计 {1:N2} GB vs 已用 {2:N2} GB，回退目录遍历" -f $root, ($mftBytes / 1GB), ($usedBytes / 1GB))
      } else {
        $line = $mftLine
        $done = $true
        Write-Log ("[ENGINE] {0} NTFS-MFT（{1:N2} GB vs 已用 {2:N2} GB）" -f $root, ($mftBytes / 1GB), ($usedBytes / 1GB))
      }
    } catch {
      Write-Log "[WARN] $root MFT 扫描失败（$($_.Exception.Message)），回退目录遍历"
    }
  }
  if (-not $done) {
    $line = [DiskHygieneNative]::Scan($root.TrimEnd('\'), $MapDepth, $mapMinBytes, $out)
  }
  $scanFiles += $out
  $f = $line.Split([char]9)
  $scanSummary.Add([pscustomobject]@{ root = $f[0]; bytes = [int64]$f[1]; files = [int64]$f[2]; dirs = [int64]$f[3]; newest = [int64]$f[4] })
  $reader = [IO.File]::OpenText($out)
  try {
    while ($null -ne ($l = $reader.ReadLine())) {
      if (-not $l) { continue }
      $p = $l.Split([char]9)
      if ($p[0] -eq 'M') {
        $map.Add([pscustomobject]@{ path = $p[1]; bytes = [int64]$p[2]; files = [int64]$p[3]; newest = [int64]$p[4] })
      } elseif ($p[0] -eq 'C') {
        $cands.Add([pscustomobject]@{ category = $p[1]; path = $p[2]; bytes = [int64]$p[3]; files = [int64]$p[4]; newest = [int64]$p[5] })
      }
    }
  } finally { $reader.Close() }
  Write-Log ("[SCAN] {0} {1:N2} GB / {2} files / {3} dirs / {4}s" -f $f[0], ([int64]$f[1] / 1GB), $f[2], $f[3], [math]::Round($sw.Elapsed.TotalSeconds, 1))
}
}

# 去重：按路径字典序排序后，祖先一定先于后代出现，用栈 O(n) 判定包含关系
$swPhase = [Diagnostics.Stopwatch]::StartNew()
$sorted = @($cands | ForEach-Object { $_ } | Sort-Object -Property @{ Expression = { $_.path } })
$kept = New-Object 'System.Collections.Generic.List[object]'
$stackItems = New-Object 'object[]' ([math]::Max(1, $sorted.Count))
$stackDepth = 0
$lastPath = ''
$dupRows = 0
foreach ($item in $sorted) {
  if ($item.path -eq $lastPath) { $dupRows++; continue }   # 同一路径被重复上报（硬链接/多 MFT 记录）
  $lastPath = $item.path
  while ($stackDepth -gt 0) {
    $topPath = [string]$stackItems[$stackDepth - 1].path
    if ($item.path.StartsWith($topPath + '\', [StringComparison]::OrdinalIgnoreCase)) { break }
    $stackDepth = $stackDepth - 1
  }
  if ($stackDepth -gt 0) { continue }
  $kept.Add($item)
  $stackItems[$stackDepth] = $item
  $stackDepth = $stackDepth + 1
}
if ($dupRows -gt 0) { Write-Log ("[PHASE] 丢弃同路径重复上报 {0} 行" -f $dupRows) }
$cands = $kept
Write-Log ("[PHASE] dedupe {0} -> {1} candidates in {2}s" -f $sorted.Count, $cands.Count, [math]::Round($swPhase.Elapsed.TotalSeconds, 1))

# ---------------------------------------------------------------- 分类判定
$plan = New-Object System.Collections.Generic.List[object]
$retained = New-Object System.Collections.Generic.List[object]

function Add-Decision([object]$item, [string]$verdict, [string]$owner, [string]$reason) {
  $plan.Add([pscustomobject]@{
      category = $item.category; path = $item.path; bytes = [int64]$item.bytes; files = [int64]$item.files
      newest = [int64]$item.newest; verdict = $verdict; owner = $owner; reason = $reason
    })
}

foreach ($c in $cands) {
  $protected = Test-Protected $c.path
  $owner = ''
  switch ($c.category) {
    'cargo_target' { $owner = 'cargo/rustc 构建产物（父目录含 Cargo.toml 或含 .rustc_info.json / deps）' }
    'pycache' { $owner = 'Python 字节码缓存（解释器导入时生成）' }
    'pytest_cache' { $owner = 'pytest 运行缓存' }
    'web_dist' { $owner = '前端构建输出（与 package.json 同级的 dist）' }
    'node_modules' { $owner = 'npm/pnpm 依赖安装目录' }
    'explicit' { $owner = '显式 -Paths 指定路径' }
    default { $owner = '未知' }
  }
  if ($protected) {
    # 扫盘命中的受保护项只是「不删」；用户显式点名要删的受保护路径则整轮拒绝 —— 后者才是硬拦截。
    if ($c.category -eq 'explicit') {
      Add-Decision $c 'BLOCK' $owner "硬拦截（显式路径命中保护名单）：$protected"
    } else {
      Add-Decision $c 'KEEP' $owner "受保护：$protected"
    }
    continue
  }
  $dirtySrc = Test-DirtyWorktreeSource $c.path
  if ($dirtySrc) {
    Add-Decision $c 'BLOCK' $owner "硬拦截：$dirtySrc"
    continue
  }
  if ($c.path -match '[\*\?]') {
    Add-Decision $c 'BLOCK' $owner '硬拦截：路径含通配符，拒绝按模式删除'
    continue
  }
  $active = Test-Active $c.path $c.newest
  if ($active) {
    Add-Decision $c 'KEEP' $owner "使用中，跳过：$active"
    continue
  }
  switch ($c.category) {
    'explicit' {
      Add-Decision $c 'DELETE' $owner '显式 -Paths 指定；默认移入回收站（可在资源管理器还原）'
    }
    'cargo_target' {
      $parentDir = Split-Path -Parent $c.path
      $looksCargo = (Test-Path -LiteralPath (Join-Path $c.path '.rustc_info.json')) -or
                    (Test-Path -LiteralPath (Join-Path $c.path 'debug\deps')) -or
                    (Test-Path -LiteralPath (Join-Path $c.path 'release\deps')) -or
                    (Test-Path -LiteralPath (Join-Path $parentDir 'Cargo.toml'))
      if (-not $looksCargo) {
        Add-Decision $c 'KEEP' $owner '名字含 target 但不具 cargo 构建产物结构（无 .rustc_info.json / debug|release\deps / 同级 Cargo.toml），归属不明不删'
      } else {
        Add-Decision $c 'DELETE' $owner '未被任何进程占用、最近无写入的 cargo 构建产物，可由 cargo build 重建'
      }
    }
    'pycache' {
      Add-Decision $c 'DELETE' $owner '__pycache__ 纯生成物，删后下次导入自动重建'
    }
    'pytest_cache' {
      Add-Decision $c 'DELETE' $owner '.pytest_cache 纯生成物，删后下次 pytest 自动重建'
    }
    'web_dist' {
      $parentHasPkg = Test-Path -LiteralPath (Join-Path (Split-Path -Parent $c.path) 'package.json')
      if (-not $parentHasPkg) {
        Add-Decision $c 'KEEP' $owner '同名 dist 但同级无 package.json，归属不明不删'
      } elseif (Test-InsideGitWorkTree $c.path) {
        Add-Decision $c 'KEEP' $owner '位于 git 工作树内，保留以免影响在跑的打包流程'
      } else {
        Add-Decision $c 'DELETE' $owner '工作树外的前端 dist 构建输出，可由 npm run build 重建'
      }
    }
    'node_modules' {
      Add-Decision $c 'KEEP' $owner '依赖目录不属于「旧副本」判据，需人工确认后才删'
    }
  }
}

# ---------------------------------------------------------------- 硬拦截：命中即整轮终止
# 保护名单（.git / third_party\external / 证据链 / 脏 worktree 源码 / 通配符）一旦命中，
# 不做「跳过这一项、其余照删」的局部处理 —— 那等于让一份错误的删除清单部分生效。
$blockedItems = @($plan | Where-Object { $_.verdict -eq 'BLOCK' })
if ($blockedItems.Count -gt 0) {
  Write-Log ''
  Write-Log "== 硬拦截（保护名单）=="
  foreach ($b in $blockedItems) {
    Write-Log ("[BLOCK] {0:N2} MB / {1} files | {2} | {3}" -f ($b.bytes / 1MB), $b.files, $b.path, $b.reason)
  }
  Write-Log ("命中 {0} 项硬拦截 → 整轮终止，未删除任何文件（dry-run 与 -Apply 一致）。" -f $blockedItems.Count)
  Save-Log
  exit 1
}

# ---------------------------------------------------------------- TEMP 过期文件
$tempRoots = @()
$tempItems = New-Object System.Collections.Generic.List[object]
if ($Paths.Count -gt 0) {
  # -Paths 是「只处理点名路径」的模式：绝不顺手扫 TEMP。
  # 否则一次 `-Paths <4 个 node_modules> -Apply -Yes` 会在用户只想回收这 4 个目录时，
  # 连带删掉几百个临时文件 —— 「多删了没让我确认过的东西」正是本脚本要消灭的缺陷类型。
  Write-Log '[TEMP] -Paths 模式：跳过 TEMP 扫描（只处理点名路径，不删除任何未点名的文件）'
} else {
if ($env:TEMP) { $tempRoots += $env:TEMP }
if ($env:TMP) { $tempRoots += $env:TMP }
if ($env:WINDIR) { $tempRoots += (Join-Path $env:WINDIR 'Temp') }
$tempRoots = @($tempRoots | Select-Object -Unique | Where-Object { Test-Path -LiteralPath $_ -PathType Container })
$tempItems = New-Object System.Collections.Generic.List[object]
$tempProtectedCount = 0
$swTemp = [Diagnostics.Stopwatch]::StartNew()
foreach ($troot in $tempRoots) {
  $out = Join-Path $env:TEMP ('dh-temp-' + [guid]::NewGuid().ToString('N') + '.tsv')
  $found = [DiskHygieneNative]::ScanOldFiles($troot.TrimEnd('\'), $tempCutoffUnix, $tempAccessCutoffUnix, $out)
  $scanFiles += $out
  $reader = [IO.File]::OpenText($out)
  try {
    while ($null -ne ($l = $reader.ReadLine())) {
      if (-not $l) { continue }
      $p = $l.Split([char]9)
      $ext = [IO.Path]::GetExtension($p[0]).ToLowerInvariant()
      $isLog = ($ext -eq '.log' -or $ext -eq '.tmp' -or $ext -eq '.dmp' -or $ext -eq '.etl')
      if ($isLog -and [int64]$p[2] -ge $logCutoffUnix) { continue }  # 日志按 30 天，其余按 KeepDays
      if ($p[0] -match '\.db(-wal|-shm)?$') { continue }              # 数据库/状态文件永不删
      # TEMP 里的候选同样要过保护名单：本机 %TEMP% 实测存在 D:\temp\mg-autogen-probe-*\...\.git\objects\*.pack
      # 这类「临时目录里的 git 对象库」，旧版会当成过期临时文件删掉。目录级护栏不能只覆盖 -plan。
      if (Test-Protected $p[0]) { $tempProtectedCount++; continue }
      $strict = ([int64]$p[3] -lt $tempCutoffUnix)
      $tempItems.Add([pscustomobject]@{ path = $p[0]; bytes = [int64]$p[1]; newest = [int64]$p[2]; isLog = $isLog; strictAccess = $strict })
    }
  } finally { $reader.Close() }
  Write-Log ("[TEMP] {0} 命中 {1} 个文件" -f $troot, $found)
}
foreach ($f in $scanFiles) { Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }
Write-Log ("[TEMP] 受保护路径下剔除 {0} 个候选文件（.git / third_party\external / 证据链 / 敏感目录等）" -f $tempProtectedCount)
Write-Log ("[PHASE] temp scan {0} files in {1}s" -f $tempItems.Count, [math]::Round($swTemp.Elapsed.TotalSeconds, 1))
}

# ---------------------------------------------------------------- 单文件占用探测（temp 文件可能被进程打开）
function Test-FileLocked([string]$Path) {
  try {
    $fs = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    $fs.Close()
    return $false
  } catch { return $true }
}

# ---------------------------------------------------------------- Top N
$verdictIndex = @{}
foreach ($d in $plan) { $verdictIndex[$d.path.ToLowerInvariant()] = $d }
$topItems = @($map | Sort-Object bytes -Descending | Select-Object -First $Top)
Write-Log ''
Write-Log "== TOP $Top 占用（路径 | 大小 | 占用 | 归属 | 判定）=="
$rank = 0
foreach ($item in $topItems) {
  $rank++
  $occ = Find-Occupant $item.path -Exact
  if (-not $occ) {
    $sub = Find-Occupant $item.path
    if ($sub) { $occ = "否（子目录被 $sub 使用）" }
  }
  if (-not $occ -and $item.newest -gt $idleCutoffUnix) { $occ = "近 $IdleMinutes 分钟内有写入" }
  if (-not $occ) { $occ = '否' }
  $owner = '未知 / 用户数据'
  if ($item.path -match '__pycache__') { $owner = 'Python 字节码缓存' }
  elseif ($item.path -match '(?i)target') { $owner = 'cargo 构建产物' }
  elseif ($item.path -match 'node_modules') { $owner = 'npm/pnpm 依赖' }
  elseif ($item.path -match '(^|\\)\.git(\\|$)') { $owner = 'git 对象库' }
  elseif ($item.path -match '(?i)(cache|temp|tmp)') { $owner = '缓存/临时' }
  $known = $verdictIndex[$item.path.ToLowerInvariant()]
  $verdict = '保留：未命中白名单（不认识不删）'
  if ($known) { $verdict = "$($known.verdict)：$($known.reason)" }
  Write-Log ("[{0,2}] {1,8:N2} GB | {2} | 占用={3} | {4} | {5}" -f $rank, ($item.bytes / 1GB), $item.path, $occ, $owner, $verdict)
}

# ---------------------------------------------------------------- 兼容旧快照模式（check-disk-budget.py 读 latest.json）
if ($Report) {
  if (-not $ReportPath) {
    $stateBase = if ($env:LOCALAPPDATA) { $env:LOCALAPPDATA } else { Join-Path $homeDir '.local\share' }
    $ReportPath = Join-Path $stateBase 'Marguerite\disk-hygiene\latest.json'
  }
  $stateDir = Split-Path -Parent $ReportPath
  $historyDir = Join-Path $stateDir 'history'
  New-Item -ItemType Directory -Force -Path $stateDir | Out-Null
  $watchPaths = @(
    (Join-Path $homeDir '.trae-cn\assistant'),
    (Join-Path $homeDir 'AppData\Local\Temp'),
    (Join-Path $homeDir 'AppData\Local\Marguerite'),
    (Join-Path $homeDir '.workbuddy'),
    (Join-Path $homeDir 'AppData\Roaming\Trae CN\ModularData\ai-agent'),
    (Join-Path $homeDir '.cargo\registry'),
    (Join-Path $homeDir 'AppData\Local\ms-playwright')
  )
  $directories = @()
  foreach ($w in $watchPaths) {
    if (-not (Test-Path -LiteralPath $w -PathType Container)) { continue }
    $tmp = Join-Path $env:TEMP ('dh-rep-' + [guid]::NewGuid().ToString('N') + '.tsv')
    $line = [DiskHygieneNative]::Scan($w.TrimEnd('\'), 0, [int64]0, $tmp)
    Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
    $f = $line.Split([char]9)
    $directories += [pscustomobject]@{ path = $f[0]; bytes = [int64]$f[1]; files = [int64]$f[2] }
  }
  $cDrive = [IO.DriveInfo]::new('C:')
  $current = [pscustomobject]@{
    timestamp    = $now.ToString('o')
    c_free_bytes = [int64]$cDrive.AvailableFreeSpace
    directories  = @{}
  }
  foreach ($d in $directories) { $current.directories | Add-Member -NotePropertyName $d.path -NotePropertyValue ([pscustomobject]@{ bytes = $d.bytes }) }
  New-Item -ItemType Directory -Force -Path $historyDir | Out-Null
  $snapshotPath = Join-Path $historyDir ('snapshot-' + $now.ToString('yyyyMMdd-HHmmss') + "-$PID.json")
  [IO.File]::WriteAllText($snapshotPath, ($current | ConvertTo-Json -Depth 6), (New-Object Text.UTF8Encoding($false)))
  $history = @(Get-ChildItem -LiteralPath $historyDir -Filter 'snapshot-*.json' -File |
    Where-Object { $_.LastWriteTime -ge $now.AddDays(-3) } | Sort-Object LastWriteTime |
    ForEach-Object { Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json })
  if ($history.Count -eq 0 -or $history[-1].timestamp -ne $current.timestamp) { $history += $current }
  $reportObject = [pscustomobject]@{
    schema_version   = 1
    generated_at     = $now.ToString('o')
    mode             = 'dry-run-report'
    c_drive          = [pscustomobject]@{
      total_bytes   = [int64]$cDrive.TotalSize
      free_bytes    = [int64]$cDrive.AvailableFreeSpace
      free_gib      = [math]::Round($cDrive.AvailableFreeSpace / 1GB, 3)
      free_percent  = [math]::Round(100 * $cDrive.AvailableFreeSpace / $cDrive.TotalSize, 3)
    }
    thresholds       = [pscustomobject]@{ minimum_free_bytes = [int64]30GB; warning_free_percent = 15; maximum_growth_bytes_per_day = [int64]2GB; keep_days = $KeepDays }
    warning          = ($cDrive.AvailableFreeSpace -lt 30GB -or (100 * $cDrive.AvailableFreeSpace / $cDrive.TotalSize) -lt 15)
    candidates       = @($plan | Where-Object { $_.verdict -eq 'DELETE' } | ForEach-Object { [pscustomobject]@{ category = $_.category; path = $_.path; bytes = $_.bytes; reason = $_.reason } })
    directories      = $directories
    recent_snapshots = $history
  }
  [IO.File]::WriteAllText($ReportPath, ($reportObject | ConvertTo-Json -Depth 8), (New-Object Text.UTF8Encoding($false)))
  Write-Log "report=$ReportPath"
  Save-Log
  exit 0
}

# ---------------------------------------------------------------- 汇总
$deleteBytes = [int64]0
$deleteItems = @($plan | Where-Object { $_.verdict -eq 'DELETE' })
foreach ($d in $deleteItems) { $deleteBytes += $d.bytes }
$tempBytes = [int64]0
foreach ($t in $tempItems) { $tempBytes += $t.bytes }
$reclaimable = $deleteBytes + $tempBytes

Write-Log ''
Write-Log "== 判定汇总 =="
foreach ($group in @($plan | Group-Object category)) {
  $all = @($group.Group)
  $del = @($all | Where-Object { $_.verdict -eq 'DELETE' })
  $delB = [int64]0
  foreach ($d in $del) { $delB += $d.bytes }
  Write-Log ("{0}: 候选 {1} 项 / 删除 {2} 项 / {3:N2} GB" -f $group.Name, $all.Count, $del.Count, ($delB / 1GB))
}
Write-Log ("temp_expired: {0} 个文件 / {1:N2} GB（判定 = 写入早于 {2} 天前 且 最近 1 天未被访问；其中严格「访问也早于 {3} 天」的 {4} 项）" -f $tempItems.Count, ($tempBytes / 1GB), $KeepDays, $KeepDays, @($tempItems | Where-Object { $_.strictAccess }).Count)
Write-Log ("可回收合计: {0:N2} GB" -f ($reclaimable / 1GB))
Write-Log ''
Write-Log "== 保留清单（不删及原因）=="
$keepItems = @($plan | Where-Object { $_.verdict -ne 'DELETE' } | Sort-Object bytes -Descending)
$tinyCount = 0
$tinyBytes = [int64]0
foreach ($k in $keepItems) {
  if ($k.bytes -lt 1MB) { $tinyCount++; $tinyBytes += $k.bytes; continue }
  Write-Log ("[KEEP] {0:N2} GB | {1} | {2}" -f ($k.bytes / 1GB), $k.path, $k.reason)
}
if ($tinyCount -gt 0) {
  Write-Log ("[KEEP] 另有 {0} 项 <1 MB 的候选目录合计 {1:N2} MB，归属不明或无需处理，全部保留（明细见 plan TSV）" -f $tinyCount, ($tinyBytes / 1MB))
}

# 逐项判定落盘，便于人工复核（不被日志的 TOP/汇总截断）
$planFile = Join-Path $LogDir ("$mode-$stamp-plan.tsv")
$planText = New-Object Text.StringBuilder
[void]$planText.AppendLine("verdict`tcategory`tbytes`tfiles`tnewest_unix`tpath`treason")
foreach ($d in ($plan | Sort-Object bytes -Descending)) {
  [void]$planText.AppendLine(("{0}`t{1}`t{2}`t{3}`t{4}`t{5}`t{6}" -f $d.verdict, $d.category, $d.bytes, $d.files, $d.newest, $d.path, ($d.reason -replace "`t", ' ')))
}
foreach ($t in ($tempItems | Sort-Object bytes -Descending)) {
  [void]$planText.AppendLine(("DELETE`ttemp_expired`t{0}`t1`t{1}`t{2}`tTEMP 残留：写入早于 {3} 天前且最近 1 天未被访问" -f $t.bytes, $t.newest, $t.path, $KeepDays))
}
[IO.File]::WriteAllText($planFile, $planText.ToString(), $script:utf8)
Write-Log "plan=$planFile"

if (-not $Apply) {
  Write-Log ''
  Write-Log ("DRY-RUN 结束（未删除任何文件）。可回收 {0:N2} GB。确认后加 -Apply 执行（默认移入回收站）；永久删除需 -Apply -Permanent -ConfirmPermanent。" -f ($reclaimable / 1GB))
  Write-Log "log=$logPath"
  Save-Log
  exit 0
}

# ---------------------------------------------------------------- 删除前确认（清单 + 双通道口令）
# 先把「绝对路径 + 体积 + 文件数」全部打印出来，再要确认。
# 回收站与永久删除是**两个不同的确认**：-Yes 只授权回收站；永久删除只认 -ConfirmPermanent
# 或交互式逐字输入 DELETE PERMANENTLY。拿不到确认就一个文件都不删。
Write-Log ''
Write-Log "== 即将删除（确认清单，模式：$deleteMode）=="
foreach ($d in ($deleteItems | Sort-Object path)) {
  Write-Log ("[DEL] {0,10:N2} MB | {1,8} files | {2}" -f ($d.bytes / 1MB), $d.files, $d.path)
}
foreach ($t in $tempItems) {
  Write-Log ("[DEL] {0,10:N2} MB | {1,8} files | {2}" -f ($t.bytes / 1MB), 1, $t.path)
}
Write-Log ("合计 {0} 个目录 / {1} 个文件 / {2:N2} GB（计划值，来自删除前测量）" -f $deleteItems.Count, $tempItems.Count, (($deleteBytes + $tempBytes) / 1GB))

if ($deleteItems.Count -eq 0 -and $tempItems.Count -eq 0) {
  Write-Log '无可删除项，无需确认，退出（未删除任何文件）。'
  Save-Log
  exit 0
}

if ($deleteMode -eq 'recycle') {
  # 回收站配额 / 是否被关掉：任一不满足就拒绝，绝不让「移入回收站」静默退化成永久删除。
  foreach ($d in $deleteItems) {
    $pol = Get-RecyclePolicy $d.path
    Write-Log ("[POLICY] {0} 回收站：{1}；单次配额 {2:N2} GB" -f $pol.drive, $pol.source, ($pol.maxBytes / 1GB))
    if ($pol.nuke) {
      Write-Log ("[BLOCK] {0}：该卷回收站已被关闭（NukeOnDelete=1），移入回收站会退化成永久删除。拒绝执行；若确实要永久删除，请显式 -Permanent -ConfirmPermanent。" -f $d.path)
      Save-Log
      exit 2
    }
    if ($d.bytes -gt $pol.maxBytes) {
      Write-Log ("[BLOCK] {0}：体积 {1:N2} GB 超过回收站配额 {2:N2} GB，Windows 会改问「是否永久删除」。拒绝执行；请先清空回收站或显式 -Permanent -ConfirmPermanent。" -f $d.path, ($d.bytes / 1GB), ($pol.maxBytes / 1GB))
      Save-Log
      exit 2
    }
  }
  if ($deleteItems.Count -gt 0) {
    $polAll = Get-RecyclePolicy $deleteItems[0].path
    $planTotal = [int64]($deleteBytes + $tempBytes)
    if ($planTotal -gt $polAll.maxBytes) {
      Write-Log ("[BLOCK] 本次合计 {0:N2} GB 超过 {1} 回收站配额 {2:N2} GB，超出部分会被 Windows 要求永久删除。拒绝执行。" -f ($planTotal / 1GB), $polAll.drive, ($polAll.maxBytes / 1GB))
      Save-Log
      exit 2
    }
  }
}

$confirmWord = 'yes'
if ($deleteMode -eq 'permanent') { $confirmWord = 'DELETE PERMANENTLY' }
$approved = $false
if ($deleteMode -eq 'permanent' -and $ConfirmPermanent) {
  Write-Log '[CONFIRM] 永久删除已由 -ConfirmPermanent 显式授权'
  $approved = $true
} elseif ($deleteMode -eq 'recycle' -and $Yes) {
  Write-Log '[CONFIRM] 移入回收站已由 -Yes 显式授权'
  $approved = $true
}
if (-not $approved) {
  $interactive = $true
  try { if ([Console]::IsInputRedirected -or -not [Environment]::UserInteractive) { $interactive = $false } } catch { $interactive = $false }
  if (-not $interactive) {
    $flag = '-Yes'
    if ($deleteMode -eq 'permanent') { $flag = '-ConfirmPermanent' }
    Write-Log ("[ABORT] 非交互模式缺少确认：{0} 模式必须显式传 {1}。未删除任何文件。" -f $deleteMode, $flag)
    Save-Log
    exit 2
  }
  $ans = Read-Host "确认执行？$deleteMode 模式，请输入 $confirmWord"
  if ($ans -cne $confirmWord) {
    Write-Log ("[ABORT] 确认口令不匹配（输入 '{0}'），未删除任何文件。" -f $ans)
    Save-Log
    exit 2
  }
  $approved = $true
}

# ---------------------------------------------------------------- 执行删除
Write-Log ''
Write-Log "== APPLY 开始（模式：$deleteMode）=="
$deletedBytes = [int64]0
$deletedFiles = [int64]0
$deletedDirs = 0
$failed = 0
$skipped = 0
if ($deleteMode -eq 'recycle') { Add-Type -AssemblyName Microsoft.VisualBasic }

foreach ($d in ($deleteItems | Sort-Object path)) {
  $path = $d.path
  if (-not (Test-Path -LiteralPath $path -PathType Container)) {
    Write-Log "[SKIP] 已不存在 $path"
    $skipped++
    continue
  }
  if ($path -match '[\*\?]') {
    Write-Log "[SKIP] 路径含通配符（拒绝删除）$path"
    $skipped++
    continue
  }
  $prot = Test-Protected $path
  if ($prot) {
    Write-Log "[SKIP] 二次校验受保护（$prot）$path"
    $skipped++
    continue
  }
  $dirtySrc = Test-DirtyWorktreeSource $path
  if ($dirtySrc) {
    Write-Log "[SKIP] 二次校验硬拦截（$dirtySrc）$path"
    $skipped++
    continue
  }
  $active = Test-Active $path $d.newest
  if ($active) {
    Write-Log "[SKIP] 二次校验占用中（$active）$path"
    $skipped++
    continue
  }
  if ($deleteMode -eq 'recycle') {
    try {
      Remove-ToRecycleBin -Path $path -Directory
      if (Test-Path -LiteralPath $path) {
        $failed++
        Write-Log "[FAIL] 移入回收站后路径仍存在：$path"
      } else {
        $deletedDirs++
        $deletedBytes += $d.bytes
        $deletedFiles += $d.files
        Write-Log ("[OK]   {0} | 已移入回收站 | 计划 {1:N2} GB / {2} 文件（删除前测量值）" -f $path, ($d.bytes / 1GB), $d.files)
      }
    } catch {
      $failed++
      Write-Log "[FAIL] 移入回收站失败 $path：$($_.Exception.Message)"
    }
    continue
  }
  $b = [int64]0; $f = [int64]0; $errCount = 0
  $errText = [DiskHygieneNative]::DeleteTree($path, [ref]$b, [ref]$f, [ref]$errCount)
  $deletedBytes += $b
  $deletedFiles += $f
  if ($errCount -gt 0 -or (Test-Path -LiteralPath $path)) {
    $failed++
    Write-Log ("[FAIL] {0} | 计划 {1:N2} GB / 实删 {2:N2} GB / 错误 {3} | {4}" -f $path, ($d.bytes / 1GB), ($b / 1GB), $errCount, $errText)
  } else {
    $deletedDirs++
    Write-Log ("[OK]   {0} | 计划 {1:N2} GB / 实删 {2:N2} GB" -f $path, ($d.bytes / 1GB), ($b / 1GB))
  }
}

# temp 文件逐个删（每个都做锁探测 + 重删前校验）
foreach ($t in $tempItems) {
  if (-not (Test-Path -LiteralPath $t.path -PathType Leaf)) { continue }
  if (Test-FileLocked $t.path) {
    $skipped++
    Write-Log "[SKIP] temp 文件被占用 $($t.path)"
    continue
  }
  try {
    if ($deleteMode -eq 'recycle') { Remove-ToRecycleBin -Path $t.path }
    else { Remove-Item -LiteralPath $t.path -Force -ErrorAction Stop }
    $deletedBytes += $t.bytes
    $deletedFiles++
  } catch {
    $failed++
    Write-Log "[FAIL] temp 文件删除失败 $($t.path): $($_.Exception.Message)"
  }
}

$freeAfter = @{}
foreach ($root in $driveRoots) {
  $letter = $root.Substring(0, 2)
  if ($skippedDrives -contains $letter) { $freeAfter[$letter] = $freeBefore[$letter]; continue }
  $freeAfter[$letter] = [int64]([IO.DriveInfo]::new($letter)).AvailableFreeSpace
}
$freeDelta = [int64]0
foreach ($letter in $freeBefore.Keys) { $freeDelta += ($freeAfter[$letter] - $freeBefore[$letter]) }

Write-Log ''
Write-Log "== 四个数 =="
$scannedBytes = [int64]0
foreach ($s in $scanSummary) { $scannedBytes += $s.bytes }
foreach ($root in $driveRoots) {
  $letter = $root.Substring(0, 2)
  if ($skippedDrives -contains $letter) {
    Write-Log ("{0} 设备无响应，本次未扫描（可用 {1:N2} GB，沿用扫描前读数）" -f $letter, ($freeBefore[$letter] / 1GB))
    continue
  }
  $di = [IO.DriveInfo]::new($letter)
  Write-Log ("{0} 总计 {1:N2} GB / 已用 {2:N2} GB / 可用 {3:N2} GB（前 {4:N2} GB）" -f $letter, ($di.TotalSize / 1GB), (($di.TotalSize - $di.AvailableFreeSpace) / 1GB), ($di.AvailableFreeSpace / 1GB), ($freeBefore[$letter] / 1GB))
}
Write-Log ("扫描: {0:N2} GB / {1} 个文件" -f ($scannedBytes / 1GB), (($scanSummary | Measure-Object files -Sum).Sum))
Write-Log ("可回收: {0:N2} GB" -f ($reclaimable / 1GB))
if ($deleteMode -eq 'recycle') {
  Write-Log ("移入回收站: {0:N2} GB / {1} 个目录 / {2} 个文件（体积为删除前测量值）" -f ($deletedBytes / 1GB), $deletedDirs, $deletedFiles)
  Write-Log ("磁盘可用空间增量: {0:N2} GB —— 移入回收站不释放空间，清空回收站后才释放（这是与永久删除的关键区别）。" -f ($freeDelta / 1GB))
} else {
  Write-Log ("实际删除（永久）: {0:N2} GB（删除 {1} 个目录 / {2} 个文件；磁盘可用空间增量 {3:N2} GB）" -f ($deletedBytes / 1GB), $deletedDirs, $deletedFiles, ($freeDelta / 1GB))
}
Write-Log ("保留: {0} 个目录 / {1:N2} GB（删除阶段跳过 {2} 项，逐条原因见日志，{3} 项失败）" -f $keepItems.Count, ((($keepItems | Measure-Object bytes -Sum).Sum) / 1GB), $skipped, $failed)
Write-Log "log=$logPath"
Save-Log
if ($failed -gt 0) { exit 1 }
exit 0

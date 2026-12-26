param(
  [string]$Device = '192.168.0.1',
  [string]$BackupDir = ''
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $BackupDir) { $BackupDir = Join-Path (Split-Path -Parent $repoRoot) 'branding-backup' }
$sshOpts = @('-o', 'BatchMode=yes', '-o', 'ConnectTimeout=6', '-o', 'StrictHostKeyChecking=no', '-o', 'UserKnownHostsFile=NUL')
$target = "root@$Device"

$files = @(
  'usr/share/ucode/luci/version.uc',
  'www/luci-static/resources/view/status/include/15_u60.js',
  'www/luci-static/resources/view/u60/kmods.js',
  'www/luci-static/resources/view/u60/repeater.js',
  'www/luci-static/resources/view/u60/screen.js',
  'usr/share/ucode/luci/template/themes/mwrt/header.ut',
  'usr/share/ucode/luci/template/themes/mwrt/sysauth.ut',
  'www/u60/index.html',
  'www/u60/manifest.webmanifest',
  'www/u60/app.js',
  'www/luci-static/mwrt/css/cascade.css',
  'etc/hotplug.d/iface/25-u60-wifi-lan',
  'usr/sbin/u60-modemd'
)

New-Item -ItemType Directory -Force -Path $BackupDir | Out-Null

# 1. 远端与本地备份（仅首次备份原厂文件，保证幂等）
$backupList = ($files + @('etc/config/dhcp', 'etc/hosts')) -join ' '
$backupSh = @"
set -eu
mkdir -p /data/backup/custom-overlay-orig
for rel in $backupList; do
  src="/`$rel"
  dst="/data/backup/custom-overlay-orig/`$rel"
  if [ -f "`$src" ] && [ ! -f "`$dst" ]; then
    mkdir -p "`$(dirname "`$dst")"
    cp -pf "`$src" "`$dst"
  fi
done
echo "REMOTE_BACKUP_OK"
"@ -replace "`r`n","`n"
$bB64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($backupSh))
& ssh @sshOpts $target "echo $bB64 | base64 -d | sh"

$localSnap = Join-Path $BackupDir 'remote-orig.tar.gz'
if (-not (Test-Path $localSnap)) {
  $tarCmd = "tar -czf - -C /data/backup/custom-overlay-orig ."
  cmd /c "ssh -o BatchMode=yes -o ConnectTimeout=6 -o StrictHostKeyChecking=no -o UserKnownHostsFile=NUL $target `"$tarCmd`" > `"$localSnap`""
  if ($LASTEXITCODE -ne 0) { throw "本地备份归档失败" }
  Write-Output "已保存本地原始备份: $localSnap"
}

# 2. 按纯 LF 下发定制文件并保留权限
$stageDir = Join-Path $env:TEMP ("u60-overlay-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
try {
  foreach ($rel in $files) {
    $srcPath = Join-Path $repoRoot ("rootfs-overlay/" + $rel)
    $dstPath = Join-Path $stageDir $rel
    $dstParent = Split-Path -Parent $dstPath
    New-Item -ItemType Directory -Force -Path $dstParent | Out-Null
    $raw = [System.IO.File]::ReadAllText($srcPath, [System.Text.Encoding]::UTF8)
    $lf = $raw -replace "`r`n", "`n"
    [System.IO.File]::WriteAllText($dstPath, $lf, (New-Object System.Text.UTF8Encoding($false)))
  }

  $tarFile = Join-Path $stageDir 'overlay.tar'
  & tar -cf $tarFile -C $stageDir usr www etc
  if ($LASTEXITCODE -ne 0) { throw "打包 overlay.tar 失败" }

  cmd /c "ssh -o BatchMode=yes -o ConnectTimeout=6 -o StrictHostKeyChecking=no -o UserKnownHostsFile=NUL $target `"cat > /tmp/u60-custom-overlay.tar`" < `"$tarFile`""
  if ($LASTEXITCODE -ne 0) { throw "上传 overlay.tar 失败" }
} finally {
  Remove-Item -Recurse -Force -Path $stageDir -ErrorAction SilentlyContinue
}

# 3. 解包、清理 mwrt.me（保留其他全部 dhcp/hosts 配置）、清缓存并平滑 reload
$applySh = @'
set -eu
tar -xf /tmp/u60-custom-overlay.tar -C /
rm -f /tmp/u60-custom-overlay.tar
chmod 0755 /etc/hotplug.d/iface/25-u60-wifi-lan /usr/sbin/u60-modemd

# 清理 /etc/hosts 中 mwrt.me 条目
if grep -q '[[:space:]]mwrt\.me$' /etc/hosts 2>/dev/null; then
  sed -i '/[[:space:]]mwrt\.me$/d' /etc/hosts
fi

# 清理 /etc/config/dhcp 中 mwrt.me 条目
lan_ip="$(uci -q get network.lan.ipaddr 2>/dev/null || :)"
lan_ip="${lan_ip%%/*}"
[ -n "$lan_ip" ] || lan_ip="192.168.0.1"
uci -q batch <<UCIEOF >/dev/null 2>&1 || :
delete dhcp.mwrt_domain
del_list dhcp.@dnsmasq[0].address='/mwrt.me/192.168.0.1'
del_list dhcp.@dnsmasq[0].address='/mwrt.me/$lan_ip'
commit dhcp
UCIEOF

# 清理 LuCI 缓存并平滑重载必要服务（不重启 5G/Wi-Fi/Mihomo/WG/TS）
rm -rf /tmp/luci-indexcache* /tmp/luci-modulecache/
/etc/init.d/rpcd reload >/dev/null 2>&1 || /etc/init.d/rpcd restart >/dev/null 2>&1 || :
/etc/init.d/dnsmasq reload >/dev/null 2>&1 || :
echo "APPLY_OVERLAY_OK"
'@ -replace "`r`n","`n"
$aB64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($applySh))
& ssh @sshOpts $target "echo $aB64 | base64 -d | sh"

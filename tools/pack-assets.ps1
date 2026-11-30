# Compresses web assets for embedding into mdview.exe (design doc 12.3). Each <InDir>/<file> is
# written to <OutDir>/<file>.xp with the Windows Compression API (buffer mode), which mdview.exe
# decompresses with the same API when the page requests the file. Files loaded at start-up use
# XPRESS_HUFF (fast to decompress); the -Lzms files, loaded later, use LZMS (smaller, slower).
# No extra library is needed on either side (cabinet.dll ships with Windows 8 and later).
# Called by src-win/build.rs:
#   powershell -File tools/pack-assets.ps1 -InDir web/dist -OutDir <dir> -Files main.js,mermaid.js -Lzms mermaid.js
param(
  [Parameter(Mandatory)] [string]$InDir,
  [Parameter(Mandatory)] [string]$OutDir,
  # Comma-separated, relative to InDir.
  [Parameter(Mandatory)] [string]$Files,
  # Comma-separated subset of Files to compress with LZMS.
  [string]$Lzms = ''
)
$ErrorActionPreference = 'Stop'
Add-Type -Namespace MdviewPack -Name Native -MemberDefinition @'
[DllImport("cabinet.dll", SetLastError = true)]
public static extern bool CreateCompressor(uint algorithm, System.IntPtr routines, out System.IntPtr handle);
[DllImport("cabinet.dll", SetLastError = true)]
public static extern bool Compress(System.IntPtr handle, byte[] data, System.UIntPtr size, byte[] buffer,
                                   System.UIntPtr bufferSize, out System.UIntPtr compressedSize);
[DllImport("cabinet.dll")]
public static extern bool CloseCompressor(System.IntPtr handle);
'@

$COMPRESS_ALGORITHM_XPRESS_HUFF = 4
$COMPRESS_ALGORITHM_LZMS = 5
$lzmsFiles = @($Lzms -split ',' | Where-Object { $_ })
$compressors = @{}
foreach ($algorithm in $COMPRESS_ALGORITHM_XPRESS_HUFF, $COMPRESS_ALGORITHM_LZMS) {
  $h = [IntPtr]::Zero
  if (-not [MdviewPack.Native]::CreateCompressor($algorithm, [IntPtr]::Zero, [ref]$h)) {
    throw "CreateCompressor($algorithm) failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
  }
  $compressors[$algorithm] = $h
}
try {
  New-Item -ItemType Directory -Force $OutDir | Out-Null
  foreach ($file in ($Files -split ',' | Where-Object { $_ })) {
    $data = [IO.File]::ReadAllBytes((Join-Path $InDir $file))
    $algorithm = if ($lzmsFiles -contains $file) { $COMPRESS_ALGORITHM_LZMS } else { $COMPRESS_ALGORITHM_XPRESS_HUFF }
    $handle = $compressors[$algorithm]
    $size = [UIntPtr]::new([uint64]$data.Length)
    # A null output buffer asks for the size needed.
    $needed = [UIntPtr]::Zero
    [void][MdviewPack.Native]::Compress($handle, $data, $size, $null, [UIntPtr]::Zero, [ref]$needed)
    $buffer = New-Object byte[] ([int]$needed.ToUInt64())
    $written = [UIntPtr]::Zero
    $capacity = [UIntPtr]::new([uint64]$buffer.Length)
    if (-not [MdviewPack.Native]::Compress($handle, $data, $size, $buffer, $capacity, [ref]$written)) {
      throw "Compress failed for ${file}: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    }
    $out = Join-Path $OutDir "$file.xp"
    New-Item -ItemType Directory -Force (Split-Path $out) | Out-Null
    $stream = [IO.File]::Create($out)
    try { $stream.Write($buffer, 0, [int]$written.ToUInt64()) } finally { $stream.Close() }
  }
} finally {
  foreach ($h in $compressors.Values) { [void][MdviewPack.Native]::CloseCompressor($h) }
}

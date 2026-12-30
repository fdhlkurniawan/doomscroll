$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$ModelsDir = Join-Path $PSScriptRoot "..\src-tauri\resources\models"
New-Item -ItemType Directory -Force -Path $ModelsDir | Out-Null

$Models = @(
  @{
    Name = "palm_detection_mediapipe_2023feb.onnx"
    Url = "https://huggingface.co/opencv/palm_detection_mediapipe/resolve/main/palm_detection_mediapipe_2023feb.onnx"
    Sha256 = "78FF51C38496B7FC8B8EBDB6CC8C1ABB02FA6C38427C6848254CDABA57FCCE7C"
  },
  @{
    Name = "handpose_estimation_mediapipe_2023feb.onnx"
    Url = "https://huggingface.co/opencv/handpose_estimation_mediapipe/resolve/main/handpose_estimation_mediapipe_2023feb.onnx"
    Sha256 = "DB0898AE717B76B075D9BF563AF315B29562E11F8DF5027A1EF07B02BEF6D81C"
  }
)

foreach ($m in $Models) {
  $dest = Join-Path $ModelsDir $m.Name
  $needDownload = $true

  if (Test-Path $dest) {
    $actual = (Get-FileHash -Path $dest -Algorithm SHA256).Hash
    if ($actual -eq $m.Sha256) {
      Write-Output "OK (cached): $($m.Name)"
      $needDownload = $false
    } else {
      Write-Output "HASH MISMATCH, re-downloading: $($m.Name)"
    }
  }

  if ($needDownload) {
    Write-Output "Downloading $($m.Name)..."
    Invoke-WebRequest -Uri $m.Url -OutFile $dest -UseBasicParsing
    $actual = (Get-FileHash -Path $dest -Algorithm SHA256).Hash
    if ($actual -ne $m.Sha256) {
      Remove-Item $dest -Force -ErrorAction SilentlyContinue
      throw "SHA-256 mismatch for $($m.Name): expected $($m.Sha256), got $actual"
    }
    Write-Output "OK (verified): $($m.Name)"
  }
}

Write-Output "All DoomScroll ONNX models are ready."

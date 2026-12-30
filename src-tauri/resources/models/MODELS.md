# Models — DoomScroll (OpenCV Zoo MediaPipe ONNX)

Model *hand tracking* resmi yang digunakan DoomScroll berasal dari **OpenCV Zoo** (konversi ONNX dari model MediaPipe Hands). File biner `.onnx` **tidak** disimpan di riwayat Git (diabaikan lewat `.gitignore`); jalankan `scripts/download-models.ps1` untuk mengunduh dan memverifikasi *checksum* SHA-256 secara otomatis.

## 1. Palm Detection (`palm_detection_mediapipe_2023feb.onnx`)

| Properti | Nilai |
|---|---|
| **Sumber** | `https://huggingface.co/opencv/palm_detection_mediapipe/resolve/main/palm_detection_mediapipe_2023feb.onnx` |
| **Repo Asal** | [opencv/opencv_zoo — `models/palm_detection_mediapipe`](https://github.com/opencv/opencv_zoo/tree/main/models/palm_detection_mediapipe) |
| **Lisensi** | Apache-2.0 |
| **Ukuran File** | `3,905,734` bytes (~3,72 MB) |
| **SHA-256** | `78FF51C38496B7FC8B8EBDB6CC8C1ABB02FA6C38427C6848254CDABA57FCCE7C` |
| **Input** | `[1, 192, 192, 3]` (`NHWC`, `f32`, RGB dalam rentang `[0.0, 1.0]`, *letterbox* rata tengah dengan padding hitam `(0, 0, 0)`) |
| **Output** | Regresor `[1, 2016, 18]` (4 bbox + 7×2 keypoints), Logit skor `[1, 2016, 1]` (*sigmoid*, threshold `0.5`, NMS `0.3`) |
| **SSD Anchors** | `2,016` anchor (`24×24×2 = 1,152` + `12×12×6 = 864`) |

## 2. Hand Pose / Landmark (`handpose_estimation_mediapipe_2023feb.onnx`)

| Properti | Nilai |
|---|---|
| **Sumber** | `https://huggingface.co/opencv/handpose_estimation_mediapipe/resolve/main/handpose_estimation_mediapipe_2023feb.onnx` |
| **Repo Asal** | [opencv/opencv_zoo — `models/handpose_estimation_mediapipe`](https://github.com/opencv/opencv_zoo/tree/main/models/handpose_estimation_mediapipe) |
| **Lisensi** | Apache-2.0 |
| **Ukuran File** | `4,099,621` bytes (~3,91 MB) |
| **SHA-256** | `DB0898AE717B76B075D9BF563AF315B29562E11F8DF5027A1EF07B02BEF6D81C` |
| **Input** | `[1, 224, 224, 3]` (`NHWC`, `f32`, RGB dalam rentang `[0.0, 1.0]`, *affine warp-crop* selaras vertikal terhadap pergelangan→pangkal jari tengah) |
| **Output** | `landmarks` `[1, 63]` (21×3 koordinat layar dalam piksel `0..224`), `conf` `[1, 1]` (skor keberadaan tangan), `handedness` `[1, 1]` (`0` kiri .. `1` kanan), `world_landmarks` `[1, 63]` (21×3 koordinat metrik) |

## Catatan Runtime
- Default runtime: **ONNX Runtime CPU (`ort = "=2.0.0-rc.15"`)** dengan *memory pattern* aktif, *intra threads* dibatasi (`2`), *inter threads* (`1`), dan *arena shrinkage* (`cpu:0`).
- Seluruh inferensi berjalan **100% offline** — tidak ada gambar atau frame yang dikirim ke jaringan maupun disimpan ke disk.

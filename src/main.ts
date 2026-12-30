import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type SensorStatus = "idle" | "tracking" | "scrolling" | "locked" | "camera_error";
type AppProfile = "reading" | "short_video" | "youtube" | "media_player" | "presentation";

interface AppSnapshot {
  status: SensorStatus;
  tracking_enabled: boolean;
  profile: AppProfile;
  hud_enabled: boolean;
  hotkey: string;
  active_hotkey: string;
  camera_index: number;
  camera_error: string | null;
  processing_ms_p50: number;
  config_path: string;
  log_dir: string;
}

interface CameraDeviceInfo {
  index: number;
  name: string;
  description: string;
}

const el = <T extends HTMLElement>(id: string): T => {
  const node = document.getElementById(id);
  if (!node) throw new Error(`Missing element #${id}`);
  return node as T;
};

const statusDot = el<HTMLSpanElement>("statusDot");
const statusBadge = el<HTMLSpanElement>("statusBadge");
const statusSubtitle = el<HTMLParagraphElement>("statusSubtitle");
const btnToggleLock = el<HTMLButtonElement>("btnToggleLock");
const cameraSelect = el<HTMLSelectElement>("cameraSelect");
const profileSelect = el<HTMLSelectElement>("profileSelect");
const chkHud = el<HTMLInputElement>("chkHud");
const configPath = el<HTMLElement>("configPath");
const logDir = el<HTMLElement>("logDir");
const hotkeyLabel = el<HTMLElement>("hotkeyLabel");
const procMsLabel = el<HTMLElement>("procMsLabel");

const STATUS_TEXT: Record<SensorStatus, string> = {
  idle: "Idle",
  tracking: "Tracking",
  scrolling: "Scrolling",
  locked: "Terkunci",
  camera_error: "Kamera Error",
};

function render(snapshot: AppSnapshot): void {
  const isLocked = snapshot.status === "locked" || snapshot.status === "camera_error";
  statusDot.classList.toggle("locked", isLocked);
  statusBadge.classList.toggle("locked", isLocked);
  statusBadge.textContent = STATUS_TEXT[snapshot.status] ?? snapshot.status;

  if (snapshot.status === "camera_error" && snapshot.camera_error) {
    statusSubtitle.textContent = snapshot.camera_error;
  } else if (snapshot.tracking_enabled) {
    statusSubtitle.textContent = "Pipeline native aktif — arahkan tangan atau tekan hotkey untuk mengunci.";
  } else {
    statusSubtitle.textContent = `Kamera mati (mode hemat). Tekan ${snapshot.active_hotkey} atau klik Aktifkan Tracking.`;
  }

  btnToggleLock.textContent = snapshot.tracking_enabled
    ? "Kunci & Matikan Kamera"
    : "Aktifkan Tracking";
  profileSelect.value = snapshot.profile;
  cameraSelect.value = String(snapshot.camera_index);
  chkHud.checked = snapshot.hud_enabled;
  configPath.textContent = snapshot.config_path;
  logDir.textContent = snapshot.log_dir;
  hotkeyLabel.textContent = snapshot.active_hotkey;
  procMsLabel.textContent =
    snapshot.processing_ms_p50 > 0 ? `${snapshot.processing_ms_p50.toFixed(1)} ms` : "—";
}

async function loadCameras(): Promise<void> {
  const cams = await invoke<CameraDeviceInfo[]>("list_cameras");
  cameraSelect.innerHTML = "";
  if (cams.length === 0) {
    const opt = document.createElement("option");
    opt.value = "0";
    opt.textContent = "Tidak ada kamera terdeteksi";
    cameraSelect.appendChild(opt);
    return;
  }
  for (const cam of cams) {
    const opt = document.createElement("option");
    opt.value = String(cam.index);
    opt.textContent = `[${cam.index}] ${cam.name}`;
    cameraSelect.appendChild(opt);
  }
}

async function init(): Promise<void> {
  try {
    await loadCameras();
    const snap = await invoke<AppSnapshot>("get_app_snapshot");
    render(snap);
  } catch (err) {
    statusSubtitle.textContent = `Gagal memuat status: ${String(err)}`;
  }

  await listen<AppSnapshot>("app-state-changed", (event) => {
    render(event.payload);
  });

  btnToggleLock.addEventListener("click", async () => {
    const snap = await invoke<AppSnapshot>("toggle_lock");
    render(snap);
  });

  cameraSelect.addEventListener("change", async () => {
    const snap = await invoke<AppSnapshot>("set_camera_index", {
      index: Number(cameraSelect.value),
    });
    render(snap);
  });

  profileSelect.addEventListener("change", async () => {
    const snap = await invoke<AppSnapshot>("set_profile", {
      profile: profileSelect.value as AppProfile,
    });
    render(snap);
  });

  chkHud.addEventListener("change", async () => {
    const snap = await invoke<AppSnapshot>("set_hud_enabled", {
      enabled: chkHud.checked,
    });
    render(snap);
  });
}

void init();

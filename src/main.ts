import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type SensorStatus = "idle" | "locked";
type AppProfile = "reading" | "short_video" | "youtube" | "media_player" | "presentation";

interface AppSnapshot {
  status: SensorStatus;
  profile: AppProfile;
  hud_enabled: boolean;
  hotkey: string;
  config_path: string;
  log_dir: string;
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
const profileSelect = el<HTMLSelectElement>("profileSelect");
const chkHud = el<HTMLInputElement>("chkHud");
const configPath = el<HTMLElement>("configPath");
const logDir = el<HTMLElement>("logDir");
const hotkeyLabel = el<HTMLElement>("hotkeyLabel");

function render(snapshot: AppSnapshot): void {
  const isLocked = snapshot.status === "locked";
  statusDot.classList.toggle("locked", isLocked);
  statusBadge.classList.toggle("locked", isLocked);
  statusBadge.textContent = isLocked ? "Terkunci" : "Idle";
  statusSubtitle.textContent = isLocked
    ? "Sensor dikunci — tekan Ctrl+Alt+G atau tombol untuk membuka."
    : "Core Rust aktif di System Tray (kamera & AI menyusul di Fase 2).";
  btnToggleLock.textContent = isLocked ? "Buka Kunci" : "Kunci Sensor";
  profileSelect.value = snapshot.profile;
  chkHud.checked = snapshot.hud_enabled;
  configPath.textContent = snapshot.config_path;
  logDir.textContent = snapshot.log_dir;
  hotkeyLabel.textContent = snapshot.hotkey;
}

async function init(): Promise<void> {
  try {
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

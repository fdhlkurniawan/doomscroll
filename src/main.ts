import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type SensorStatus = "idle" | "tracking" | "scrolling" | "locked" | "camera_error";
type AppProfile = "reading" | "short_video" | "youtube" | "media_player" | "presentation";

interface AppSnapshot {
  status: SensorStatus;
  tracking_enabled: boolean;
  profile: AppProfile;
  hud_enabled: boolean;
  enable_right_click: boolean;
  dwell_click_enabled: boolean;
  cursor_sensitivity: number;
  trigger_up: number;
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

const el = <T extends Element>(id: string): T => {
  const node = document.getElementById(id);
  if (!node) throw new Error(`Missing element #${id}`);
  return node as unknown as T;
};

const themeBtn = el<HTMLButtonElement>("themeBtn");
const themeIcon = el<SVGElement>("themeIcon");
const heroEmblem = el<HTMLDivElement>("heroEmblem");
const statusPill = el<HTMLSpanElement>("statusPill");
const statusText = el<HTMLSpanElement>("statusText");
const hotkeyLabel = el<HTMLSpanElement>("hotkeyLabel");
const cameraErrorText = el<HTMLParagraphElement>("cameraErrorText");
const mainSwitch = el<HTMLButtonElement>("mainSwitch");

const swRightClick = el<HTMLButtonElement>("swRightClick");
const swDwellClick = el<HTMLButtonElement>("swDwellClick");
const swHud = el<HTMLButtonElement>("swHud");

const cameraSelect = el<HTMLSelectElement>("cameraSelect");
const camStatePill = el<HTMLSpanElement>("camStatePill");
const sensSlider = el<HTMLInputElement>("sensSlider");
const sensVal = el<HTMLSpanElement>("sensVal");
const trigSlider = el<HTMLInputElement>("trigSlider");
const trigVal = el<HTMLSpanElement>("trigVal");

const SUN_SVG =
  '<circle cx="12" cy="12" r="5"/><line x1="12" y1="1" x2="12" y2="3"/><line x1="12" y1="21" x2="12" y2="23"/><line x1="4.22" y1="4.22" x2="5.64" y2="5.64"/><line x1="18.36" y1="18.36" x2="19.78" y2="19.78"/><line x1="1" y1="12" x2="3" y2="12"/><line x1="21" y1="12" x2="23" y2="12"/><line x1="4.22" y1="19.78" x2="5.64" y2="18.36"/><line x1="18.36" y1="5.64" x2="19.78" y2="4.22"/>';
const MOON_SVG = '<path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/>';

const STATUS_LABELS: Record<SensorStatus, string> = {
  idle: "Siap",
  tracking: "Aktif",
  scrolling: "Scrolling",
  locked: "Nonaktif",
  camera_error: "Kamera Bermasalah",
};

let lastSnap: AppSnapshot | null = null;
let saveTimer: number | null = null;

function applyTheme(dark: boolean): void {
  document.body.classList.toggle("theme-dark", dark);
  themeIcon.innerHTML = dark ? SUN_SVG : MOON_SVG;
  localStorage.setItem("doomscroll-theme", dark ? "dark" : "light");
}

function setSwitch(btn: HTMLButtonElement, on: boolean): void {
  btn.setAttribute("aria-checked", String(on));
}

function selectPane(paneKey: string): void {
  document.querySelectorAll<HTMLButtonElement>(".pane-tab").forEach((tab) => {
    const active = tab.dataset.pane === paneKey;
    tab.classList.toggle("active", active);
    tab.setAttribute("aria-selected", String(active));
  });
  document.querySelectorAll<HTMLElement>(".inner-pane").forEach((pane) => {
    pane.classList.toggle("hidden", pane.id !== `pane-${paneKey}`);
  });
}

function formatHotkey(raw: string): string {
  return raw.replace(/\+/g, " + ");
}

function render(snap: AppSnapshot): void {
  lastSnap = snap;
  const isError = snap.status === "camera_error";
  const isActive = snap.tracking_enabled && !isError;

  setSwitch(mainSwitch, isActive);
  heroEmblem.classList.toggle("active", isActive);
  heroEmblem.classList.toggle("error", isError);
  statusPill.classList.toggle("active", isActive);
  statusPill.classList.toggle("error", isError);
  statusText.textContent = STATUS_LABELS[snap.status] ?? snap.status;
  hotkeyLabel.textContent = formatHotkey(snap.active_hotkey);

  if (isError && snap.camera_error) {
    cameraErrorText.textContent = snap.camera_error;
    cameraErrorText.classList.remove("hidden");
  } else {
    cameraErrorText.classList.add("hidden");
  }

  document.querySelectorAll<HTMLButtonElement>(".prof-card").forEach((card) => {
    card.classList.toggle("active", card.dataset.profile === snap.profile);
  });

  setSwitch(swRightClick, snap.enable_right_click);
  setSwitch(swDwellClick, snap.dwell_click_enabled);
  setSwitch(swHud, snap.hud_enabled);

  if (cameraSelect.options.length > 0) {
    cameraSelect.value = String(snap.camera_index);
  }

  sensSlider.value = snap.cursor_sensitivity.toFixed(2);
  sensVal.textContent = `${snap.cursor_sensitivity.toFixed(2)}×`;
  trigSlider.value = snap.trigger_up.toFixed(2);
  trigVal.textContent = snap.trigger_up.toFixed(2);
}

async function persistGestureSettings(): Promise<void> {
  const snap = await invoke<AppSnapshot>("update_gesture_settings", {
    enableRightClick: swRightClick.getAttribute("aria-checked") === "true",
    dwellClickEnabled: swDwellClick.getAttribute("aria-checked") === "true",
    cursorSensitivity: Number(sensSlider.value),
    triggerUp: Number(trigSlider.value),
  });
  render(snap);
}

function scheduleSaveGestureSettings(): void {
  if (saveTimer !== null) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    saveTimer = null;
    void persistGestureSettings();
  }, 150);
}

async function loadCameras(): Promise<void> {
  const cams = await invoke<CameraDeviceInfo[]>("list_cameras");
  cameraSelect.innerHTML = "";
  if (cams.length === 0) {
    const opt = document.createElement("option");
    opt.value = "0";
    opt.textContent = "Tidak ada kamera terdeteksi";
    cameraSelect.appendChild(opt);
    camStatePill.textContent = "Kosong";
    return;
  }
  camStatePill.textContent = "Siap";
  for (const cam of cams) {
    const opt = document.createElement("option");
    opt.value = String(cam.index);
    opt.textContent = cam.name;
    cameraSelect.appendChild(opt);
  }
}

async function init(): Promise<void> {
  applyTheme(localStorage.getItem("doomscroll-theme") === "dark");

  document.querySelectorAll<HTMLButtonElement>(".pane-tab").forEach((tab) => {
    tab.addEventListener("click", () => {
      if (tab.dataset.pane) selectPane(tab.dataset.pane);
    });
  });

  themeBtn.addEventListener("click", () => {
    applyTheme(!document.body.classList.contains("theme-dark"));
  });

  mainSwitch.addEventListener("click", async () => {
    const snap = await invoke<AppSnapshot>("toggle_lock");
    render(snap);
  });

  document.querySelectorAll<HTMLButtonElement>(".prof-card").forEach((card) => {
    card.addEventListener("click", async () => {
      const profile = card.dataset.profile as AppProfile | undefined;
      if (!profile) return;
      const snap = await invoke<AppSnapshot>("set_profile", { profile });
      render(snap);
    });
  });

  swRightClick.addEventListener("click", () => {
    const next = swRightClick.getAttribute("aria-checked") !== "true";
    setSwitch(swRightClick, next);
    void persistGestureSettings();
  });

  swDwellClick.addEventListener("click", () => {
    const next = swDwellClick.getAttribute("aria-checked") !== "true";
    setSwitch(swDwellClick, next);
    void persistGestureSettings();
  });

  swHud.addEventListener("click", async () => {
    const next = swHud.getAttribute("aria-checked") !== "true";
    setSwitch(swHud, next);
    const snap = await invoke<AppSnapshot>("set_hud_enabled", { enabled: next });
    render(snap);
  });

  cameraSelect.addEventListener("change", async () => {
    const snap = await invoke<AppSnapshot>("set_camera_index", {
      index: Number(cameraSelect.value),
    });
    render(snap);
  });

  sensSlider.addEventListener("input", () => {
    sensVal.textContent = `${Number(sensSlider.value).toFixed(2)}×`;
    scheduleSaveGestureSettings();
  });

  trigSlider.addEventListener("input", () => {
    trigVal.textContent = Number(trigSlider.value).toFixed(2);
    scheduleSaveGestureSettings();
  });

  try {
    await loadCameras();
    const snap = await invoke<AppSnapshot>("get_app_snapshot");
    render(snap);
  } catch {
    statusText.textContent = "Kamera Bermasalah";
  }

  await listen<AppSnapshot>("app-state-changed", (event) => {
    if (!saveTimer || !lastSnap) {
      render(event.payload);
    }
  });
}

void init();

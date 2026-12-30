import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type SensorStatus = "idle" | "tracking" | "scrolling" | "locked" | "camera_error";
type AppProfile = "reading" | "short_video" | "youtube" | "media_player" | "presentation";

interface AppSnapshot {
  status: SensorStatus;
  tracking_enabled: boolean;
  profile: AppProfile;
  auto_profile: boolean;
  smart_cruise_enabled: boolean;
  smart_cruise_speed: number;
  hud_enabled: boolean;
  enable_right_click: boolean;
  dwell_click_enabled: boolean;
  invert_discrete_scroll: boolean;
  cursor_sensitivity: number;
  thumb_click_up: number;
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

interface PreviewFramePayload {
  imageDataUrl: string;
  landmarks: [number, number][] | null;
  status: SensorStatus;
}

const HAND_CONNECTIONS: [number, number][] = [
  [0, 1], [1, 2], [2, 3], [3, 4],
  [0, 5], [5, 6], [6, 7], [7, 8],
  [5, 9], [9, 10], [10, 11], [11, 12],
  [9, 13], [13, 14], [14, 15], [15, 16],
  [13, 17], [17, 18], [18, 19], [19, 20],
  [0, 17],
];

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

const swAutoProfile = el<HTMLButtonElement>("swAutoProfile");
const swSmartCruise = el<HTMLButtonElement>("swSmartCruise");
const swRightClick = el<HTMLButtonElement>("swRightClick");
const swDwellClick = el<HTMLButtonElement>("swDwellClick");
const swInvertScroll = el<HTMLButtonElement>("swInvertScroll");
const swPreview = el<HTMLButtonElement>("swPreview");
const swHud = el<HTMLButtonElement>("swHud");
const btnTestHud = el<HTMLButtonElement>("btnTestHud");

const cameraSelect = el<HTMLSelectElement>("cameraSelect");
const camStatePill = el<HTMLSpanElement>("camStatePill");
const previewStage = el<HTMLDivElement>("previewStage");
const previewImg = el<HTMLImageElement>("previewImg");
const previewOverlay = el<HTMLCanvasElement>("previewOverlay");
const previewEmpty = el<HTMLDivElement>("previewEmpty");
const previewCtx = previewOverlay.getContext("2d");

const sensSlider = el<HTMLInputElement>("sensSlider");
const sensVal = el<HTMLSpanElement>("sensVal");
const thumbSlider = el<HTMLInputElement>("thumbSlider");
const thumbVal = el<HTMLSpanElement>("thumbVal");
const cruiseSlider = el<HTMLInputElement>("cruiseSlider");
const cruiseVal = el<HTMLSpanElement>("cruiseVal");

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

function isSwitchOn(btn: HTMLButtonElement): boolean {
  return btn.getAttribute("aria-checked") === "true";
}

function stopPreview(): void {
  setSwitch(swPreview, false);
  previewStage.classList.add("hidden");
  previewImg.removeAttribute("src");
  previewEmpty.classList.remove("hidden");
  if (previewCtx) {
    previewCtx.clearRect(0, 0, previewOverlay.width, previewOverlay.height);
  }
  void invoke("set_preview_active", { active: false });
}

function selectPane(paneKey: string): void {
  if (paneKey !== "kamera" && isSwitchOn(swPreview)) {
    stopPreview();
  }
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

  setSwitch(swAutoProfile, snap.auto_profile);
  setSwitch(swSmartCruise, snap.smart_cruise_enabled);
  setSwitch(swRightClick, snap.enable_right_click);
  setSwitch(swDwellClick, snap.dwell_click_enabled);
  setSwitch(swInvertScroll, snap.invert_discrete_scroll);
  setSwitch(swHud, snap.hud_enabled);

  if (cameraSelect.options.length > 0) {
    cameraSelect.value = String(snap.camera_index);
  }

  sensSlider.value = snap.cursor_sensitivity.toFixed(2);
  sensVal.textContent = `${snap.cursor_sensitivity.toFixed(2)}×`;
  thumbSlider.value = snap.thumb_click_up.toFixed(2);
  thumbVal.textContent = snap.thumb_click_up.toFixed(2);
  cruiseSlider.value = snap.smart_cruise_speed.toFixed(1);
  cruiseVal.textContent = `${snap.smart_cruise_speed.toFixed(1)}×`;

  if (!isActive && isSwitchOn(swPreview)) {
    previewEmpty.textContent = "Aktifkan Kontrol Gestur untuk melihat pratinjau";
    previewEmpty.classList.remove("hidden");
  }
}

function drawPreviewLandmarks(landmarks: [number, number][] | null): void {
  if (!previewCtx) return;
  const w = previewOverlay.width;
  const h = previewOverlay.height;
  previewCtx.clearRect(0, 0, w, h);
  if (!landmarks || landmarks.length < 21) return;

  previewCtx.strokeStyle = "rgba(16, 185, 129, 0.88)";
  previewCtx.lineWidth = 2;
  for (const [a, b] of HAND_CONNECTIONS) {
    previewCtx.beginPath();
    previewCtx.moveTo(landmarks[a][0] * w, landmarks[a][1] * h);
    previewCtx.lineTo(landmarks[b][0] * w, landmarks[b][1] * h);
    previewCtx.stroke();
  }

  for (let i = 0; i < 21; i++) {
    const isTip = i === 4 || i === 8 || i === 12 || i === 16 || i === 20;
    previewCtx.beginPath();
    previewCtx.arc(landmarks[i][0] * w, landmarks[i][1] * h, isTip ? 3.5 : 2, 0, Math.PI * 2);
    previewCtx.fillStyle = isTip ? "#fafafa" : "#a1a1aa";
    previewCtx.fill();
  }
}

async function persistGestureSettings(): Promise<void> {
  const snap = await invoke<AppSnapshot>("update_gesture_settings", {
    enableRightClick: isSwitchOn(swRightClick),
    dwellClickEnabled: isSwitchOn(swDwellClick),
    invertDiscreteScroll: isSwitchOn(swInvertScroll),
    cursorSensitivity: Number(sensSlider.value),
    thumbClickUp: Number(thumbSlider.value),
    smartCruiseSpeed: Number(cruiseSlider.value),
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

  swAutoProfile.addEventListener("click", async () => {
    const next = !isSwitchOn(swAutoProfile);
    setSwitch(swAutoProfile, next);
    const snap = await invoke<AppSnapshot>("set_auto_profile", { enabled: next });
    render(snap);
  });

  swSmartCruise.addEventListener("click", async () => {
    const next = !isSwitchOn(swSmartCruise);
    setSwitch(swSmartCruise, next);
    const snap = await invoke<AppSnapshot>("set_smart_cruise", { enabled: next });
    render(snap);
  });

  swRightClick.addEventListener("click", () => {
    setSwitch(swRightClick, !isSwitchOn(swRightClick));
    void persistGestureSettings();
  });

  swDwellClick.addEventListener("click", () => {
    setSwitch(swDwellClick, !isSwitchOn(swDwellClick));
    void persistGestureSettings();
  });

  swInvertScroll.addEventListener("click", () => {
    setSwitch(swInvertScroll, !isSwitchOn(swInvertScroll));
    void persistGestureSettings();
  });

  swPreview.addEventListener("click", async () => {
    const next = !isSwitchOn(swPreview);
    if (!next) {
      stopPreview();
      return;
    }
    setSwitch(swPreview, true);
    previewStage.classList.remove("hidden");
    previewEmpty.textContent = lastSnap?.tracking_enabled
      ? "Memuat pratinjau kamera"
      : "Aktifkan Kontrol Gestur untuk melihat pratinjau";
    previewEmpty.classList.remove("hidden");
    await invoke("set_preview_active", { active: true });
  });

  swHud.addEventListener("click", async () => {
    const next = !isSwitchOn(swHud);
    setSwitch(swHud, next);
    const snap = await invoke<AppSnapshot>("set_hud_enabled", { enabled: next });
    render(snap);
  });

  btnTestHud.addEventListener("click", () => {
    void invoke("test_hud_notification");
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

  thumbSlider.addEventListener("input", () => {
    thumbVal.textContent = Number(thumbSlider.value).toFixed(2);
    scheduleSaveGestureSettings();
  });

  cruiseSlider.addEventListener("input", () => {
    cruiseVal.textContent = `${Number(cruiseSlider.value).toFixed(1)}×`;
    scheduleSaveGestureSettings();
  });

  window.addEventListener("beforeunload", () => {
    void invoke("set_preview_active", { active: false });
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

  await listen<PreviewFramePayload>("camera-preview-frame", (event) => {
    if (!isSwitchOn(swPreview)) return;
    previewImg.src = event.payload.imageDataUrl;
    previewEmpty.classList.add("hidden");
    drawPreviewLandmarks(event.payload.landmarks);
  });
}

void init();

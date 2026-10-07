import type { UpdateInfo } from "../components/UpdateModal";

// Electron preload'unun açtığı masaüstü köprüsü; tarayıcıda/taşınabilir sürümde yoktur.
export type TracerDesktop = {
  isDesktop: true;
  info: () => Promise<{ version: string; dataDir: string; installed: boolean }>;
  checkForUpdates: () => Promise<UpdateInfo>;
  applyUpdate: () => Promise<{ ok: boolean; error?: string }>;
  quit: () => Promise<void>;
  onUpdateProgress: (callback: (percent: number) => void) => () => void;
};

export function desktopBridge(): TracerDesktop | null {
  if (typeof window === "undefined") return null;
  const bridge = (window as unknown as { tracerDesktop?: TracerDesktop }).tracerDesktop;
  return bridge?.isDesktop ? bridge : null;
}

// Arayüze yalnız masaüstü işlevlerinin küçük, tipli bir yüzeyi açılır.
"use strict";

const { contextBridge, ipcRenderer } = require("electron");

if (location.origin === "http://127.0.0.1:43118") {
  contextBridge.exposeInMainWorld("tracerDesktop", {
    isDesktop: true,
    info: () => ipcRenderer.invoke("tracer:info"),
    checkForUpdates: () => ipcRenderer.invoke("tracer:update-check"),
    applyUpdate: () => ipcRenderer.invoke("tracer:update-apply"),
    quit: () => ipcRenderer.invoke("tracer:quit"),
    onUpdateProgress: (callback) => {
      const listener = (_event, percent) => callback(Number(percent) || 0);
      ipcRenderer.on("tracer:update-progress", listener);
      return () => ipcRenderer.removeListener("tracer:update-progress", listener);
    },
  });
}

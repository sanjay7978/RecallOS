import { browser } from "wxt/browser";
import { releaseHistory } from "../lib/export";

const historyPermission: Parameters<typeof browser.permissions.request>[0] = { permissions: ["history"] };
const release = () => releaseHistory({
  contains: () => browser.permissions.contains(historyPermission),
  remove: () => browser.permissions.remove(historyPermission),
});

export default defineBackground(() => {
  let owner: ReturnType<typeof browser.runtime.connect> | undefined;
  let capturing = false;
  let cleanup: Promise<void> = Promise.resolve();

  function scheduleCleanup() {
    cleanup = cleanup.catch(() => {}).then(release);
    return cleanup;
  }

  function cleanIfIdle() {
    if (!capturing) void scheduleCleanup().catch(() => {});
  }

  browser.action.onClicked.addListener(tab => {
    if (tab.incognito !== false || browser.extension.inIncognitoContext !== false) return;
    void browser.tabs.create({ url: browser.runtime.getURL("/export.html") }).catch(() => {});
  });

  browser.runtime.onStartup.addListener(cleanIfIdle);
  browser.runtime.onInstalled.addListener(cleanIfIdle);
  browser.permissions.onAdded.addListener(added => {
    if (added.permissions?.includes("history")) cleanIfIdle();
  });

  browser.runtime.onConnect.addListener(port => {
    if (port.name !== "recallos-export" || port.sender?.url !== browser.runtime.getURL("/export.html")
      || port.sender.tab?.incognito !== false || owner) {
      port.postMessage("blocked");
      port.disconnect();
      return;
    }
    owner = port;
    // Messages also keep the worker alive while the exporter tab owns the lease.
    port.onMessage.addListener(message => {
      if (owner !== port) return;
      if (message === "capture-start") capturing = true;
      if (message === "capture-end") {
        capturing = false;
        cleanIfIdle();
      }
    });
    port.onDisconnect.addListener(() => {
      if (owner !== port) return;
      owner = undefined;
      capturing = false;
      cleanIfIdle();
    });
    void scheduleCleanup().then(() => {
      if (owner === port) port.postMessage("ready");
    }, () => {
      if (owner === port) port.postMessage("blocked");
    });
  });
});

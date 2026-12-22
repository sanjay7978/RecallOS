import { browser } from "wxt/browser";
import { makeScope, MAX_FILE_BYTES, prepareExport, type HistoryExport, type Permission } from "../../lib/export";
import { canExport } from "../../lib/policy";
import "./style.css";

function element<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error("Missing exporter control");
  return node as T;
}

const status = element("status");
const inputs = element<HTMLFieldSetElement>("inputs");
const cancel = element<HTMLButtonElement>("cancel");
const preview = element("preview");
const visits = element("visits");
const previous = element<HTMLButtonElement>("previous");
const next = element<HTMLButtonElement>("next");
const historyPermission: Parameters<typeof browser.permissions.request>[0] = { permissions: ["history"] };
const permission: Permission = {
  request: () => browser.permissions.request(historyPermission),
  contains: () => browser.permissions.contains(historyPermission),
  remove: () => browser.permissions.remove(historyPermission),
};

let namespace: string | undefined;
let payload: HistoryExport | undefined;
let active: AbortController | undefined;
let exportPort: ReturnType<typeof browser.runtime.connect> | undefined;
let canceled = false;
let ready = false;
let page = 0;
const pageSize = 25;

function discard() {
  payload = undefined;
  preview.hidden = true;
  visits.replaceChildren();
  element("review-scope").replaceChildren();
  inputs.disabled = !ready || !!active;
}

function render() {
  if (!payload) return;
  const { coverage } = payload;
  const localTime = new Intl.DateTimeFormat(undefined, {
    year: "numeric", month: "short", day: "numeric", hour: "numeric", minute: "numeric", timeZoneName: "short",
  });
  const start = localTime.format(payload.startsAtMs);
  const end = localTime.format(payload.endsAtMs);
  element("review-scope").textContent = `${start} to ${end} (end excluded) · ${payload.allowedHosts.join(", ")}`;
  element("coverage").textContent = coverage === "partial"
    ? `${payload.visits.length} visits. Partial coverage. Chrome may have omitted visits or a limit was reached. Try a smaller window for a more complete export.`
    : `${payload.visits.length} eligible visits returned by Chrome for the selected window and hosts.`;
  visits.replaceChildren();
  visits.setAttribute("start", String(page * pageSize + 1));
  for (const visit of payload.visits.slice(page * pageSize, (page + 1) * pageSize)) {
    const row = document.createElement("li");
    row.textContent = [visit.title, visit.safeUrl, new Date(visit.visitedAtMs).toLocaleString()]
      .filter(Boolean).join(" · ");
    visits.append(row);
  }
  const totalPages = Math.ceil(payload.visits.length / pageSize);
  element("pagination").hidden = totalPages < 2;
  element("page").textContent = `Page ${page + 1} of ${totalPages}`;
  previous.disabled = page === 0;
  next.disabled = page + 1 >= totalPages;
  preview.hidden = false;
}

previous.addEventListener("click", () => { if (page > 0) { page -= 1; render(); } });
next.addEventListener("click", () => {
  if (payload && (page + 1) * pageSize < payload.visits.length) { page += 1; render(); }
});
element("discard").addEventListener("click", () => { discard(); status.textContent = "Preview discarded."; });
cancel.addEventListener("click", () => {
  canceled = true;
  active?.abort();
  endCapture();
});

function endCapture() {
  try {
    exportPort?.postMessage("capture-end");
  } catch {
    // A disconnected port is cleaned up by the worker.
  }
}

element("save").addEventListener("click", () => {
  if (!payload || !ready) return;
  const blob = new Blob([JSON.stringify(payload)], { type: "application/json" });
  if (blob.size > MAX_FILE_BYTES) {
    discard();
    status.textContent = "The export exceeds 5 MiB. Try a narrower window.";
    return;
  }
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = "recallos-history.json";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 30_000);
  discard();
  status.textContent = "Download requested. Import the file in RecallOS.";
});

browser.permissions.onRemoved.addListener(event => {
  if (event.permissions?.includes("history")) active?.abort();
});

element<HTMLFormElement>("scope").addEventListener("submit", async event => {
  event.preventDefault();
  if (!ready || !namespace || !exportPort || active || payload) return;
  let scope;
  try {
    scope = makeScope(element<HTMLInputElement>("from").value, element<HTMLInputElement>("through").value,
      element<HTMLTextAreaElement>("hosts").value, element<HTMLInputElement>("titles").checked);
  } catch {
    status.textContent = "Enter a valid range of up to seven days and up to 64 exact public hosts.";
    return;
  }

  active = new AbortController();
  canceled = false;
  inputs.disabled = true;
  cancel.hidden = false;
  status.textContent = "Preparing a local preview…";
  try {
    exportPort.postMessage("capture-start");
    const result = await prepareExport(permission, {
      search: query => browser.history.search(query),
      getVisits: query => browser.history.getVisits(query),
    }, scope, namespace, active);
    if (canceled || !ready) {
      status.textContent = "Preparation canceled.";
    } else if (!result.visits.length) {
      status.textContent = result.coverage === "partial"
        ? "No eligible visits were found in the partial results. Try a narrower window."
        : "No eligible visits were found. Check the time range and host names.";
    } else {
      payload = result;
      page = 0;
      render();
      status.textContent = "History permission released. Review the visits before downloading.";
    }
  } catch (error) {
    switch (error instanceof Error ? error.message : "") {
      case "denied":
        status.textContent = "History permission was denied. No history was exported.";
        break;
      case "permissionCleanup":
        ready = false;
        status.textContent = "Chrome did not release the history permission. Close this tab and reopen the exporter to retry cleanup.";
        break;
      case "conflict":
        status.textContent = "Chrome returned conflicting visits. No history was exported.";
        break;
      default:
        status.textContent = canceled ? "Preparation canceled." : "Preparation was interrupted. No history was exported.";
    }
  } finally {
    endCapture();
    active = undefined;
    inputs.disabled = !ready || !!payload;
    cancel.hidden = true;
  }
});

async function init() {
  const window = await browser.windows.getCurrent();
  if (!canExport(browser.extension.inIncognitoContext, window.incognito)) {
    status.textContent = "The exporter requires a regular Chrome window.";
    return;
  }
  const port = browser.runtime.connect({ name: "recallos-export" });
  exportPort = port;
  const heartbeat = setInterval(() => port.postMessage("alive"), 10_000);
  let connected = true;
  port.onDisconnect.addListener(() => {
    connected = false;
    exportPort = undefined;
    ready = false;
    canceled = true;
    active?.abort();
    clearInterval(heartbeat);
    discard();
    status.textContent = "The exporter closed its connection. Close other exporter tabs and reload this page.";
  });
  port.onMessage.addListener(async message => {
    if (message === "blocked") {
      status.textContent = "Close other exporter tabs and reload to finish releasing history access.";
      return;
    }
    if (message !== "ready") return;
    try {
      const current = (await browser.storage.local.get("sourceNamespace")).sourceNamespace;
      namespace = typeof current === "string" && /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(current)
        ? current : crypto.randomUUID();
      if (namespace !== current) await browser.storage.local.set({ sourceNamespace: namespace });
      if (!connected) return;
      ready = true;
      inputs.disabled = false;
      status.textContent = "Choose the history you want to review.";
    } catch {
      status.textContent = "The local exporter could not start.";
    }
  });
}

void init().catch(() => { status.textContent = "The local exporter could not start."; });

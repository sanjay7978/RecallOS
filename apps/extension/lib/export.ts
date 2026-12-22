import { sanitizeTitle, sanitizeUrl, validHost } from "./policy.ts";

export const MAX_CANDIDATES = 1000;
export const MAX_VISITS = 5000;
export const MAX_FILE_BYTES = 5 * 1024 * 1024;
const MAX_VISITS_PER_URL = 10_000;
const WEEK_MS = 7 * 24 * 60 * 60 * 1000;
const MAX_TIMESTAMP_MS = 253_402_300_799_999;

export type Scope = {
  startsAtMs: number;
  endsAtMs: number;
  allowedHosts: string[];
  includeTitles: boolean;
};

export type ExportVisit = { visitKey: string; visitedAtMs: number; safeUrl: string; title?: string };

export type HistoryExport = {
  format: "recallos.chrome-history";
  version: 1;
  scope: "regular-local";
  sourceNamespace: string;
  startsAtMs: number;
  endsAtMs: number;
  coverage: "complete" | "partial";
  allowedHosts: string[];
  visits: ExportVisit[];
};

type HistoryItem = { url?: string; title?: string };
type Visit = { visitId?: string; visitTime?: number; isLocal?: boolean };
export type HistoryReader = {
  search(query: { text: string; startTime: number; endTime: number; maxResults: number }): Promise<HistoryItem[]>;
  getVisits(query: { url: string }): Promise<Visit[]>;
};
export type Permission = {
  request(): Promise<boolean>;
  contains(): Promise<boolean>;
  remove(): Promise<boolean>;
};

export function makeScope(from: string, through: string, hosts: string, includeTitles: boolean): Scope {
  if (!from || !through) throw new Error("scope");
  const startsAtMs = new Date(from).getTime();
  const endsAtMs = new Date(through).getTime();
  const allowedHosts = [...new Set(hosts.split(/[\s,]+/).filter(Boolean).map(host => host.toLowerCase()))];
  if (!Number.isSafeInteger(startsAtMs) || !Number.isSafeInteger(endsAtMs)
    || startsAtMs < 0 || endsAtMs > MAX_TIMESTAMP_MS || endsAtMs <= startsAtMs
    || endsAtMs - startsAtMs > WEEK_MS || !allowedHosts.length || allowedHosts.length > 64
    || !allowedHosts.every(validHost)) throw new Error("scope");
  return { startsAtMs, endsAtMs, allowedHosts, includeTitles };
}

export async function releaseHistory(permission: Pick<Permission, "remove" | "contains">) {
  try {
    if (await permission.contains()) await permission.remove();
    if (!await permission.contains()) return;
  } catch {
    // API errors are surfaced without including browser-provided text.
  }
  throw new Error("permissionCleanup");
}

function interruptible<T>(work: Promise<T>, signal: AbortSignal): Promise<T> {
  return new Promise((resolve, reject) => {
    const interrupt = () => reject(new Error("interrupted"));
    signal.addEventListener("abort", interrupt, { once: true });
    if (signal.aborted) interrupt();
    void work.then(resolve, reject).finally(() => signal.removeEventListener("abort", interrupt));
  });
}

export async function collectHistory(
  reader: HistoryReader, scope: Scope, sourceNamespace: string, signal: AbortSignal,
): Promise<HistoryExport> {
  if (signal.aborted) throw new Error("interrupted");
  const { startsAtMs, endsAtMs, allowedHosts, includeTitles } = scope;
  const allowed = new Set(allowedHosts);
  const candidates = await interruptible(reader.search({
    text: "", startTime: Math.max(0, startsAtMs - 1), endTime: endsAtMs, maxResults: MAX_CANDIDATES,
  }), signal);
  let partial = candidates.length >= MAX_CANDIDATES;
  const visitedUrls = new Set<string>();
  const records = new Map<string, ExportVisit>();
  let bytes = 0;

  scan:
  for (const candidate of candidates.slice(0, MAX_CANDIDATES)) {
    if (signal.aborted) throw new Error("interrupted");
    const safeUrl = sanitizeUrl(candidate.url, allowed);
    if (!safeUrl || !candidate.url || visitedUrls.has(candidate.url)) continue;
    visitedUrls.add(candidate.url);
    const title = includeTitles ? sanitizeTitle(candidate.title) : undefined;
    const visits = await interruptible(reader.getVisits({ url: candidate.url }), signal);
    if (visits.length > MAX_VISITS_PER_URL) partial = true;
    for (const visit of visits.slice(0, MAX_VISITS_PER_URL)) {
      const { visitId, visitTime, isLocal } = visit;
      if (isLocal === false) continue;
      if (visitTime === undefined || !Number.isSafeInteger(visitTime)) { partial = true; continue; }
      if (visitTime < startsAtMs || visitTime >= endsAtMs) continue;
      if (isLocal !== true || !visitId || !/^\d{1,20}$/.test(visitId)) { partial = true; continue; }
      const previous = records.get(visitId);
      if (previous) {
        if (previous.visitedAtMs !== visitTime || previous.safeUrl !== safeUrl) throw new Error("conflict");
        continue;
      }
      const record = { visitKey: visitId, visitedAtMs: visitTime, safeUrl, title };
      bytes += new TextEncoder().encode(JSON.stringify(record)).length + 1;
      // Leave room for the envelope, including up to 64 full-length hostnames.
      if (records.size === MAX_VISITS || bytes > MAX_FILE_BYTES - 20_000) {
        partial = true;
        break scan;
      }
      records.set(visitId, record);
    }
  }
  if (signal.aborted) throw new Error("interrupted");
  return {
    format: "recallos.chrome-history", version: 1, scope: "regular-local",
    sourceNamespace, startsAtMs, endsAtMs, allowedHosts,
    coverage: partial ? "partial" : "complete",
    visits: [...records.values()].sort((a, b) => a.visitedAtMs - b.visitedAtMs),
  };
}

export async function prepareExport(
  permission: Permission, reader: HistoryReader, scope: Scope, sourceNamespace: string, controller: AbortController,
): Promise<HistoryExport> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    // Do not await anything before this call. Chrome requires an active user gesture.
    if (!await permission.request()) throw new Error("denied");
    timer = setTimeout(() => controller.abort(), 15_000);
    if (!await interruptible(permission.contains(), controller.signal)) throw new Error("interrupted");
    const result = await collectHistory(reader, scope, sourceNamespace, controller.signal);
    if (!await interruptible(permission.contains(), controller.signal) || controller.signal.aborted) {
      throw new Error("interrupted");
    }
    return result;
  } finally {
    clearTimeout(timer);
    await releaseHistory(permission);
  }
}

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { collectHistory, makeScope, MAX_CANDIDATES, MAX_FILE_BYTES, MAX_VISITS, prepareExport, releaseHistory, type HistoryReader } from "../lib/export.ts";
import { canExport, sanitizeTitle, sanitizeUrl } from "../lib/policy.ts";

const fixture = JSON.parse(readFileSync(new URL("../../../contracts/fixtures/chrome-history-v1.json", import.meta.url), "utf8"));
const url = fixture.visits[0].safeUrl as string;
const scope = {
  startsAtMs: fixture.startsAtMs as number,
  endsAtMs: fixture.endsAtMs as number,
  allowedHosts: ["example.com"],
  includeTitles: true,
};
const source = fixture.sourceNamespace as string;
const visit = (id: number, time = scope.startsAtMs, isLocal = true) =>
  ({ visitId: String(id), visitTime: time, isLocal });
const reader = (visits: Awaited<ReturnType<HistoryReader["getVisits"]>>): HistoryReader => ({
  search: async () => [{ url }],
  getVisits: async () => visits,
});

function permissions(granted = true, releaseSucceeds = true) {
  let hasAccess = false;
  let events: string[] = [];
  return {
    request: async () => {
      events.push("requested");
      return hasAccess = granted;
    },
    contains: async () => hasAccess,
    remove: async () => {
      events.push("removed");
      if (releaseSucceeds) hasAccess = false;
      return releaseSucceeds;
    },
    events,
  };
}

test("requires a known regular context and explicit ranges and hosts", () => {
  assert.equal(canExport(false, false), true);
  for (const value of [true, null, undefined]) {
    assert.equal(canExport(false, value), false);
    assert.equal(canExport(value, false), false);
  }
  const from = "2026-06-01T10:00";
  const until = "2026-06-01T11:00";
  assert.deepEqual(makeScope(from, until, "EXAMPLE.COM, example.com docs.example.com", false).allowedHosts,
    ["example.com", "docs.example.com"]);
  for (const hosts of ["", "*.example.com", "example.com/path", "127.0.0.1", "localhost", "router.local", "mail.example.com"]) {
    assert.throws(() => makeScope(from, until, hosts, false), /scope/);
  }
  assert.throws(() => makeScope("", until, "example.com", false), /scope/);
  assert.throws(() => makeScope(from, from, "example.com", false), /scope/);
  assert.throws(() => makeScope(from, "2026-06-09T10:00", "example.com", false), /scope/);
});

test("drops queries and fragments and rejects unapproved hosts, hidden routes and token-like values", () => {
  const allowed = new Set(["example.com"]);
  assert.equal(sanitizeUrl(url + "?dummy=private#local", allowed), url);
  for (const candidate of [
    "https://docs.example.com/guide", "http://example.com/guide", "https://foo@example.com/",
    "https://example.com:443/", "https://example.com:8080/", "https://example.com/%2fguide",
    "https://example.com/a/../guide", "https://example.com//guide", "https://example.com/account/bill",
    "https://example.com/a/123e4567-e89b-12d3-a456-426614174000", "https://example.com/a/ghp_dummy",
    "https://example.com/a\\guide", "https://example.com/a/0123456789abcdef",
  ]) assert.equal(sanitizeUrl(candidate, allowed), undefined, candidate);

  for (const title of ["<script>", "someone@example.com", "Read Bearer dummy", "hello\u202e", "ghp_dummy", "日".repeat(180)]) {
    assert.equal(sanitizeTitle(title), undefined);
  }
  assert.equal(sanitizeTitle("  Synthetic café guide  "), "Synthetic café guide");
});

test("reproduces the desktop fixture from synthetic history and filters synced, unknown and outside visits", async () => {
  const first = url + "?dummy=one";
  const second = url + "#dummy-two";
  const searched: unknown[] = [];
  const seen: string[] = [];
  const api: HistoryReader = {
    search: async query => {
      searched.push(query);
      return [{ url: first, title: fixture.visits[0].title }, { url: second },
        { url: first }, { url: "https://forum.example.com/guide" }, { url: "https://example.com/login" }];
    },
    getVisits: async ({ url: candidate }) => {
      seen.push(candidate);
      return candidate === first ? [
        visit(101, fixture.visits[0].visitedAtMs), visit(103, scope.endsAtMs),
        visit(104, scope.startsAtMs - 1), visit(105, scope.startsAtMs, false),
        { visitId: "106", visitTime: scope.startsAtMs },
        { visitId: "107", isLocal: true },
      ] : [visit(102, fixture.visits[1].visitedAtMs), visit(101, fixture.visits[0].visitedAtMs)];
    },
  };
  const result = await collectHistory(api, scope, source, new AbortController().signal);
  assert.deepEqual(JSON.parse(JSON.stringify(result)), fixture);
  assert.deepEqual(seen, [first, second]);
  assert.deepEqual(searched, [{ text: "", startTime: scope.startsAtMs - 1, endTime: scope.endsAtMs, maxResults: MAX_CANDIDATES }]);
});

test("starts permission request synchronously and reaches no history on denial", async () => {
  const permission = permissions(false);
  const api = { ...reader([]), search: async () => { throw new Error("read after denial"); } };
  const pending = prepareExport(permission, api, scope, source, new AbortController());
  assert.deepEqual(permission.events, ["requested"]);
  await assert.rejects(pending, /denied/);
  assert.equal(await permission.contains(), false);
});

test("successful and interrupted previews release history permission", async () => {
  const permission = permissions();
  const result = await prepareExport(permission, reader([visit(1)]), scope, source, new AbortController());
  assert.deepEqual(result.visits.map(item => item.visitKey), ["1"]);
  assert.deepEqual(permission.events, ["requested", "removed"]);
  assert.equal(await permission.contains(), false);

  const interrupted = permissions();
  const controller = new AbortController();
  const api = {
    ...reader([]),
    getVisits: async () => {
      controller.abort();
      return [visit(2)];
    },
  };
  await assert.rejects(prepareExport(interrupted, api, scope, source, controller), /interrupted/);
  assert.equal(await interrupted.contains(), false);
  assert.deepEqual(interrupted.events, ["requested", "removed"]);
});

test("revoked permission and failed cleanup never yield a preview", async () => {
  const revoked = permissions();
  await assert.rejects(prepareExport(revoked, {
    ...reader([]),
    getVisits: async () => { await revoked.remove(); return [visit(1)]; },
  }, scope, source, new AbortController()), /interrupted/);
  const stuck = permissions(true, false);
  await assert.rejects(prepareExport(stuck, reader([visit(1)]), scope, source, new AbortController()), /permissionCleanup/);
  const stale = permissions();
  await stale.request();
  await releaseHistory(stale);
  assert.equal(await stale.contains(), false);
});

test("bounds candidates, per-URL visits, total visits and serialized size", async () => {
  const signal = new AbortController().signal;
  const cappedCandidates = await collectHistory({
    ...reader([visit(1)]), search: async () => Array.from({ length: MAX_CANDIDATES + 1 }, () => ({ url })),
  }, scope, source, signal);
  assert.equal(cappedCandidates.visits.length, 1);
  assert.equal(cappedCandidates.coverage, "partial");

  const oversized = await collectHistory(reader(Array.from({ length: 10_001 }, (_, index) => visit(index + 1))),
    scope, source, signal);
  assert.equal(oversized.visits.length, MAX_VISITS);
  assert.equal(oversized.coverage, "partial");

  const longUrl = "https://example.com/" + Array.from({ length: 12 }, () => "technical-documentation-reference/v".replace("/","-")).join("/");
  const long = await collectHistory({
    ...reader(Array.from({ length: MAX_VISITS + 1 }, (_, index) => visit(index + 1))),
    search: async () => [{ url: longUrl, title: "\\".repeat(500) }],
  }, scope, source, signal);
  assert.ok(long.visits.length > 0 && long.visits.length < MAX_VISITS);
  assert.equal(long.coverage, "partial");
  assert.ok(Buffer.byteLength(JSON.stringify(long)) <= MAX_FILE_BYTES);
});

test("keeps separate revisits but rejects a conflicting visit ID", async () => {
  const permission = permissions();
  await assert.rejects(prepareExport(permission, reader([visit(1), visit(1, scope.startsAtMs + 1)]),
    scope, source, new AbortController()), /conflict/);
  assert.equal(await permission.contains(), false);
});

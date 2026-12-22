import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

type Visit = {
  visitedAtMs: number;
  safeUrl: string;
  title: string | null;
  alreadyImported: boolean;
};

type Preview = {
  token: string;
  sourceNamespace: string;
  startsAtMs: number;
  endsAtMs: number;
  coverage: "complete" | "partial";
  allowedHosts: string[];
  visits: Visit[];
  repeatedInFile: number;
  newVisits: number;
  alreadyImported: number;
  expiresInSeconds: number;
};

type ImportResult = { inserted: number; alreadyImported: number };

const pageSize = 25;
const importErrors: ReadonlyMap<string, string> = new Map([
  ["cannotRead", "The selected file could not be read. Choose a regular local JSON file."],
  ["fileTooLarge", "This export exceeds the 5 MiB limit."],
  ["invalidExport", "This file does not match the RecallOS history export format or limits."],
  ["unsafeRecord", "The export contains a host, URL, or title outside the allowed scope."],
  ["conflictingVisit", "The export has a visit key with conflicting times or URLs."],
  ["stalePreview", "This preview expired or the library changed. Choose the file again."],
  ["consentRequired", "Confirm that you authorized the listed history and hosts."],
  ["libraryUnavailable", "RecallOS could not access the local library. The import did not finish."],
]);

function displayError(error: unknown) {
  return typeof error === "string"
    ? (importErrors.get(error) ?? "The import could not be completed.")
    : "The import could not be completed.";
}

export function ImportHistory({ onImport }: { onImport: () => void }) {
  const [preview, setPreview] = useState<Preview | null>(null);
  const [busy, setBusy] = useState(false);
  const [authorized, setAuthorized] = useState(false);
  const [page, setPage] = useState(0);
  const [status, setStatus] = useState("");

  useEffect(() => {
    if (!preview || busy) return;
    const timer = window.setTimeout(() => {
      void invoke("cancel_import", { token: preview.token }).catch(() => {});
      setPreview(null);
      setAuthorized(false);
      setStatus("This preview expired. Choose the export again.");
    }, preview.expiresInSeconds * 1_000);
    return () => window.clearTimeout(timer);
  }, [preview, busy]);

  async function chooseFile() {
    setBusy(true);
    setStatus("");
    setAuthorized(false);
    setPage(0);
    try {
      const selected = await invoke<Preview | null>("preview_import");
      setPreview(selected);
      if (!selected) setStatus("File selection canceled.");
    } catch (error) {
      setStatus(displayError(error));
    } finally {
      setBusy(false);
    }
  }

  async function finishPreview(action: "confirm_import" | "cancel_import") {
    if (!preview) return;
    setBusy(true);
    setStatus("");
    try {
      if (action === "confirm_import") {
        const result = await invoke<ImportResult>(action, { token: preview.token, authorized });
        onImport();
        setStatus(`Imported ${result.inserted} new visits. ${result.alreadyImported} already in the library.`);
      } else {
        await invoke(action, { token: preview.token });
        setStatus("Preview discarded.");
      }
    } catch (error) {
      setStatus(displayError(error));
    } finally {
      setPreview(null);
      setBusy(false);
    }
  }

  const pages = preview ? Math.ceil(preview.visits.length / pageSize) : 0;

  return (
    <section aria-labelledby="import-heading">
      <h2 id="import-heading">Import Chrome history</h2>
      <p role="status">{status}</p>
      {!preview ? (
        <>
          <p>Choose a RecallOS history export to review before saving it to this Mac.</p>
          <button type="button" disabled={busy} onClick={() => void chooseFile()}>
            Choose history export…
          </button>
        </>
      ) : (
        <>
          <dl>
            <dt>Source</dt>
            <dd>Chrome export · {preview.sourceNamespace}</dd>
            <dt>Window</dt>
            <dd>{new Date(preview.startsAtMs).toISOString()} to {new Date(preview.endsAtMs).toISOString()} (end excluded)</dd>
            <dt>Hosts</dt>
            <dd>{preview.allowedHosts.join(", ")}</dd>
            <dt>Records</dt>
            <dd>
              {preview.newVisits} new · {preview.alreadyImported} already imported · {preview.repeatedInFile} repeated in file
            </dd>
          </dl>
          <p>{preview.coverage === "partial"
            ? "The export reports partial coverage. Some visits may be missing."
            : "The export reports complete coverage for its selected range and hosts."}</p>
          <ul className="visit-preview">
            {preview.visits.slice(page * pageSize, (page + 1) * pageSize).map((visit, index) => (
              <li key={page * pageSize + index}>
                <strong>{visit.title ?? visit.safeUrl}</strong>
                {visit.title && <span>{visit.safeUrl}</span>}
                <span>
                  {new Date(visit.visitedAtMs).toLocaleString()} · {visit.alreadyImported ? "Already imported" : "New"}
                </span>
              </li>
            ))}
          </ul>
          {pages > 1 && (
            <div className="import-actions">
              <button type="button" onClick={() => setPage(page - 1)} disabled={page === 0}>Previous</button>
              <span>Page {page + 1} of {pages}</span>
              <button type="button" onClick={() => setPage(page + 1)} disabled={page + 1 === pages}>Next</button>
            </div>
          )}
          <p>
            An export file cannot prove its origin. Only confirm an export you authorized.
            Visits stay on this Mac until you delete them. Your export stays outside RecallOS. This preview expires in {preview.expiresInSeconds / 60} minutes.
          </p>
          <label>
            <input type="checkbox" checked={authorized} disabled={busy} onChange={(event) => setAuthorized(event.target.checked)} />
            I reviewed and authorize this source and the listed hosts.
          </label>
          <div className="import-actions">
            <button type="button" disabled={busy} onClick={() => void finishPreview("cancel_import")}>Cancel</button>
            <button type="button" disabled={busy || !authorized} onClick={() => void finishPreview("confirm_import")}>
              Import {preview.newVisits} new visits
            </button>
          </div>
        </>
      )}
    </section>
  );
}

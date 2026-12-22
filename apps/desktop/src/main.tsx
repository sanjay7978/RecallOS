import { Sessions } from "./sessions";
import { Library } from "./library";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { ImportHistory } from "./import-history";
import "./style.css";

function App() {
  const [showSessions, setShowSessions] = useState(false);
  const [anchor, setAnchor] = useState<number>();
  const [deletions, setDeletions] = useState(0);
  const [revision, setRevision] = useState(0);
  const [storage, setStorage] = useState("Checking SQLite…");
  const [permissions, setPermissions] = useState("Checking desktop permissions…");

  useEffect(() => {
    void invoke<string>("probe_storage").then(
      (version) => setStorage(`SQLite ${version} matched the local FTS5 test record.`),
      () => setStorage("The SQLite FTS5 check failed. Restart RecallOS to retry."),
    );

    // Version is a harmless core operation outside the main window's allowlist.
    void invoke("plugin:app|version").then(
      () => setPermissions("Desktop permissions check failed. A restricted command ran."),
      (error: unknown) => {
        const denied = /not allowed/i.test(String(error));
        setPermissions(
          denied
            ? "Restricted desktop command blocked."
            : "Could not verify desktop permissions.",
        );
      },
    );
  }, []);

  return (
    <main>
      <h1>RecallOS</h1>
      <nav aria-label="RecallOS views" className="import-actions">
        <button type="button" aria-pressed={!showSessions} onClick={() => setShowSessions(false)}>Library</button>
        <button type="button" aria-pressed={showSessions} onClick={() => {
          setAnchor(undefined);
          setShowSessions(true);
        }}>Sessions</button>
      </nav>
      <div hidden={showSessions}>
        <Library key={revision} onDelete={() => setDeletions(value => value + 1)}
          onSession={visit => {
            setAnchor(visit);
            setShowSessions(true);
          }} />
      </div>
      {showSessions && <Sessions key={`${revision}-${deletions}`} anchor={anchor} select={setAnchor} />}
      <ImportHistory key={`import-${deletions}`} onImport={() => setRevision(value => value + 1)} />
      <details>
        <summary>Diagnostics</summary>
        <ul aria-live="polite">
          <li>{storage}</li>
          <li>{permissions}</li>
        </ul>
      </details>
    </main>
  );
}

const root = document.getElementById("root");
if (!root) throw new Error("Missing root element");
createRoot(root).render(<App />);

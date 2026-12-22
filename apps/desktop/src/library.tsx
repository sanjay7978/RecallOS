import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

type Hit = {
  id: number;
  time: number;
  title: string | null;
  url: string;
  host: string;
  source: string;
};
type Page = {
  total: number;
  matches: number;
  earliest: number | null;
  latest: number | null;
  rows: Hit[];
  pageSize: number;
};
type Scope =
  | { kind: "visit"; id: number }
  | { kind: "host"; host: string }
  | { kind: "range"; start: number; end: number }
  | { kind: "source"; source: string }
  | { kind: "all" };
type Preview = { token: string; count: number; noteCount: number };
const defaults = { query: "", host: "", from: "", through: "", page: 0 };

function midnight(day: string, next = false) {
  const date = new Date(day + "T00:00:00");
  if (next) date.setDate(date.getDate() + 1);
  return date.getTime();
}

export function Library({ onDelete, onSession }: {
  onDelete: () => void;
  onSession: (anchor: number) => void;
}) {
  const [filters, setFilters] = useState(defaults);
  const [search, setSearch] = useState(defaults);
  const [page, setPage] = useState<Page>();
  const [review, setReview] = useState<(Preview & { label: string })>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const start = search.from ? midnight(search.from) : null;
  const end = search.through ? midnight(search.through, true) : null;

  useEffect(() => {
    let current = true;
    setPage(undefined);
    setError("");
    const { query, host, page } = search;
    void invoke<Page>("search_library", { search: { query, host, start, end, page } }).then(
      result => { if (current) setPage(result); },
      reason => {
        if (current) setError(reason === "invalidFilter"
          ? "Check the date range or shorten the search."
          : "The local library could not be opened.");
      },
    );
    return () => { current = false; };
  }, [search, start, end]);

  async function preview(scope: Scope, label: string) {
    setBusy(true);
    setMessage("");
    try {
      const result = await invoke<Preview>("preview_deletion", { scope });
      if (result.count) setReview({ ...result, label });
      else setMessage("No visits in this scope.");
    } catch {
      setMessage("Could not preview deletion. Refresh the search and try again.");
    } finally {
      setBusy(false);
    }
  }

  async function finish(confirm: boolean) {
    if (!review) return;
    setBusy(true);
    try {
      const args = { token: review.token };
      if (confirm) {
        const removed = await invoke<number>("confirm_deletion", args);
        setMessage(`Deleted ${removed} visits from RecallOS.`);
        setFilters(defaults);
        setSearch({ ...defaults });
        setPage(undefined);
        onDelete();
      } else {
        await invoke("cancel_deletion", args);
        setMessage("Deletion canceled.");
      }
    } catch {
      setMessage("The preview expired or the library changed. Review the scope again.");
      setSearch({ ...search, page: 0 });
    } finally {
      setBusy(false);
      setReview(undefined);
    }
  }

  if (review) return (
    <section aria-label="Confirm deletion">
      <h2>Delete {review.count} visits?</h2>
      <p>{review.label}</p>
      {review.noteCount > 0 && <p>
        {review.noteCount} {review.noteCount === 1 ? "cited note will" : "cited notes will"} also be deleted,
        including notes that also cite visits outside this scope.
      </p>}
      <p>This applies across the library, including visits outside your search results.
        Deletion cannot be undone here. Chrome history and exported files stay intact.
        Importing those files again can restore deleted visits.</p>
      <div className="import-actions">
        <button disabled={busy} onClick={() => void finish(false)}>Cancel</button>
        <button disabled={busy} onClick={() => void finish(true)}>Delete permanently from library</button>
      </div>
    </section>
  );

  return (
    <section aria-label="Visit library">
      <h2>Library</h2>
      <p>Visits stay on this Mac until you delete them.</p>
      <form onSubmit={event => {
        event.preventDefault();
        setMessage("");
        setSearch({ ...filters, page: 0 });
      }}>
        <fieldset disabled={busy} className="filters">
          <label>Keywords<input type="search" maxLength={512} value={filters.query}
            onChange={e => setFilters({ ...filters, query: e.target.value })} /></label>
          <label>Exact host<input placeholder="example.com" maxLength={253} value={filters.host}
            onChange={e => setFilters({ ...filters, host: e.target.value })} /></label>
          <label>From<input type="date" value={filters.from}
            onChange={e => setFilters({ ...filters, from: e.target.value })} /></label>
          <label>Through<input type="date" min={filters.from} value={filters.through}
            onChange={e => setFilters({ ...filters, through: e.target.value })} /></label>
          <button>Search</button>
          <button type="button" onClick={() => {
            setFilters(defaults);
            setSearch({ ...defaults });
            setMessage("");
          }}>Clear filters</button>
        </fieldset>
      </form>
      <p role="status">{message}</p>
      {error && <p role="alert">{error}</p>}
      {!page && !error && <p>Loading visits…</p>}
      {page && (page.total === 0 ? <p>Your library is empty. Import a history export below.</p> : (
        <>
          <p>{page.matches} matches across {page.total} visits · Library covers{" "}
            {new Date(page.earliest!).toLocaleDateString()} – {new Date(page.latest!).toLocaleDateString()}</p>
          {!page.rows.length && <p>No matching visits. Try fewer keywords or clear filters.</p>}
          <ol className="hits" start={search.page * page.pageSize + 1}>
            {page.rows.map(hit => (
              <li key={hit.id}>
                <strong>{hit.title ?? hit.host}</strong>
                <div>{hit.url}</div>
                <div>{new Date(hit.time).toLocaleString()} · Chrome {hit.source}</div>
                <button type="button" onClick={() => onSession(hit.id)}>View session</button>
                <details>
                  <summary>Forget…</summary>
                  <div className="import-actions">
                    <button disabled={busy} onClick={() => void preview({kind:"visit",id:hit.id},
                      hit.url + " · " + new Date(hit.time).toLocaleString())}>This visit</button>
                    <button disabled={busy} onClick={() => void preview({kind:"host",host:hit.host},
                      "All visits to " + hit.host)}>This host</button>
                    <button disabled={busy} onClick={() => void preview({kind:"source",source:hit.source},
                      "All visits from Chrome source " + hit.source)}>This source</button>
                  </div>
                </details>
              </li>
            ))}
          </ol>
          {page.matches > page.pageSize && (
            <div className="import-actions">
              <button disabled={busy || !search.page} onClick={() => setSearch({...search,page:search.page-1})}>Previous</button>
              Page {search.page+1} of {Math.ceil(page.matches/page.pageSize)}
              <button disabled={busy || (search.page+1)*page.pageSize >= page.matches}
                onClick={() => setSearch({...search,page:search.page+1})}>Next</button>
            </div>
          )}
          <div className="import-actions">
            {start !== null && end !== null && <button disabled={busy}
              onClick={() => void preview({kind:"range",start,end},
                `All visits from ${search.from} through ${search.through} (local dates)`)}>
              Forget {search.from} through {search.through}…
            </button>}
            <button disabled={busy} onClick={() => void preview({kind:"all"}, "All visits from every source")}>
              Clear library…
            </button>
          </div>
        </>
      ))}
    </section>
  );
}

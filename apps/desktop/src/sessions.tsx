import { CitedNotes, type Draft } from "./cited-notes";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";

type Summary = {
  anchor: number;
  source: string;
  start: number;
  end: number;
  visitCount: number;
};

type Visit = {
  id: number;
  time: number;
  url: string;
  title: string | null;
};

type Timeline = { sessions: Summary[]; hasMore: boolean };

type Session = {
  source: string;
  start: number;
  end: number;
  recent: Visit;
  anchorVisit: Visit;
  visits: Visit[];
  resources: { visit: Visit; visitCount: number }[];
  selectedUrl: string | null;
  visitCount: number;
  resourceCount: number;
  hasMoreVisits: boolean;
  hasMoreResources: boolean;
};

type Result<T> = { data: T; error?: never } | { data?: never; error: string };

function localTime(time: number) {
  return new Date(time).toLocaleString(undefined, {
    dateStyle: "medium", timeStyle: "short",
  });
}

function Pager({ page, hasMore, move, label }: {
  page: number;
  hasMore: boolean;
  move: (next: number) => void;
  label: string;
}) {
  if (!page && !hasMore) return null;
  return <nav aria-label={label} className="import-actions">
    <button type="button" disabled={page === 0} onClick={() => move(page - 1)}>Previous</button>
    <span>Page {page + 1}</span>
    <button type="button" disabled={!hasMore} onClick={() => move(page + 1)}>Next</button>
  </nav>;
}

export function Sessions({ anchor, select }: {
  anchor: number | undefined;
  select: (anchor?: number) => void;
}) {
  const [page, setPage] = useState(0);
  const [result, setResult] = useState<Result<Timeline>>();
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => { heading.current?.focus(); }, [anchor]);

  useEffect(() => {
    if (anchor !== undefined) return;
    let current = true;
    setResult(undefined);
    void invoke<Timeline>("list_sessions", { page }).then(
      data => { if (current) setResult({ data }); },
      () => { if (current) setResult({ error: "Could not read sessions from the local library." }); },
    );
    return () => { current = false; };
  }, [anchor, page]);

  return <section aria-labelledby="sessions-heading">
    <h2 id="sessions-heading" tabIndex={-1} ref={heading}>{anchor === undefined ? "Sessions" : "Resume Anything"}</h2>
    <p>Estimated from visits in the same Chrome source. A gap of 30 minutes starts a new session.</p>
    {anchor !== undefined ? (
      <>
        <button type="button" onClick={() => select()}>Back to sessions</button>
        <SessionDetails key={anchor} anchor={anchor} select={select} />
      </>
    ) : (
      <>
        {!result && <p role="status">Loading sessions…</p>}
        {result?.error && <p role="alert">{result.error}</p>}
        {result?.data && (
          <>
            {!result.data.sessions.length && <p>No sessions on this page.</p>}
            <ul className="session-list">
              {result.data.sessions.map(session => (
                <li key={session.anchor}>
                  <div>{localTime(session.start)} – {localTime(session.end)}</div>
                  <div>{session.visitCount} {session.visitCount === 1 ? "visit" : "visits"} · Chrome {session.source}</div>
                  <button type="button" onClick={() => select(session.anchor)}>View session</button>
                </li>
              ))}
            </ul>
            <Pager page={page} hasMore={result.data.hasMore} move={setPage} label="Session pages" />
          </>
        )}
      </>
    )}
  </section>;
}

function SessionDetails({ anchor, select }: { anchor: number; select: (id: number) => void }) {
  const [draft, setDraft] = useState<Draft>();
  const visitHeading = useRef<HTMLHeadingElement>(null);
  const [visitPage, setVisitPage] = useState(0);
  const [resourcePage, setResourcePage] = useState(0);
  const [resourceVisit, setResourceVisit] = useState<number>();
  const [result, setResult] = useState<Result<Session>>();
  const [openError, setOpenError] = useState("");
  const [opening, setOpening] = useState(false);

  useEffect(() => {
    let current = true;
    setResult(undefined);
    void invoke<Session>("recover_session", {
      request: { anchor, visitPage, resourcePage, resourceVisit: resourceVisit ?? null },
    }).then(
      data => { if (current) setResult({ data }); },
      error => {
        if (current) setResult({ error: error === "visitUnavailable"
          ? "This visit is no longer in the session. Choose a session again."
          : "Could not recover the session from the local library." });
      },
    );
    return () => { current = false; };
  }, [anchor, visitPage, resourcePage, resourceVisit]);

  async function openResource(visitId: number) {
    setOpenError("");
    setOpening(true);
    try {
      await invoke("open_resource", { visitId });
    } catch {
      setOpenError("Could not open this visit in your browser. The visit may be unavailable or the address may be invalid.");
    } finally {
      setOpening(false);
    }
  }

  function showVisits(id?: number) {
    setVisitPage(0);
    setResourceVisit(id);
  }

  function address(visit: Visit) {
    return <>
      {visit.title && <strong>{visit.title}</strong>}
      <div>{visit.url}</div>
      <button type="button" disabled={opening} onClick={() => void openResource(visit.id)}>
        Open in browser
      </button>
    </>;
  }

  function cite(visit: Visit) {
    if (!draft) return null;
    const alreadyCited = draft.citations.some(item => item.id === visit.id);
    return <button type="button" disabled={draft.citations.length >= 20 || alreadyCited}
      onClick={() => setDraft({ ...draft, citations: [...draft.citations, visit] })}>
      {alreadyCited ? "Cited" : "Cite visit"}
    </button>;
  }

  const session = result?.data;
  return <>
    {session && <p>{localTime(session.start)} – {localTime(session.end)} · Chrome {session.source}</p>}
    {!result?.error && <CitedNotes anchor={anchor} draft={draft} changeDraft={setDraft}
      select={id => {
        if (id === anchor) visitHeading.current?.focus();
        else select(id);
      }} />}
    {!result && <p role="status">Loading session…</p>}
    {result?.error && <p role="alert">{result.error}</p>}
    {session && <>
    <h3>Most recent visit</h3>
    {address(session.recent)}
    {openError && <p role="alert">{openError}</p>}

    <h3>Resources ({session.resourceCount})</h3>
    <ul className="session-list">
      {session.resources.map(({ visit, visitCount }) => (
        <li key={visit.id}>
          {address(visit)}
          <button type="button" onClick={() => showVisits(visit.id)}>
            {visitCount === 1 ? "Show 1 visit" : `Show ${visitCount} visits`}
          </button>
        </li>
      ))}
    </ul>
    <Pager page={resourcePage} hasMore={session.hasMoreResources} move={setResourcePage} label="Resource pages" />

    <h3 id="visit-timeline" tabIndex={-1} ref={visitHeading}>Visit timeline ({session.visitCount})</h3>
    <p>Selected visit · {localTime(session.anchorVisit.time)}</p>
    {address(session.anchorVisit)}
    {cite(session.anchorVisit)}
    {session.selectedUrl && <p>{session.selectedUrl}{" "}
      <button type="button" onClick={() => showVisits()}>Show all visits in this session</button>
    </p>}
    <ol className="session-list">
      {session.visits.map(visit => (
        <li key={visit.id}>
          <time dateTime={new Date(visit.time).toISOString()}>{localTime(visit.time)}</time>
          <div>{address(visit)}</div>
          {cite(visit)}
        </li>
      ))}
    </ol>
    <Pager page={visitPage} hasMore={session.hasMoreVisits} move={setVisitPage} label="Visit pages" />
    </>}
  </>;
}

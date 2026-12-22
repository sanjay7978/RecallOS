import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

export type CitedVisit = { id: number; time: number; url: string; title: string | null };
type Kind = "decision" | "rejection" | "question" | "next_step";
type Note = {
  id: number;
  kind: Kind;
  body: string;
  editedAtMs: number;
  citations: (CitedVisit & { inSession: boolean })[];
};
export type Draft = {
  id?: number;
  kind: Kind;
  body: string;
  citations: CitedVisit[];
};

const kinds: Record<Kind, string> = {
  decision: "Decision",
  rejection: "Rejected alternative",
  question: "Open question",
  next_step: "Next step",
};

export function CitedNotes({ anchor, draft, changeDraft, select }: {
  anchor: number;
  draft: Draft | undefined;
  changeDraft: (draft?: Draft) => void;
  select: (anchor: number) => void;
}) {
  const [page, setPage] = useState(0);
  const [refresh, setRefresh] = useState(0);
  const [result, setResult] = useState<{ notes: Note[]; hasMore: boolean }>();
  const [readError, setReadError] = useState(false);
  const [status, setStatus] = useState("");
  const [saving, setSaving] = useState(false);
  const overLimit = draft ? new TextEncoder().encode(draft.body.trim()).length > 4000 : false;

  useEffect(() => {
    let active = true;
    setResult(undefined);
    setReadError(false);
    void invoke<{ notes: Note[]; hasMore: boolean }>("list_session_notes", { anchor, page }).then(
      value => { if (active) setResult(value); },
      () => { if (active) setReadError(true); },
    );
    return () => { active = false; };
  }, [anchor, page, refresh]);

  async function save() {
    if (!draft || saving) return;
    setSaving(true);
    setStatus("");
    try {
      await invoke("save_cited_note", {
        draft: {
          id: draft.id ?? null,
          kind: draft.kind,
          body: draft.body,
          visitIds: draft.citations.map(visit => visit.id),
        },
      });
      changeDraft();
      setPage(0);
      setRefresh(value => value + 1);
      setStatus("Note saved.");
    } catch (error) {
      setStatus(error === "visitUnavailable"
        ? "A cited visit was removed. Remove that citation and try again."
        : error === "noteUnavailable"
          ? "This note was removed. Cancel editing to start a new note."
          : "Could not save the note. Check its text and citations.");
    } finally {
      setSaving(false);
    }
  }

  return <div className="cited-notes">
    <h3>Your notes</h3>
    <p>These are your statements. A citation identifies a recorded visit.</p>
    {status && <p role="status">{status}</p>}
    {!result && !readError && <p role="status">Loading notes…</p>}
    {readError && <p role="alert">Could not load your notes.</p>}
    {result && result.notes.length === 0 && <p>You haven’t recorded any notes for this session.</p>}
    {!draft && <button type="button" onClick={() => {
      setStatus("");
      changeDraft({ kind: "decision", body: "", citations: [] });
    }}>Add cited note</button>}

    {draft && <form onSubmit={event => { event.preventDefault(); void save(); }}>
      <fieldset disabled={saving}>
        <legend>{draft.id ? "Edit cited note" : "New cited note"}</legend>
        <label>Kind{" "}
          <select value={draft.kind} onChange={event => changeDraft({ ...draft, kind: event.target.value as Kind })}>
            {Object.entries(kinds).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </select>
        </label>
        <label className="note-body">Your statement
          <textarea rows={3} maxLength={4000} value={draft.body}
            onChange={event => changeDraft({ ...draft, body: event.target.value })} />
        </label>
        {overLimit && <p role="alert">The statement exceeds 4,000 UTF-8 bytes.</p>}
        <p><a href="#visit-timeline">Choose visits in the timeline</a> ({draft.citations.length}/20)</p>
        <ul>
          {draft.citations.map(visit => <li key={visit.id}>
            {visit.title ?? visit.url} · {new Date(visit.time).toLocaleString()}{" "}
            <button type="button" onClick={() => changeDraft({
              ...draft, citations: draft.citations.filter(item => item.id !== visit.id),
            })}>Remove citation</button>
          </li>)}
        </ul>
        <div className="import-actions">
          <button type="submit" disabled={!draft.body.trim() || !draft.citations.length || overLimit}>Save note</button>
          <button type="button" onClick={() => { changeDraft(); setStatus(""); }}>Cancel</button>
        </div>
      </fieldset>
    </form>}

    {result?.notes.map(note => <article key={note.id} className="cited-note">
      <h4>{kinds[note.kind]}</h4>
      <p className="note-text">{note.body}</p>
      <ul aria-label="Citations">
        {note.citations.map(visit => <li key={visit.id}>
          {visit.title && <strong>{visit.title}</strong>}
          <div>{visit.url}</div>
          <time dateTime={new Date(visit.time).toISOString()}>{new Date(visit.time).toLocaleString()}</time>
          {!visit.inSession && <div>Outside this session</div>}
          <button type="button" disabled={!!draft} onClick={() => select(visit.id)}>View cited visit</button>
        </li>)}
      </ul>
      <button type="button" disabled={!!draft} onClick={() => {
        setStatus("");
        changeDraft({ id: note.id, kind: note.kind, body: note.body, citations: note.citations });
      }}>Edit note</button>
    </article>)}
    {(page > 0 || result?.hasMore) && <nav className="import-actions" aria-label="Note pages">
      <button type="button" disabled={page === 0 || !!draft} onClick={() => setPage(page - 1)}>Previous</button>
      <span>Page {page + 1}</span>
      <button type="button" disabled={!result?.hasMore || !!draft} onClick={() => setPage(page + 1)}>Next</button>
    </nav>}
  </div>;
}

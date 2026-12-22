CREATE TABLE notes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL CHECK (kind IN ('decision', 'rejection', 'question', 'next_step')),
    body TEXT NOT NULL CHECK (length(CAST(body AS BLOB)) BETWEEN 1 AND 4000),
    created_at_ms INTEGER NOT NULL,
    edited_at_ms INTEGER NOT NULL
) STRICT;

CREATE TABLE note_evidence (
    note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
    visit_id INTEGER NOT NULL REFERENCES visits(id) ON DELETE RESTRICT,
    PRIMARY KEY (note_id, visit_id)
) STRICT;

CREATE INDEX note_evidence_by_visit ON note_evidence (visit_id, note_id);

CREATE TABLE sources (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    namespace TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    UNIQUE (kind, namespace)
) STRICT;

CREATE TABLE imports (
    id INTEGER PRIMARY KEY,
    source_id INTEGER NOT NULL REFERENCES sources(id),
    starts_at_ms INTEGER NOT NULL,
    ends_at_ms INTEGER NOT NULL,
    imported_at_ms INTEGER NOT NULL,
    format_version INTEGER NOT NULL CHECK (format_version > 0),
    partial INTEGER NOT NULL CHECK (partial IN (0, 1)),
    CHECK (starts_at_ms < ends_at_ms),
    UNIQUE (source_id, id)
) STRICT;

CREATE TABLE visits (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_id INTEGER NOT NULL REFERENCES sources(id),
    import_id INTEGER NOT NULL,
    visit_key TEXT NOT NULL,
    visited_at_ms INTEGER NOT NULL,
    safe_url TEXT NOT NULL,
    host TEXT NOT NULL,
    path TEXT NOT NULL,
    title TEXT,
    UNIQUE (source_id, visit_key),
    FOREIGN KEY (source_id, import_id) REFERENCES imports(source_id, id)
) STRICT;

CREATE INDEX visits_by_source_time ON visits (source_id, visited_at_ms, id);
CREATE INDEX visits_by_host_time ON visits (host, visited_at_ms);
CREATE INDEX visits_by_time ON visits (visited_at_ms, id);
CREATE INDEX visits_by_import ON visits (source_id, import_id);

CREATE VIRTUAL TABLE visit_fts USING fts5(
    title, host, path, content='visits', content_rowid='id'
);

CREATE TRIGGER visits_immutable BEFORE UPDATE ON visits BEGIN
    SELECT RAISE(ABORT, 'visits are immutable');
END;

CREATE TRIGGER visits_fts_insert AFTER INSERT ON visits BEGIN
    INSERT INTO visit_fts (rowid, title, host, path)
    VALUES (NEW.id, NEW.title, NEW.host, NEW.path);
END;

CREATE TRIGGER visits_fts_delete AFTER DELETE ON visits BEGIN
    INSERT INTO visit_fts (visit_fts, rowid, title, host, path)
    VALUES ('delete', OLD.id, OLD.title, OLD.host, OLD.path);
END;

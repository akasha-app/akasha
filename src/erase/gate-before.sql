-- As the last version of Gate that judged for itself laid it out, with one
-- message it posted and one that arrived. The text of the first is dated 2100,
-- since Gate removes old ones as it starts.
CREATE TABLE settled (name TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE accounts (name TEXT PRIMARY KEY, body TEXT NOT NULL);
CREATE TABLE pins (
    connection TEXT NOT NULL, name TEXT NOT NULL, target TEXT NOT NULL,
    PRIMARY KEY (connection, name));
CREATE TABLE runs (
    id TEXT PRIMARY KEY, subject TEXT NOT NULL, opened INTEGER NOT NULL, closed INTEGER);
CREATE TABLE requests (
    id INTEGER PRIMARY KEY AUTOINCREMENT, subject TEXT NOT NULL, state TEXT NOT NULL,
    digest TEXT NOT NULL, connection TEXT NOT NULL, target TEXT NOT NULL,
    reference TEXT, sent_at INTEGER, open INTEGER NOT NULL, body TEXT NOT NULL);
CREATE INDEX requests_of_subject ON requests (subject, digest);
CREATE INDEX open_requests ON requests (open) WHERE open;
CREATE INDEX sent_requests ON requests (connection, sent_at);
CREATE TABLE keys (
    subject TEXT NOT NULL, key TEXT NOT NULL, digest TEXT NOT NULL, request INTEGER NOT NULL,
    PRIMARY KEY (subject, key));
CREATE TABLE contents (request INTEGER PRIMARY KEY, created INTEGER NOT NULL, body TEXT NOT NULL);
CREATE TABLE arrivals (
    n INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL,
    at INTEGER NOT NULL, account TEXT, target TEXT, body TEXT NOT NULL,
    droppable INTEGER NOT NULL);
CREATE TABLE words (
    subject TEXT NOT NULL, source TEXT NOT NULL, target TEXT, at INTEGER NOT NULL,
    kept INTEGER NOT NULL, text TEXT NOT NULL, named INTEGER NOT NULL DEFAULT 1,
    whose TEXT NOT NULL DEFAULT 'person', user TEXT, name TEXT, PRIMARY KEY (subject, source));
CREATE INDEX words_of_source ON words (source);
CREATE TABLE seen (
    id TEXT PRIMARY KEY, at INTEGER NOT NULL, account TEXT NOT NULL, position TEXT);
CREATE TABLE notices (
    n INTEGER PRIMARY KEY AUTOINCREMENT, key TEXT UNIQUE, text TEXT NOT NULL, thread TEXT,
    mark TEXT NOT NULL, tried INTEGER NOT NULL, sent TEXT);
CREATE TABLE record (
    n INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, event TEXT NOT NULL,
    request INTEGER, entry TEXT NOT NULL);
CREATE INDEX record_of_request ON record (request, n);
CREATE TRIGGER record_is_only_added_to BEFORE UPDATE ON record
BEGIN SELECT RAISE(ABORT, 'the record is only added to'); END;
CREATE TRIGGER record_is_never_removed BEFORE DELETE ON record
BEGIN SELECT RAISE(ABORT, 'the record is only added to'); END;
CREATE TABLE left_as (
    connection TEXT NOT NULL, item TEXT NOT NULL, at INTEGER NOT NULL, body TEXT NOT NULL,
    PRIMARY KEY (connection, item));
PRAGMA user_version = 5;
INSERT INTO requests (id, subject, state, digest, connection, target, open, body) VALUES
    (12, 'task:12', 'done', 'd12', 'c1', 'D1', 0, '{"subject":"task:12","entrance":"run:r","account":"studio","connection":"c1","action":"message.post","as":"app","summary":"Post a message","target":{"id":"D1","name":"person"},"thread":null,"reach":null,"class":"reaching","notifies":[],"reason":null,"state":"done","why":null,"outcome":null,"mark":"m12","digest":"d12","created":"2026-12-19T09:00:00Z","updated":"2026-12-19T09:00:00Z","sent_at":null,"round":1,"unattended":false,"looked":false,"earlier":null}');
INSERT INTO contents VALUES (12, 4102444800000, '{"shows":"","before":null,"payload":{}}');
INSERT INTO arrivals (id, at, account, target, body, droppable) VALUES
    ('a1', 1797671857000, 'studio', NULL, '{"kind":"message","text":""}', 0);

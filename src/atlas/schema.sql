-- Leonida Atlas store schema (SQLite: a Durable Object in production, Bun
-- locally). Each table keeps the full record as JSON plus the columns
-- queries filter and sort on. `bun run data:sql` prepends drops for every
-- table and appends the rows, so an import always rebuilds the store.

CREATE TABLE meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE sources (
  id TEXT PRIMARY KEY,
  json TEXT NOT NULL
);

CREATE TABLE layers (
  id TEXT PRIMARY KEY,
  ord INTEGER NOT NULL,
  json TEXT NOT NULL
);

CREATE TABLE categories (
  id TEXT PRIMARY KEY,
  layer TEXT NOT NULL,
  count INTEGER NOT NULL,
  json TEXT NOT NULL
);

CREATE TABLE regions (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  x REAL NOT NULL,
  y REAL NOT NULL,
  json TEXT NOT NULL
);

CREATE TABLE places (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  category TEXT NOT NULL,
  layer TEXT NOT NULL,
  x REAL NOT NULL,
  y REAL NOT NULL,
  area TEXT NOT NULL,
  vehicle TEXT,
  species TEXT,
  json TEXT NOT NULL
);
CREATE INDEX places_xy ON places (x, y);
-- Cover area counts without changing the index order used by nearby/place queries.
-- Non-null category is always >= ''; only the counts query uses that predicate.
CREATE INDEX places_area_counts ON places (x, y, category) WHERE category >= '';
CREATE INDEX places_category ON places (category);
CREATE INDEX places_layer ON places (layer);
CREATE INDEX places_vehicle ON places (vehicle);
CREATE INDEX places_species ON places (species);

-- Full-text search: name, what kind of place it is, where it is, and the rest
-- (tags, codes, vehicle make/model, real-world counterpart, hints).
CREATE VIRTUAL TABLE places_fts USING fts5 (
  id UNINDEXED,
  name,
  kind,
  area,
  extra,
  tokenize = 'porter unicode61 remove_diacritics 2',
  prefix = '2 3'
);

CREATE TABLE vehicles (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  make TEXT,
  model TEXT NOT NULL,
  class TEXT NOT NULL,
  type TEXT NOT NULL,
  swankness INTEGER,
  spawn_count INTEGER NOT NULL,
  json TEXT NOT NULL
);

CREATE TABLE weapons (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  class TEXT NOT NULL,
  json TEXT NOT NULL
);

CREATE TABLE species (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  grp TEXT NOT NULL,
  json TEXT NOT NULL
);

-- The knowledge layer: one row per entity (vehicle, robbery, mission...), the
-- full record as JSON, and a plain search text. `entity_links` holds every
-- relation so reverse lookups ("what points at this?") are one query.
CREATE TABLE entities (
  id TEXT PRIMARY KEY,
  type TEXT NOT NULL,
  name TEXT NOT NULL,
  chapter INTEGER,
  search TEXT NOT NULL,
  json TEXT NOT NULL
);
CREATE INDEX entities_type ON entities (type, name);

CREATE TABLE entity_links (
  src TEXT NOT NULL,
  rel TEXT NOT NULL,
  dst TEXT NOT NULL
);
CREATE INDEX entity_links_dst ON entity_links (dst);

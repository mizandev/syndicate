-- Search terms remember the language they are written in, and a niche can opt in to
-- searching other languages with AI-translated terms.

-- 1 = translate each term into the niche's search languages (fetch_languages).
ALTER TABLE niches ADD COLUMN search_other_languages INTEGER NOT NULL DEFAULT 0;

-- ISO code of the term's language. NULL until it has been worked out.
ALTER TABLE niche_search_terms ADD COLUMN language TEXT;
-- Who set it: 'guess' (from the alphabet), 'ai' (confirmed when translating) or 'user'.
ALTER TABLE niche_search_terms ADD COLUMN language_set_by TEXT NOT NULL DEFAULT 'guess';

-- AI translations of a term. `source_term` is the text that was translated, so a term
-- that is edited later is translated again instead of using a stale translation.
CREATE TABLE IF NOT EXISTS search_term_translations (
 term_id INTEGER NOT NULL REFERENCES niche_search_terms(id) ON DELETE CASCADE,
 language TEXT NOT NULL,
 text TEXT NOT NULL CHECK (length(trim(text)) > 0),
 source_term TEXT NOT NULL,
 provider TEXT,
 created_at TEXT NOT NULL DEFAULT (datetime('now')),
 PRIMARY KEY (term_id, language)
);

-- Topic keywords translated into each search language, so the on-topic check works for
-- stories in other languages. `source_keywords` is the keyword list (JSON) translated.
CREATE TABLE IF NOT EXISTS niche_keyword_translations (
 niche_id TEXT NOT NULL REFERENCES niches(id) ON DELETE CASCADE,
 language TEXT NOT NULL,
 source_keywords TEXT NOT NULL,
 keywords TEXT NOT NULL,
 created_at TEXT NOT NULL DEFAULT (datetime('now')),
 PRIMARY KEY (niche_id, language)
);

-- Niches that already searched several languages keep doing so, now with translations.
UPDATE niches SET search_other_languages = 1
WHERE fetch_languages IS NOT NULL AND trim(fetch_languages) NOT IN ('', '[]');

INSERT OR IGNORE INTO app_migrations(version) VALUES ('0011_multilingual_search');

-- One-time workspace normalization requested by the user.
-- The app records this migration version after this script succeeds.
UPDATE niches
SET name='BD Job Syndicate',
    slug='bd-job-syndicate',
    description='User-configured job and career updates for Bangladesh.',
    topic_keywords='["BD Job Syndicate"]',
    target_language='bn',
    target_country='BD',
    tone_style='clear, factual, helpful',
    default_hashtags='[]'
WHERE id='niche-tech-ai';

-- Remove the old demo/seeded terms and create exactly one initial stream.
DELETE FROM niche_search_terms;
INSERT INTO niche_search_terms (niche_id, term, is_active, poll_interval_minutes)
SELECT id, 'BD Job Syndicate', is_active, 30
FROM niches
WHERE id='niche-tech-ai';

INSERT OR IGNORE INTO app_migrations(version)
VALUES ('0003_bd_job_syndicate_default');

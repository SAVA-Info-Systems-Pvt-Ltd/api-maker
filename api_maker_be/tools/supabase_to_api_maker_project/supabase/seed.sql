-- Run by `supabase db reset` after the migrations.
-- Users, teams and tasks are made by the suite itself (tests/support/fixtures.ts), through the APIs.

select public.seed_reference_data();

-- Vault : where the database reaches the Edge Functions from inside its container, and fake secrets for a local run.
select vault.create_secret('http://host.docker.internal:54321', 'project_url', 'The API as the database container reaches it');
select vault.create_secret('sample-webhook-secret-not-real', 'webhook_secret', 'Header the on-comment function checks');
select vault.create_secret('sample-vault-secret-not-real', 'sample_api_key', 'A secret read by public.sample_secret_length()');

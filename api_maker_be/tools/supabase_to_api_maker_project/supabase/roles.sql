-- The roles of the database, as `supabase db dump --role-only` writes them : run when the database is made, before the
-- migrations (supabase start, supabase db reset). The login of a reporting tool is granted this role on the server ;
-- migration 20260101001000 gives it what it reads.
create role teamboard_report nologin noinherit;

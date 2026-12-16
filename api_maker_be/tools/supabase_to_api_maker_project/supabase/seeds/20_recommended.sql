-- Runs after 10_plans.sql, which wrote the row it changes.
update public.plans set recommended = true where id = 'team';

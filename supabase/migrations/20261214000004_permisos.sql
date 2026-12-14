-- Faro · Permisos: las tablas creadas por la Management API no heredan los grants habituales de Supabase.
-- service_role (backend, secret key) tiene acceso total; authenticated solo lectura (filtrada por RLS).

grant usage on schema public to service_role, authenticated, anon;

grant all on all tables in schema public to service_role;
grant all on all sequences in schema public to service_role;
grant execute on all functions in schema public to service_role;

grant select on all tables in schema public to authenticated;

-- Los secretos y el cron siguen siendo solo del backend.
revoke execute on function guardar_secreto(text, text) from authenticated, anon;
revoke execute on function leer_secreto(uuid) from authenticated, anon;
revoke execute on function borrar_secreto(uuid) from authenticated, anon;
revoke execute on function disparar_cron() from authenticated, anon;
revoke all on table ajustes from authenticated, anon;

alter default privileges in schema public grant all on tables to service_role;
alter default privileges in schema public grant all on sequences to service_role;
alter default privileges in schema public grant execute on functions to service_role;

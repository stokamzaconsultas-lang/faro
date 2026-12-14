-- Faro · Tareas programadas: Supabase llama a /api/cron cada minuto (recordatorios, campañas, etc.).
-- La URL pública la registra el propio deploy al arrancar (tabla ajustes, clave url_publica).

create extension if not exists pg_cron;
create extension if not exists pg_net;

create or replace function public.disparar_cron() returns void
language plpgsql security definer set search_path = public as $$
declare
    v_url     text := (select valor #>> '{}' from ajustes where clave = 'url_publica');
    v_secreto text := (select valor #>> '{}' from ajustes where clave = 'cron_secreto');
begin
    if v_url is null or v_url = '' then
        return;
    end if;
    perform net.http_post(
        url := v_url || '/api/cron',
        headers := jsonb_build_object('content-type', 'application/json', 'x-cron-secreto', v_secreto),
        body := '{}'::jsonb,
        timeout_milliseconds := 280000
    );
end $$;

revoke all on function public.disparar_cron() from public, anon, authenticated;

select cron.schedule('faro-cron', '* * * * *', $$select public.disparar_cron()$$);

-- Faro · Etapa 1: empresas, usuarios, roles y auditoría.
-- Cada tabla de negocio tiene empresa_id y RLS: un usuario solo ve las empresas donde tiene membresía.
-- El superadmin ve todo. Las funciones de Vercel usan la secret key (saltean RLS) y filtran por empresa en código.

create extension if not exists pgcrypto;

-- ---------- Tipos ----------
create type rol_empresa as enum ('admin', 'agente', 'lectura');

-- ---------- Empresas ----------
create table empresas (
    id           uuid primary key default gen_random_uuid(),
    nombre       text not null,
    slug         text not null unique check (slug ~ '^[a-z0-9-]+$'),
    pais         text not null default 'AR' check (pais in ('AR', 'CL')),
    moneda       text not null default 'ARS' check (moneda in ('ARS', 'CLP', 'USD')),
    zona_horaria text not null default 'America/Argentina/Buenos_Aires',
    activa       boolean not null default true,
    creada       timestamptz not null default now(),
    actualizada  timestamptz not null default now()
);

-- ---------- Perfiles (1 a 1 con auth.users) ----------
create table perfiles (
    id            uuid primary key references auth.users (id) on delete cascade,
    nombre        text,
    email         text,
    es_superadmin boolean not null default false,
    creado        timestamptz not null default now()
);

-- Crea el perfil automáticamente cuando alguien se registra o es invitado.
create function crear_perfil() returns trigger
language plpgsql security definer set search_path = public as $$
begin
    insert into perfiles (id, email, nombre)
    values (new.id, new.email, coalesce(new.raw_user_meta_data ->> 'nombre', split_part(new.email, '@', 1)));
    return new;
end $$;

create trigger al_crear_usuario
    after insert on auth.users
    for each row execute function crear_perfil();

-- ---------- Membresías (usuario ↔ empresa con rol) ----------
create table membresias (
    empresa_id uuid not null references empresas (id) on delete cascade,
    usuario_id uuid not null references perfiles (id) on delete cascade,
    rol        rol_empresa not null default 'agente',
    creada     timestamptz not null default now(),
    primary key (empresa_id, usuario_id)
);

create index membresias_usuario on membresias (usuario_id);

-- ---------- Auditoría ----------
create table auditoria (
    id         bigint generated always as identity primary key,
    empresa_id uuid references empresas (id) on delete set null,
    usuario_id uuid references perfiles (id) on delete set null,
    accion     text not null,          -- crear, editar, borrar, ver, responder...
    entidad    text not null,          -- empresa, bot, conversacion...
    entidad_id text,
    datos      jsonb,
    creado     timestamptz not null default now()
);

create index auditoria_empresa_fecha on auditoria (empresa_id, creado desc);

-- ---------- Helpers de permisos (security definer para evitar recursión de RLS) ----------
create function es_superadmin() returns boolean
language sql stable security definer set search_path = public as $$
    select coalesce((select es_superadmin from perfiles where id = auth.uid()), false)
$$;

create function rol_en(p_empresa uuid) returns rol_empresa
language sql stable security definer set search_path = public as $$
    select rol from membresias where empresa_id = p_empresa and usuario_id = auth.uid()
$$;

create function puede_ver(p_empresa uuid) returns boolean
language sql stable as $$
    select es_superadmin() or rol_en(p_empresa) is not null
$$;

create function puede_administrar(p_empresa uuid) returns boolean
language sql stable as $$
    select es_superadmin() or rol_en(p_empresa) = 'admin'
$$;

-- ---------- updated_at ----------
create function tocar_actualizada() returns trigger
language plpgsql as $$
begin
    new.actualizada = now();
    return new;
end $$;

create trigger empresas_actualizada
    before update on empresas
    for each row execute function tocar_actualizada();

-- ---------- RLS ----------
alter table empresas   enable row level security;
alter table perfiles   enable row level security;
alter table membresias enable row level security;
alter table auditoria  enable row level security;

-- Empresas: las ve quien tiene membresía; solo el superadmin crea o borra; el admin edita la suya.
create policy empresas_ver      on empresas for select using (puede_ver(id));
create policy empresas_crear    on empresas for insert with check (es_superadmin());
create policy empresas_editar   on empresas for update using (puede_administrar(id));
create policy empresas_borrar   on empresas for delete using (es_superadmin());

-- Perfiles: cada uno ve y edita el suyo; se ven los compañeros de empresa; el superadmin ve todos.
create policy perfiles_ver on perfiles for select using (
    id = auth.uid()
    or es_superadmin()
    or exists (
        select 1 from membresias m
        where m.usuario_id = perfiles.id and puede_administrar(m.empresa_id)
    )
);
-- es_superadmin solo lo cambia la secret key: el usuario no puede autoascenderse.
create policy perfiles_editar on perfiles for update
    using (id = auth.uid())
    with check (id = auth.uid() and es_superadmin = es_superadmin());

-- Membresías: las ven los miembros de la empresa; las gestiona el admin de la empresa o el superadmin.
create policy membresias_ver       on membresias for select using (usuario_id = auth.uid() or puede_administrar(empresa_id));
create policy membresias_gestionar on membresias for all
    using (puede_administrar(empresa_id))
    with check (puede_administrar(empresa_id));

-- Auditoría: solo lectura para admins de la empresa y el superadmin; se escribe desde el backend.
create policy auditoria_ver on auditoria for select using (puede_administrar(empresa_id) or (empresa_id is null and es_superadmin()));

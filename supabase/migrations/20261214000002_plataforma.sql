-- Faro · Esquema completo de la plataforma.
-- Las escrituras las hace el backend con la secret key (valida permisos en Rust).
-- RLS queda activo en todas las tablas: lectura para miembros de la empresa, escritura denegada a clientes directos.

create extension if not exists btree_gist;

-- ---------- Empresas: datos operativos ----------
alter table empresas
    add column rubro               text not null default 'general',
    add column horario             jsonb not null default '{"lun":[["09:00","18:00"]],"mar":[["09:00","18:00"]],"mie":[["09:00","18:00"]],"jue":[["09:00","18:00"]],"vie":[["09:00","18:00"]],"sab":[],"dom":[]}',
    add column feriados            jsonb not null default '[]',
    add column retencion_meses     int check (retencion_meses is null or retencion_meses > 0),
    add column notificar_whatsapp  text,
    add column notificar_email     text,
    add column limite_mensajes_min int not null default 20;

-- ---------- Secretos (Vault) ----------
-- Guarda un secreto y devuelve su id. Solo el backend (service_role) puede usarlo.
create function guardar_secreto(p_valor text, p_nombre text) returns uuid
language plpgsql security definer set search_path = public, vault as $$
declare v_id uuid;
begin
    select vault.create_secret(p_valor, p_nombre || '-' || gen_random_uuid()::text) into v_id;
    return v_id;
end $$;

create function leer_secreto(p_id uuid) returns text
language sql stable security definer set search_path = public, vault as $$
    select decrypted_secret from vault.decrypted_secrets where id = p_id
$$;

create function borrar_secreto(p_id uuid) returns void
language sql security definer set search_path = public, vault as $$
    delete from vault.secrets where id = p_id
$$;

revoke all on function guardar_secreto(text, text) from public, anon, authenticated;
revoke all on function leer_secreto(uuid)          from public, anon, authenticated;
revoke all on function borrar_secreto(uuid)        from public, anon, authenticated;

-- updated_at genérico para tablas con columna "actualizado"
create function tocar_actualizada_generica() returns trigger language plpgsql as $$
begin new.actualizado = now(); return new; end $$;

-- ---------- Bots ----------
create table bots (
    id                uuid primary key default gen_random_uuid(),
    empresa_id        uuid not null references empresas (id) on delete cascade,
    nombre            text not null,
    activo            boolean not null default true,
    plantilla         text not null default 'general',
    -- Identidad
    nombre_asistente  text not null default 'Asistente',
    presentacion      text not null default '',
    revela_ia         boolean not null default true,
    -- Estilo: formalidad (1-5), trato (vos|tu|usted), emojis (nunca|pocos|muchos), largo (corto|medio|largo), venta (1-5)
    estilo            jsonb not null default '{"formalidad":3,"trato":"vos","emojis":"pocos","largo":"corto","venta":2}',
    idioma            text not null default 'auto',
    info_negocio      text not null default '',
    instrucciones     text not null default '',
    reglas            jsonb not null default '[]',   -- ["Siempre ...", "Nunca ..."]
    temas_sensibles   jsonb not null default '[]',   -- temas que siempre derivan
    ejemplos          jsonb not null default '[]',   -- [{"cliente":"...","bot":"..."}]
    mensaje_bienvenida text not null default '',
    -- Herramientas habilitadas y su configuración
    herramientas      jsonb not null default '{"derivar":true,"leads":{"activo":true,"campos":["nombre","telefono","email","interes"]},"agenda":false,"pedidos":false,"catalogo":false,"ubicacion":false}',
    naturalidad       jsonb not null default '{"agrupar_seg":6,"leido":true,"escribiendo":true,"partir":true}',
    derivacion        jsonb not null default '{"pedido":true,"no_sabe":true,"enojo":true,"sensibles":true,"lead_caliente":true,"horas_retorno_bot":12,"copiloto":true}',
    audio             jsonb not null default '{"responder_con_audio":false,"voz_id":null}',
    seguimiento       jsonb not null default '{"activo":false,"horas":[24,72],"mensaje":""}',
    encuesta          jsonb not null default '{"activo":false,"link_resena":""}',
    modelo            text not null default 'claude-haiku-5-5',
    esfuerzo          text not null default 'low' check (esfuerzo in ('low','medium','high')),
    tope_mensual_usd  numeric(10,2),
    accion_tope       text not null default 'modelo_barato' check (accion_tope in ('modelo_barato','derivar')),
    version           int not null default 1,
    creado            timestamptz not null default now(),
    actualizado       timestamptz not null default now()
);
create index bots_empresa on bots (empresa_id);
create trigger bots_actualizado before update on bots for each row execute function tocar_actualizada_generica();

create table bot_versiones (
    id       bigint generated always as identity primary key,
    bot_id   uuid not null references bots (id) on delete cascade,
    version  int not null,
    config   jsonb not null,
    autor_id uuid references perfiles (id) on delete set null,
    creada   timestamptz not null default now(),
    unique (bot_id, version)
);

-- ---------- Canales ----------
create table canales (
    id          uuid primary key default gen_random_uuid(),
    empresa_id  uuid not null references empresas (id) on delete cascade,
    bot_id      uuid references bots (id) on delete set null,
    tipo        text not null check (tipo in ('whatsapp','instagram','messenger','web','telegram','email')),
    nombre      text not null,
    id_externo  text not null,          -- phone_number_id (WA) / IG user id / page id
    datos       jsonb not null default '{}',  -- waba_id, numero, usuario...
    token_id    uuid,                   -- secreto en Vault
    activo      boolean not null default true,
    creado      timestamptz not null default now(),
    unique (tipo, id_externo)
);
create index canales_empresa on canales (empresa_id);

-- ---------- Contactos ----------
create table contactos (
    id             uuid primary key default gen_random_uuid(),
    empresa_id     uuid not null references empresas (id) on delete cascade,
    canal_tipo     text not null,
    id_externo     text not null,       -- wa_id / IGSID
    nombre         text,
    telefono       text,
    email          text,
    ficha          jsonb not null default '{}',   -- datos que el bot aprende
    resumen        text not null default '',
    etiquetas      text[] not null default '{}',
    bloqueado      boolean not null default false,
    baja_marketing boolean not null default false,
    ultimo_mensaje timestamptz,
    creado         timestamptz not null default now(),
    unique (empresa_id, canal_tipo, id_externo)
);

-- ---------- Conversaciones ----------
create table conversaciones (
    id                uuid primary key default gen_random_uuid(),
    empresa_id        uuid not null references empresas (id) on delete cascade,
    bot_id            uuid references bots (id) on delete set null,
    canal_id          uuid references canales (id) on delete set null,
    contacto_id       uuid not null references contactos (id) on delete cascade,
    estado            text not null default 'bot' check (estado in ('bot','humano','cerrada')),
    asignado_a        uuid references perfiles (id) on delete set null,
    motivo_derivacion text,
    derivada_en       timestamptz,
    ultimo_humano     timestamptz,
    ultimo_cliente    timestamptz,     -- ventana de 24 h de Meta
    ultimo_mensaje    timestamptz not null default now(),
    resumen           text,
    sugerencia        text,            -- copiloto
    tema              text,
    etiquetas         text[] not null default '{}',
    no_leidos         int not null default 0,
    es_prueba         boolean not null default false,
    creada            timestamptz not null default now()
);
create index conversaciones_empresa_ultimo on conversaciones (empresa_id, ultimo_mensaje desc);
create index conversaciones_contacto on conversaciones (contacto_id, ultimo_mensaje desc);

-- ---------- Mensajes ----------
create table mensajes (
    id              bigint generated always as identity primary key,
    conversacion_id uuid not null references conversaciones (id) on delete cascade,
    empresa_id      uuid not null references empresas (id) on delete cascade,
    direccion       text not null check (direccion in ('entrante','saliente')),
    autor           text not null check (autor in ('cliente','bot','humano','sistema')),
    autor_id        uuid references perfiles (id) on delete set null,
    tipo            text not null default 'texto',
    texto           text,
    media           jsonb,           -- {meta_id, path, mime, transcripcion, nombre}
    datos           jsonb,           -- botones, ubicación, payload interactivo
    meta_id         text unique,     -- deduplicación de webhooks
    estado          text not null default 'ok',
    error           text,
    calificacion    smallint check (calificacion in (-1, 1)),
    creado          timestamptz not null default now()
);
create index mensajes_conversacion on mensajes (conversacion_id, id);
create index mensajes_empresa_fecha on mensajes (empresa_id, creado);

create table notas (
    id              bigint generated always as identity primary key,
    conversacion_id uuid not null references conversaciones (id) on delete cascade,
    empresa_id      uuid not null references empresas (id) on delete cascade,
    autor_id        uuid references perfiles (id) on delete set null,
    texto           text not null,
    creada          timestamptz not null default now()
);

create table respuestas_rapidas (
    id         uuid primary key default gen_random_uuid(),
    empresa_id uuid not null references empresas (id) on delete cascade,
    atajo      text not null check (atajo ~ '^[a-z0-9_-]+$'),
    texto      text not null,
    unique (empresa_id, atajo)
);

-- ---------- Leads ----------
create table leads (
    id                  uuid primary key default gen_random_uuid(),
    empresa_id          uuid not null references empresas (id) on delete cascade,
    contacto_id         uuid references contactos (id) on delete set null,
    conversacion_id     uuid references conversaciones (id) on delete set null,
    bot_id              uuid references bots (id) on delete set null,
    datos               jsonb not null default '{}',
    puntaje             text not null default 'tibio' check (puntaje in ('caliente','tibio','frio')),
    estado              text not null default 'nuevo' check (estado in ('nuevo','contactado','ganado','perdido')),
    notas               text,
    seguimientos        int not null default 0,
    proximo_seguimiento timestamptz,
    creado              timestamptz not null default now(),
    actualizado         timestamptz not null default now()
);
create index leads_empresa on leads (empresa_id, creado desc);
create trigger leads_actualizado before update on leads for each row execute function tocar_actualizada_generica();

-- ---------- Agenda ----------
create table sucursales (
    id         uuid primary key default gen_random_uuid(),
    empresa_id uuid not null references empresas (id) on delete cascade,
    nombre     text not null,
    direccion  text,
    lat        double precision,
    lng        double precision,
    activa     boolean not null default true
);

create table profesionales (
    id                 uuid primary key default gen_random_uuid(),
    empresa_id         uuid not null references empresas (id) on delete cascade,
    sucursal_id        uuid references sucursales (id) on delete set null,
    nombre             text not null,
    horario            jsonb,        -- null = usa el horario de la empresa
    google_calendar_id text,
    activo             boolean not null default true
);

create table servicios (
    id              uuid primary key default gen_random_uuid(),
    empresa_id      uuid not null references empresas (id) on delete cascade,
    nombre          text not null,
    descripcion     text,
    duracion_min    int not null default 30 check (duracion_min > 0),
    precio          numeric(12,2),
    sena_modo       text not null default 'no' check (sena_modo in ('no','opcional','obligatoria')),
    sena_monto      numeric(12,2),
    sena_porcentaje numeric(5,2),
    activo          boolean not null default true
);

create table profesional_servicios (
    profesional_id uuid not null references profesionales (id) on delete cascade,
    servicio_id    uuid not null references servicios (id) on delete cascade,
    primary key (profesional_id, servicio_id)
);

create table bloqueos (
    id             uuid primary key default gen_random_uuid(),
    empresa_id     uuid not null references empresas (id) on delete cascade,
    profesional_id uuid references profesionales (id) on delete cascade,
    inicio         timestamptz not null,
    fin            timestamptz not null check (fin > inicio),
    motivo         text
);

create table pagos (
    id               uuid primary key default gen_random_uuid(),
    empresa_id       uuid not null references empresas (id) on delete cascade,
    contacto_id      uuid references contactos (id) on delete set null,
    concepto         text not null,
    referencia_tipo  text check (referencia_tipo in ('turno','pedido')),
    referencia_id    uuid,
    monto            numeric(12,2) not null,
    moneda           text not null,
    proveedor        text not null default 'mercadopago',
    preferencia_id   text,
    link             text,
    estado           text not null default 'pendiente' check (estado in ('pendiente','aprobado','rechazado','vencido')),
    externo_id       text,
    creado           timestamptz not null default now(),
    actualizado      timestamptz not null default now()
);
create trigger pagos_actualizado before update on pagos for each row execute function tocar_actualizada_generica();

create table turnos (
    id                  uuid primary key default gen_random_uuid(),
    empresa_id          uuid not null references empresas (id) on delete cascade,
    servicio_id         uuid references servicios (id) on delete set null,
    profesional_id      uuid references profesionales (id) on delete set null,
    sucursal_id         uuid references sucursales (id) on delete set null,
    contacto_id         uuid references contactos (id) on delete set null,
    conversacion_id     uuid references conversaciones (id) on delete set null,
    inicio              timestamptz not null,
    fin                 timestamptz not null check (fin > inicio),
    estado              text not null default 'confirmado' check (estado in ('pendiente_pago','confirmado','cancelado','completado','ausente')),
    pago_id             uuid references pagos (id) on delete set null,
    recordatorio_enviado boolean not null default false,
    confirmado_cliente  boolean not null default false,
    encuesta_enviada    boolean not null default false,
    google_event_id     text,
    notas               text,
    creado              timestamptz not null default now(),
    -- Un profesional no puede tener dos turnos activos superpuestos.
    exclude using gist (profesional_id with =, tstzrange(inicio, fin) with &&)
        where (estado in ('pendiente_pago','confirmado'))
);
create index turnos_empresa_inicio on turnos (empresa_id, inicio);

create table lista_espera (
    id             uuid primary key default gen_random_uuid(),
    empresa_id     uuid not null references empresas (id) on delete cascade,
    servicio_id    uuid references servicios (id) on delete cascade,
    profesional_id uuid references profesionales (id) on delete set null,
    contacto_id    uuid not null references contactos (id) on delete cascade,
    desde          date not null,
    hasta          date not null,
    notificado     boolean not null default false,
    creado         timestamptz not null default now()
);

-- ---------- Catálogo y pedidos ----------
create table categorias (
    id         uuid primary key default gen_random_uuid(),
    empresa_id uuid not null references empresas (id) on delete cascade,
    nombre     text not null,
    orden      int not null default 0
);

create table productos (
    id           uuid primary key default gen_random_uuid(),
    empresa_id   uuid not null references empresas (id) on delete cascade,
    categoria_id uuid references categorias (id) on delete set null,
    nombre       text not null,
    descripcion  text,
    precio       numeric(12,2),
    imagen_url   text,
    disponible   boolean not null default true,
    stock        int,
    sku          text,
    externo_id   text,
    origen       text not null default 'panel',  -- panel | tiendanube | shopify | woocommerce
    orden        int not null default 0
);
create index productos_empresa on productos (empresa_id);

create table pedidos (
    id              uuid primary key default gen_random_uuid(),
    numero          bigint generated always as identity,
    empresa_id      uuid not null references empresas (id) on delete cascade,
    contacto_id     uuid references contactos (id) on delete set null,
    conversacion_id uuid references conversaciones (id) on delete set null,
    estado          text not null default 'nuevo' check (estado in ('nuevo','confirmado','preparando','enviado','entregado','cancelado')),
    entrega         text not null default 'retiro' check (entrega in ('retiro','envio')),
    direccion       text,
    total           numeric(12,2) not null default 0,
    moneda          text not null,
    notas           text,
    pago_id         uuid references pagos (id) on delete set null,
    encuesta_enviada boolean not null default false,
    creado          timestamptz not null default now(),
    actualizado     timestamptz not null default now()
);
create index pedidos_empresa on pedidos (empresa_id, creado desc);
create trigger pedidos_actualizado before update on pedidos for each row execute function tocar_actualizada_generica();

create table pedido_items (
    id              bigint generated always as identity primary key,
    pedido_id       uuid not null references pedidos (id) on delete cascade,
    producto_id     uuid references productos (id) on delete set null,
    nombre          text not null,
    cantidad        int not null check (cantidad > 0),
    precio_unitario numeric(12,2) not null
);

-- ---------- Integraciones ----------
-- mercadopago, google, tiendanube, shopify, woocommerce, sheets, elevenlabs, resend
create table integraciones (
    id         uuid primary key default gen_random_uuid(),
    empresa_id uuid not null references empresas (id) on delete cascade,
    tipo       text not null,
    config     jsonb not null default '{}',
    secreto_id uuid,
    activa     boolean not null default true,
    creada     timestamptz not null default now(),
    unique (empresa_id, tipo)
);

create table herramientas (
    id          uuid primary key default gen_random_uuid(),
    empresa_id  uuid not null references empresas (id) on delete cascade,
    bot_id      uuid references bots (id) on delete cascade,   -- null = todos los bots
    nombre      text not null check (nombre ~ '^[a-z][a-z0-9_]{1,40}$'),
    descripcion text not null,
    parametros  jsonb not null default '[]',   -- [{"nombre","tipo","descripcion","requerido"}]
    metodo      text not null default 'POST' check (metodo in ('GET','POST','PUT','PATCH')),
    url         text not null,
    headers     jsonb not null default '{}',
    secreto_id  uuid,                           -- valor para Authorization: Bearer
    activa      boolean not null default true,
    unique (empresa_id, nombre)
);

create table conectores_mcp (
    id                 uuid primary key default gen_random_uuid(),
    empresa_id         uuid not null references empresas (id) on delete cascade,
    bot_id             uuid references bots (id) on delete cascade,
    nombre             text not null check (nombre ~ '^[a-z][a-z0-9_]{1,20}$'),
    url                text not null,
    secreto_id         uuid,
    permitidas         text[],                  -- null = todas
    herramientas_cache jsonb,
    activo             boolean not null default true,
    unique (empresa_id, nombre)
);

create table webhooks_salientes (
    id         uuid primary key default gen_random_uuid(),
    empresa_id uuid not null references empresas (id) on delete cascade,
    url        text not null,
    eventos    text[] not null default '{lead.creado,turno.creado,pedido.creado,conversacion.derivada}',
    secreto    text not null default encode(gen_random_bytes(24), 'hex'),
    activo     boolean not null default true
);

-- ---------- Mensajes salientes ----------
create table plantillas_meta (
    id          uuid primary key default gen_random_uuid(),
    empresa_id  uuid not null references empresas (id) on delete cascade,
    canal_id    uuid not null references canales (id) on delete cascade,
    nombre      text not null,
    idioma      text not null,
    categoria   text,
    estado      text,
    componentes jsonb not null default '[]',
    uso         text,      -- recordatorio | seguimiento | encuesta | aviso_encargado | campana
    unique (canal_id, nombre, idioma)
);

create table campanas (
    id              uuid primary key default gen_random_uuid(),
    empresa_id      uuid not null references empresas (id) on delete cascade,
    canal_id        uuid not null references canales (id) on delete cascade,
    nombre          text not null,
    plantilla       text not null,
    idioma          text not null default 'es_AR',
    variables       jsonb not null default '[]',
    segmento        jsonb not null default '{}',   -- {"etiquetas":[...]}
    estado          text not null default 'borrador' check (estado in ('borrador','programada','enviando','terminada','cancelada')),
    programada_para timestamptz,
    total           int not null default 0,
    enviados        int not null default 0,
    fallidos        int not null default 0,
    creada          timestamptz not null default now()
);

create table campana_envios (
    id          bigint generated always as identity primary key,
    campana_id  uuid not null references campanas (id) on delete cascade,
    contacto_id uuid not null references contactos (id) on delete cascade,
    estado      text not null default 'pendiente' check (estado in ('pendiente','enviado','fallido')),
    error       text,
    meta_id     text,
    enviado     timestamptz,
    unique (campana_id, contacto_id)
);

create table encuestas (
    id              uuid primary key default gen_random_uuid(),
    empresa_id      uuid not null references empresas (id) on delete cascade,
    contacto_id     uuid not null references contactos (id) on delete cascade,
    conversacion_id uuid references conversaciones (id) on delete set null,
    referencia_tipo text,
    referencia_id   uuid,
    puntaje         smallint check (puntaje between 1 and 5),
    comentario      text,
    enviada         timestamptz not null default now(),
    respondida      timestamptz
);

-- ---------- Mejora continua ----------
create table aprendizaje (
    id              uuid primary key default gen_random_uuid(),
    empresa_id      uuid not null references empresas (id) on delete cascade,
    bot_id          uuid references bots (id) on delete cascade,
    conversacion_id uuid references conversaciones (id) on delete set null,
    pregunta        text not null,
    respuesta       text,
    estado          text not null default 'pendiente' check (estado in ('pendiente','respondida','descartada')),
    creada          timestamptz not null default now()
);

create table escenarios (
    id               uuid primary key default gen_random_uuid(),
    empresa_id       uuid not null references empresas (id) on delete cascade,
    bot_id           uuid not null references bots (id) on delete cascade,
    nombre           text not null,
    mensajes         jsonb not null default '[]',  -- mensajes del cliente, en orden
    criterio         text not null,                -- qué debería pasar
    ultimo_resultado jsonb,
    ultima_corrida   timestamptz
);

-- ---------- Uso y costos ----------
create table uso (
    id         bigint generated always as identity primary key,
    empresa_id uuid not null references empresas (id) on delete cascade,
    bot_id     uuid references bots (id) on delete set null,
    proveedor  text not null,      -- anthropic | groq | meta | elevenlabs
    modelo     text,
    detalle    jsonb not null default '{}',
    costo_usd  numeric(12,6) not null default 0,
    creado     timestamptz not null default now()
);
create index uso_empresa_fecha on uso (empresa_id, creado);

-- ---------- Notificaciones ----------
create table notificaciones (
    id         bigint generated always as identity primary key,
    empresa_id uuid not null references empresas (id) on delete cascade,
    usuario_id uuid references perfiles (id) on delete cascade,  -- null = todo el equipo
    tipo       text not null,
    titulo     text not null,
    cuerpo     text,
    link       text,
    leida      boolean not null default false,
    creada     timestamptz not null default now()
);
create index notificaciones_empresa on notificaciones (empresa_id, creada desc);

create table suscripciones_push (
    id         uuid primary key default gen_random_uuid(),
    usuario_id uuid not null references perfiles (id) on delete cascade,
    endpoint   text not null unique,
    p256dh     text not null,
    auth       text not null,
    creada     timestamptz not null default now()
);

-- ---------- Ajustes del sistema (solo backend) ----------
create table ajustes (
    clave text primary key,
    valor jsonb not null
);
insert into ajustes (clave, valor) values
    ('url_publica', 'null'),
    ('cron_secreto', to_jsonb(encode(gen_random_bytes(24), 'hex')));

-- ---------- Funciones de apoyo ----------
-- Costo del mes en curso por empresa (para topes de gasto).
create function costo_mes(p_empresa uuid, p_bot uuid default null) returns numeric
language sql stable as $$
    select coalesce(sum(costo_usd), 0) from uso
    where empresa_id = p_empresa
      and (p_bot is null or bot_id = p_bot)
      and creado >= date_trunc('month', now())
$$;

-- Cantidad de mensajes entrantes de un contacto en el último minuto (anti-abuso).
create function mensajes_ultimo_minuto(p_conversacion uuid) returns int
language sql stable as $$
    select count(*)::int from mensajes
    where conversacion_id = p_conversacion and direccion = 'entrante'
      and creado > now() - interval '1 minute'
$$;

-- Métricas de una empresa en un rango.
create function metricas_empresa(p_empresa uuid, p_desde timestamptz, p_hasta timestamptz) returns jsonb
language sql stable as $$
    select jsonb_build_object(
        'conversaciones', (select count(*) from conversaciones c where c.empresa_id = p_empresa and c.creada between p_desde and p_hasta and not c.es_prueba),
        'derivadas',      (select count(*) from conversaciones c where c.empresa_id = p_empresa and c.creada between p_desde and p_hasta and c.derivada_en is not null and not c.es_prueba),
        'mensajes_in',    (select count(*) from mensajes m where m.empresa_id = p_empresa and m.creado between p_desde and p_hasta and m.direccion = 'entrante'),
        'mensajes_bot',   (select count(*) from mensajes m where m.empresa_id = p_empresa and m.creado between p_desde and p_hasta and m.autor = 'bot'),
        'mensajes_humano',(select count(*) from mensajes m where m.empresa_id = p_empresa and m.creado between p_desde and p_hasta and m.autor = 'humano'),
        'leads',          (select count(*) from leads l where l.empresa_id = p_empresa and l.creado between p_desde and p_hasta),
        'leads_calientes',(select count(*) from leads l where l.empresa_id = p_empresa and l.creado between p_desde and p_hasta and l.puntaje = 'caliente'),
        'turnos',         (select count(*) from turnos t where t.empresa_id = p_empresa and t.creado between p_desde and p_hasta and t.estado <> 'cancelado'),
        'pedidos',        (select count(*) from pedidos p where p.empresa_id = p_empresa and p.creado between p_desde and p_hasta and p.estado <> 'cancelado'),
        'vendido',        (select coalesce(sum(total), 0) from pedidos p where p.empresa_id = p_empresa and p.creado between p_desde and p_hasta and p.estado <> 'cancelado'),
        'costo_usd',      (select coalesce(sum(costo_usd), 0) from uso u where u.empresa_id = p_empresa and u.creado between p_desde and p_hasta),
        'temas',          (select coalesce(jsonb_object_agg(tema, n), '{}') from (
                              select tema, count(*) n from conversaciones c
                              where c.empresa_id = p_empresa and c.creada between p_desde and p_hasta and c.tema is not null
                              group by tema order by n desc limit 8) t),
        'resp_humano_min',(select round(avg(extract(epoch from (c.ultimo_humano - c.derivada_en)) / 60)::numeric, 1)
                           from conversaciones c where c.empresa_id = p_empresa and c.derivada_en between p_desde and p_hasta and c.ultimo_humano > c.derivada_en)
    )
$$;

-- ---------- RLS: lectura para miembros, sin escritura directa ----------
do $$
declare t text;
begin
    foreach t in array array[
        'bots','canales','contactos','conversaciones','mensajes','notas','respuestas_rapidas','leads',
        'sucursales','profesionales','servicios','bloqueos','pagos','turnos','lista_espera',
        'categorias','productos','pedidos','integraciones','herramientas','conectores_mcp','webhooks_salientes',
        'plantillas_meta','campanas','encuestas','aprendizaje','escenarios','uso','notificaciones'
    ] loop
        execute format('alter table %I enable row level security', t);
        execute format('create policy %I on %I for select using (puede_ver(empresa_id))', t || '_ver', t);
    end loop;
end $$;

alter table bot_versiones         enable row level security;
alter table profesional_servicios enable row level security;
alter table pedido_items          enable row level security;
alter table campana_envios        enable row level security;
alter table suscripciones_push    enable row level security;
alter table ajustes               enable row level security;

create policy suscripciones_push_propias on suscripciones_push for select using (usuario_id = auth.uid());

-- ---------- Storage: archivos de conversaciones y catálogo ----------
insert into storage.buckets (id, name, public) values ('media', 'media', false) on conflict (id) do nothing;
insert into storage.buckets (id, name, public) values ('publico', 'publico', true) on conflict (id) do nothing;

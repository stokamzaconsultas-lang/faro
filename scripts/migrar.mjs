// Aplica las migraciones de supabase/migrations que todavía no corrieron, vía la Management API.
// Uso: node scripts/migrar.mjs        (lee SUPABASE_URL y SUPABASE_ACCESS_TOKEN del .env)
//      node scripts/migrar.mjs --sql "select 1"   (corre una consulta suelta)
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const env = Object.fromEntries(
  readFileSync('.env', 'utf8')
    .split(/\r?\n/)
    .filter((l) => /^[A-Z_]+=/.test(l))
    .map((l) => [l.slice(0, l.indexOf('=')), l.slice(l.indexOf('=') + 1).trim()]),
);

const ref = new URL(env.SUPABASE_URL).hostname.split('.')[0];
const token = env.SUPABASE_ACCESS_TOKEN;
if (!token) throw new Error('Falta SUPABASE_ACCESS_TOKEN en .env');

async function sql(query) {
  const res = await fetch(`https://api.supabase.com/v1/projects/${ref}/database/query`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
    body: JSON.stringify({ query }),
  });
  const body = await res.text();
  if (!res.ok) throw new Error(`HTTP ${res.status}: ${body}`);
  return JSON.parse(body);
}

const i = process.argv.indexOf('--sql');
if (i !== -1) {
  console.log(JSON.stringify(await sql(process.argv[i + 1]), null, 2));
  process.exit(0);
}

await sql(`create table if not exists public._migraciones (
  nombre text primary key, aplicada timestamptz not null default now()
); alter table public._migraciones enable row level security;`);

const hechas = new Set((await sql('select nombre from public._migraciones')).map((r) => r.nombre));
const dir = 'supabase/migrations';
const pendientes = readdirSync(dir).filter((f) => f.endsWith('.sql') && !hechas.has(f)).sort();

if (pendientes.length === 0) console.log('No hay migraciones pendientes.');
for (const f of pendientes) {
  const nombre = f.replace(/'/g, "''");
  await sql(readFileSync(join(dir, f), 'utf8'));
  await sql(`insert into public._migraciones (nombre) values ('${nombre}')`);
  console.log(`✔ ${f}`);
}

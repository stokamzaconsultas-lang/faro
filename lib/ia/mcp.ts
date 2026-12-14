// Cliente MCP mínimo sobre "Streamable HTTP": initialize, tools/list y tools/call.
import "server-only";

const VERSION = "2025-06-18";

async function rpc(url: string, token: string | null, sesion: string | null, metodo: string, params: object, id: number): Promise<{ resultado: any; sesion: string | null }> {
  const headers: Record<string, string> = {
    "content-type": "application/json",
    accept: "application/json, text/event-stream",
    "mcp-protocol-version": VERSION,
  };
  if (token) headers.authorization = `Bearer ${token}`;
  if (sesion) headers["mcp-session-id"] = sesion;
  const r = await fetch(url, { method: "POST", headers, body: JSON.stringify({ jsonrpc: "2.0", id, method: metodo, params }), signal: AbortSignal.timeout(30_000) });
  const cuerpo = await r.text();
  if (!r.ok) throw new Error(`MCP ${r.status}: ${cuerpo.slice(0, 300)}`);
  let v: any;
  if ((r.headers.get("content-type") ?? "").includes("text/event-stream")) {
    v = cuerpo
      .split("\n")
      .filter((l) => l.startsWith("data:"))
      .map((l) => {
        try {
          return JSON.parse(l.slice(5).trim());
        } catch {
          return null;
        }
      })
      .filter((x) => x && x.id === id)
      .pop();
    if (!v) throw new Error("MCP: respuesta SSE sin datos");
  } else {
    v = JSON.parse(cuerpo);
  }
  if (v.error) throw new Error(`MCP: ${v.error.message ?? "error"}`);
  return { resultado: v.result, sesion: r.headers.get("mcp-session-id") ?? sesion };
}

async function iniciar(url: string, token: string | null): Promise<string | null> {
  const { sesion } = await rpc(url, token, null, "initialize", { protocolVersion: VERSION, capabilities: {}, clientInfo: { name: "faro", version: "1.0" } }, 1);
  const headers: Record<string, string> = { "content-type": "application/json", accept: "application/json, text/event-stream" };
  if (token) headers.authorization = `Bearer ${token}`;
  if (sesion) headers["mcp-session-id"] = sesion;
  await fetch(url, { method: "POST", headers, body: JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) }).catch(() => {});
  return sesion;
}

export async function listar(url: string, token: string | null): Promise<any[]> {
  const sesion = await iniciar(url, token);
  const { resultado } = await rpc(url, token, sesion, "tools/list", {}, 2);
  return resultado?.tools ?? [];
}

export async function llamar(url: string, token: string | null, herramienta: string, args: object): Promise<string> {
  const sesion = await iniciar(url, token);
  const { resultado } = await rpc(url, token, sesion, "tools/call", { name: herramienta, arguments: args }, 3);
  const texto = Array.isArray(resultado?.content) ? resultado.content.map((b: any) => b.text).filter(Boolean).join("\n") : JSON.stringify(resultado);
  if (resultado?.isError) throw new Error(texto);
  return texto.slice(0, 8000);
}

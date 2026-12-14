// Voz: transcripción de audios (Groq Whisper) y respuestas en audio (ElevenLabs).
import "server-only";
import { config } from "../config";

/** Transcribe un audio. Devuelve el texto y los segundos. */
export async function transcribir(datos: ArrayBuffer, mime: string): Promise<{ texto: string; segundos: number }> {
  if (!config.groqApiKey) throw new Error("falta GROQ_API_KEY");
  const tipo = mime.split(";")[0] || "audio/ogg";
  const ext = { "audio/mpeg": "mp3", "audio/mp4": "m4a", "audio/aac": "m4a", "audio/wav": "wav", "audio/webm": "webm" }[tipo] ?? "ogg";
  const form = new FormData();
  form.append("file", new Blob([datos], { type: tipo }), `audio.${ext}`);
  form.append("model", "whisper-large-v3-turbo");
  form.append("response_format", "verbose_json");
  const r = await fetch("https://api.groq.com/openai/v1/audio/transcriptions", { method: "POST", headers: { authorization: `Bearer ${config.groqApiKey}` }, body: form });
  if (!r.ok) throw new Error(`Groq ${r.status}: ${await r.text()}`);
  const v = await r.json();
  return { texto: String(v.text ?? "").trim(), segundos: Number(v.duration ?? 0) };
}

/** Groq Whisper turbo: USD 0,04 por hora (mínimo facturable 10 s). */
export const costoTranscripcion = (segundos: number) => (Math.max(segundos, 10) / 3600) * 0.04;

export async function sintetizar(texto: string, vozId: string): Promise<ArrayBuffer> {
  if (!config.elevenlabsApiKey) throw new Error("falta ELEVENLABS_API_KEY");
  const r = await fetch(`https://api.elevenlabs.io/v1/text-to-speech/${vozId}?output_format=mp3_44100_64`, {
    method: "POST",
    headers: { "xi-api-key": config.elevenlabsApiKey, "content-type": "application/json" },
    body: JSON.stringify({ text: texto, model_id: "eleven_multilingual_v2" }),
  });
  if (!r.ok) throw new Error(`ElevenLabs ${r.status}: ${await r.text()}`);
  return r.arrayBuffer();
}

export async function voces(): Promise<[string, string][]> {
  if (!config.elevenlabsApiKey) return [];
  const r = await fetch("https://api.elevenlabs.io/v1/voices", { headers: { "xi-api-key": config.elevenlabsApiKey } });
  if (!r.ok) return [];
  const v = await r.json();
  return (v.voices ?? []).map((x: any) => [x.voice_id, x.name]);
}

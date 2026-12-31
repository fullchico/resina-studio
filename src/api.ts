import { Channel, invoke } from "@tauri-apps/api/core";

export type V3 = [number, number, number];
export type Report = {
  before_ml: number; after_ml: number; cavity_ml: number; min_wall: number;
  holes: { center: V3; axis: V3; radius: number }[];
  pillars: { base: V3; top: number; radius: number }[];
  drain: { pose: string; trapped_ml: number }[];
};
export type Model = {
  id: number; name: string; path: string; size: V3; body: number; supports: number; body_ml: number; open_edges: number;
  angle: number; x: number; y: number; hollow: { wall: number; hole: number } | null; report: Report | null;
  islands: { pos: V3; area: number }[] | null;
};
export type View = { azimuth: number; elevation: number; cut: number | null; top: number | null; supports: boolean };
export type Project = { name: string; path: string; current: boolean; models: string[]; files: string[]; modified: number; cover: string | null };
export type Session = { project?: string | null; revision: number; models: Model[]; settings: { layer: number; exposure: number; bottom_exposure: number; bottom_layers: number }; times: [number, number]; view: View; view_revision: number; message: string };
export type Loaded = Model & { mesh: Float32Array; cavity?: Float32Array };

export type Screen = Omit<Session, "models"> & { models: Loaded[] };

export type Point = { x: number; y: number; z: number; name: string };

export const PLATE = { x: 82.62, y: 130.56 };

const meshes = new Map<string, Promise<Float32Array>>();
function mesh(cmd: string, key: string, { id, path }: Model) {
  let p = meshes.get(key);
  if (!p) {
    p = invoke<ArrayBuffer>(cmd, { id, path }).then((b) => new Float32Array(b));
    p.catch(() => meshes.delete(key));
    meshes.set(key, p);
  }
  return p;
}

type Page = { session: Session; meshes: { mesh: string; cavity: string | null }[]; layers: [number, string][] };
const embedded = document.getElementById("dados");
/** Dados embutidos quando a tela é um HTML avulso, sem o app por trás. */
export const page: Page | null = embedded && JSON.parse(embedded.textContent!);

const bytes = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
/** Desfaz o `pack` de crates/core/src/page.rs. */
async function unpack(b64: string) {
  const b = await new Response(new Blob([bytes(b64)]).stream().pipeThrough(new DecompressionStream("deflate"))).arrayBuffer();
  const d = new DataView(b), u = new Uint8Array(b);
  const tris = d.getUint32(0, true), count = d.getUint32(4, true), step = d.getFloat32(20, true);
  const min = [8, 12, 16].map((o) => d.getFloat32(o, true));
  const pos = new Uint16Array(b, 24, count * 3), out = new Float32Array(tris * 9);
  let at = 24 + count * 6, last = 0;
  for (let i = 0; i < tris * 3; i++) {
    let z = 0, k = 1, c;
    do { c = u[at++]; z += (c & 127) * k; k *= 128; } while (c > 127);
    last += z % 2 ? -(z + 1) / 2 : z / 2;
    for (let j = 0; j < 3; j++) out[i * 3 + j] = min[j] + pos[last * 3 + j] * step;
  }
  return out;
}

export const current = async (): Promise<Session> => page?.session ?? invoke<Session>("current_session");

/** Completa a sessão com as malhas; só busca as que mudaram. */
export async function load(s: Session): Promise<Screen> {
  if (page) {
    const p = page;
    return { ...p.session, models: await Promise.all(p.session.models.map(async (m, i) => ({ ...m, mesh: await unpack(p.meshes[i].mesh), cavity: p.meshes[i].cavity ? await unpack(p.meshes[i].cavity!) : undefined }))) };
  }
  const used = new Set<string>();
  const models = await Promise.all(s.models.map(async (m) => {
    const key = `${m.id}|${m.path}`, hollow = `${key}|${JSON.stringify(m.hollow)}`;
    used.add(key).add(hollow);
    const [a, cavity] = await Promise.all([mesh("model_mesh", key, m), m.hollow ? mesh("hollow_mesh", hollow, m) : undefined]);
    return { ...m, mesh: a, cavity };
  }));
  for (const k of meshes.keys()) if (!used.has(k)) meshes.delete(k);
  return { ...s, models };
}

/** Desenha a camada; na página avulsa, a mais próxima entre as embutidas. */
export async function drawLayer(ctx: CanvasRenderingContext2D, n: number) {
  if (page) {
    const [, png] = page.layers.reduce((a, b) => (Math.abs(b[0] - n) < Math.abs(a[0] - n) ? b : a));
    ctx.drawImage(await createImageBitmap(new Blob([bytes(png)], { type: "image/png" })), 0, 0);
    return;
  }
  const px = new Uint8Array(await invoke<ArrayBuffer>("layer_preview", { layer: n }));
  const img = new ImageData(405, 640);
  px.forEach((v, i) => img.data.set([v, v, v, 255], i * 4));
  ctx.putImageData(img, 0, 0);
}

export const app = {
  projects: () => invoke<Project[]>("projects"),
  open: (name: string) => invoke("open_project", { name }),
  create: (name: string) => invoke("create_project", { name }),
  revealProject: (project: string) => invoke("reveal", { project }),
  revealFile: (file: string) => invoke("reveal", { file }),
  print: (path: string, id: number | null, version: number) => invoke<string>("export_ctb", { path, id, version }),
};

export const term = {
  open(rows: number, cols: number, onData: (d: Uint8Array) => void) {
    const output = new Channel<ArrayBuffer>();
    output.onmessage = (b) => onData(new Uint8Array(b));
    return invoke("term_open", { rows, cols, output });
  },
  write: (data: string) => invoke("term_write", { data }),
  resize: (rows: number, cols: number) => invoke("term_resize", { rows, cols }),
};

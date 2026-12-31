import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { current, drawLayer, load, page, PLATE, term, type Loaded, type Point, type Screen } from "./api";
import Print from "./Print";
import Projects from "./Projects";
import Terminal from "./Terminal";
import Viewer, { HOME, type Aim } from "./Viewer";

const num = (v: number, d = 1) => v.toLocaleString("pt-BR", { minimumFractionDigits: d, maximumFractionDigits: d });
const OFF = 1000;

/** De que camada a que camada o furo é impresso. */
function span(m: Loaded, i: number, lh: number): [number, number] {
  const h = m.report!.holes[i], a = Math.abs(h.axis[2]);
  const r = h.radius * Math.sqrt(Math.max(0, 1 - a * a)) + (m.hollow?.wall ?? 2) * a;
  return [Math.max(1, Math.round((h.center[2] - r) / lh)), Math.round((h.center[2] + r) / lh)];
}
const clock = (s: number) => `${Math.floor(s / 3600)} h ${String(Math.floor((s % 3600) / 60)).padStart(2, "0")} min`;

function Layer({ session, layer }: { session: Screen; layer: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const want = useRef({ layer, session });
  const busy = useRef(false);
  const [error, setError] = useState("");
  useEffect(() => {
    want.current = { layer, session };
    if (busy.current) return;
    busy.current = true;
    (async () => {
      // Enquanto o usuário arrasta, pula direto para o pedido mais novo.
      for (let done; done !== want.current && canvas.current; ) {
        done = want.current;
        try { await drawLayer(canvas.current.getContext("2d")!, done.layer); setError(""); } catch (e) { setError(String(e)); }
      }
      busy.current = false;
    })();
  }, [session, layer]);
  return <figure className="layer"><canvas ref={canvas} width={405} height={640} aria-label={`Imagem da camada ${layer + 1}`} />{error && <figcaption>{error}</figcaption>}</figure>;
}

/** O que a impressora está fazendo nesta camada. */
function stage(s: Screen, n: number, layers: number): string {
  if (n >= layers) {
    const wet = s.models.some((m) => m.report?.drain[0]?.trapped_ml! > 0.5);
    return wet ? "Terminou. Tire da mesa, vire a peça para escorrer pelos furos, lave por dentro e só então cure." : "Terminou. Tire da mesa, lave e cure.";
  }
  if (n <= s.settings.bottom_layers) return "Camadas de base: luz longa para grudar na mesa.";
  for (const m of s.models) for (const i of m.report?.holes.keys() ?? []) {
    const [a, b] = span(m, i, s.settings.layer);
    if (n >= a && n <= b) return `Formando o furo ${i + 1} de ${m.name}.`;
  }
  return "A luz endurece uma camada, a mesa sobe e desce, e repete.";
}

function Facts({ m, lh }: { m: Loaded; lh: number }) {
  const r = m.report;
  return (
    <li>
      <b>{m.name}</b>
      <span>{m.size.map((v) => num(v)).join(" × ")} mm, {r ? `${num(r.before_ml)} → ${num(r.after_ml)}` : num(m.body_ml)} ml</span>
      {r && <span>Parede de {num(r.min_wall)} mm, {r.pillars.length} pilares internos</span>}
      {r?.holes.map((h, i) => <span key={i}><i>{i + 1}</i>Furo de {num(h.radius * 2)} mm, a {num(h.center[2])} mm da mesa, camadas {span(m, i, lh).join(" a ")}</span>)}
      {r?.drain.filter((d) => d.trapped_ml > 0.5).map((d) => <span className="warn" key={d.pose}>{d.pose}: {num(d.trapped_ml)} ml presos</span>)}
      {m.islands && <span className={m.islands.length ? "warn" : ""}>{m.islands.length} pontos sem apoio</span>}
      {m.open_edges > 50 && <span className="warn">Malha aberta: confira as camadas</span>}
    </li>
  );
}

export default function App() {
  const [session, setSession] = useState<Screen | null>(null);
  const [error, setError] = useState("");
  const [cut, setCut] = useState(OFF);
  const [top, setTop] = useState(OFF);
  const [supports, setSupports] = useState(true);
  const [xray, setXray] = useState(false);
  const [aim, setAim] = useState<Aim>({ n: 0, ...HOME });
  const [printing, setPrinting] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [tab, setTab] = useState<"modelo" | "projetos">("modelo");
  const [rulers, setRulers] = useState(true);
  const [point, setPoint] = useState<Point | null>(null);
  const [printer, setPrinter] = useState(false);
  const [loading, setLoading] = useState(true);
  const seen = useRef("");
  const shown = useRef<string | null | undefined>(undefined);
  const reload = useRef(() => {});

  useEffect(() => {
    let turn = 0;
    const refresh = async () => {
      const mine = ++turn;
      try {
        const info = await current();
        if (mine !== turn) return;
        // Projeto novo aparece já, vazio; as malhas grandes chegam depois.
        if (info.project !== shown.current) {
          shown.current = info.project;
          setSession({ ...info, models: [] });
          setLoading(true);
          setError("");
          setPoint(null);
          setPrinter(false);
        }
        const s = await load(info);
        if (mine !== turn) return;
        setSession(s);
        setError("");
        // `resina mostrar` move a câmera; as outras edições não mexem na vista do usuário.
        const mark = `${s.project}|${s.view_revision}`;
        if (mark !== seen.current) {
          setCut(s.view.cut ?? OFF);
          setTop(s.view.top ?? OFF);
          setSupports(s.view.supports);
          setXray(false);
          setPrinting(false);
          setPlaying(false);
          setAim((a) => ({ n: a.n + 1, azimuth: s.view.azimuth, elevation: s.view.elevation }));
        }
        seen.current = mark;
      } catch (e) {
        if (mine === turn) setError(String(e));
      } finally {
        if (mine === turn) setLoading(false);
      }
    };
    reload.current = refresh;
    refresh();
    if (page) return;
    const off = listen("session", refresh);
    return () => { turn++; off.then((f) => f()); };
  }, []);

  const models = session?.models ?? [];
  const tallest = Math.max(1, ...models.map((m) => m.size[2]));
  const layers = Math.max(1, Math.round(tallest / (session?.settings.layer ?? 0.05)));
  const layer = Math.max(0, Math.round((Math.min(top, tallest) / tallest) * layers) - 1);
  const look = (o: { cut?: number; supports?: boolean; xray?: boolean; aim?: Omit<Aim, "n"> }) => {
    setCut(o.cut ?? OFF);
    setTop(OFF);
    setSupports(o.supports ?? true);
    setXray(o.xray ?? false);
    setPrinting(false);
    setPlaying(false);
    setAim((a) => ({ n: a.n + 1, ...(o.aim ?? HOME) }));
  };
  const print = () => {
    look({ aim: { azimuth: -51, elevation: 12, hang: true } });
    setTop(session!.settings.layer);
    setPrinting(true);
    setPlaying(true);
  };
  useEffect(() => {
    if (!playing) return;
    // A impressão inteira em cerca de 30 segundos.
    const t = setInterval(() => setTop((v) => Math.min(tallest, v + tallest / 150)), 200);
    return () => clearInterval(t);
  }, [playing, tallest]);
  useEffect(() => { if (playing && top >= tallest) setPlaying(false); }, [playing, top, tallest]);
  const spent = (n: number) => { const [base, normal] = session!.times, b = Math.min(n, session!.settings.bottom_layers); return b * base + (n - b) * normal; };

  const holes = () => {
    const m = models.find((m) => m.report?.holes.length);
    const [x, y, z] = m?.report?.holes[0].axis ?? [0.2, -0.3, -1];
    const deg = 180 / Math.PI;
    look({ supports: false, aim: { azimuth: Math.atan2(y, x) * deg + (m?.angle ?? 0), elevation: Math.atan2(z, Math.hypot(x, y)) * deg } });
  };

  return (
    <div className={page ? "app solo" : "app"}>
      <main>
        {!page && (
          <header>
            <nav>
              <button aria-pressed={tab === "modelo"} onClick={() => setTab("modelo")}>Modelo</button>
              <button aria-pressed={tab === "projetos"} onClick={() => setTab("projetos")}>Projetos</button>
            </nav>
            <h2>{session?.project}</h2>
            <button className="main" disabled={!models.length} onClick={() => setPrinter(true)}>Imprimir</button>
          </header>
        )}
        {printer && session && <Print session={session} onClose={() => setPrinter(false)} />}
        <div className="stagebox">
        {tab === "projetos" && <Projects session={session} onOpen={() => { setTab("modelo"); reload.current(); }} />}
        <div className="scene">
        <Viewer models={models} cut={cut} height={top} supports={supports} xray={xray} resin={printing && top < tallest ? top : null} ghost={printing && top < tallest} rulers={rulers} point={point} onPick={setPoint} aim={aim} />
        {error && <p className="error" role="alert">{error}</p>}
        {loading && !models.length && <div className="empty" role="status"><h1>Abrindo {session?.project ?? "o modelo"}…</h1></div>}
        {!models.length && !error && !loading && <div className="empty"><h1>{session?.project ? `${session.project} está vazio` : "Peça um modelo ao Claude"}</h1><p>Arraste um STL para o terminal e diga o que quer fazer. O resultado aparece aqui.</p></div>}
        {session && models.length > 0 && (
          <>
            <ul>{models.map((m) => <Facts key={m.id} m={m} lh={session.settings.layer} />)}</ul>
            <Layer session={session} layer={layer} />
            {point && (
              <div className="point" role="status">
                <b>X {num(point.x)}</b><b>Y {num(point.y)}</b><b>Z {num(point.z)} mm</b>
                {!page && <button onClick={() => term.write(`(ponto na mesa: x=${point.x.toFixed(1)} y=${point.y.toFixed(1)} z=${point.z.toFixed(1)} mm, em ${point.name.replace(/\p{Cc}/gu, "")}) `)}>Pôr no terminal</button>}
                <button onClick={() => setPoint(null)} aria-label="Limpar ponto">×</button>
              </div>
            )}
          </>
        )}
        </div>
        {session && models.length > 0 && (
            <div className="bar">
              <div className="views">
                <button onClick={() => look({})}>Inteiro</button>
                <button onClick={() => look({ cut: 0 })}>Corte</button>
                <button onClick={holes}>Furos</button>
                <button onClick={() => look({ supports: false, xray: true })}>Estrutura</button>
                <button onClick={print}>Impressão</button>
                {printing && top < tallest && <button onClick={() => setPlaying((p) => !p)}>{playing ? "Pausar" : "Continuar"}</button>}
                <label><input type="checkbox" checked={supports} onChange={(e) => setSupports(e.target.checked)} />Suportes</label>
                <label><input type="checkbox" checked={rulers} onChange={(e) => setRulers(e.target.checked)} />Medidas</label>
              </div>
              <p className="stage">Camada {layer + 1} de {layers}, {clock(spent(layer + 1))} de {clock(spent(layers))}{printing && <b>{stage(session, layer + 1, layers)}</b>}</p>
              <label>Corte<input type="range" min={-PLATE.x / 2} max={PLATE.x / 2} step={0.1} value={Math.min(cut, PLATE.x / 2)} onChange={(e) => setCut(+e.target.value >= PLATE.x / 2 - 0.1 ? OFF : +e.target.value)} /></label>
              <label>Altura<input type="range" min={0.1} max={tallest} step={0.05} value={Math.min(top, tallest)} onChange={(e) => setTop(+e.target.value >= tallest - 0.05 ? OFF : +e.target.value)} /></label>
            </div>
        )}
        </div>
      </main>
      {!page && <aside><Terminal /></aside>}
    </div>
  );
}

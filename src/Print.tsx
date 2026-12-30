import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import { app, type Screen } from "./api";

export default function Print({ session, onClose }: { session: Screen; onClose: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  const [id, setId] = useState<number | null>(null);
  const [version, setVersion] = useState(3);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [done, setDone] = useState<{ path: string; text: string } | null>(null);
  useEffect(() => box.current!.showModal(), []);
  const { models, settings: c } = session;
  const num = (v: number) => v.toLocaleString("pt-BR", { maximumFractionDigits: 2 });

  const go = async () => {
    setError("");
    setDone(null);
    const name = models.find((m) => m.id === id)?.name ?? session.project ?? models[0].name;
    try {
      const path = await save({ title: "Onde salvar o arquivo da impressora", defaultPath: `${name}.ctb`, filters: [{ name: "CTB", extensions: ["ctb"] }] });
      if (!path) return;
      setBusy(true);
      const text = await app.print(path, id, version);
      setDone({ path, text: text.replace(/^\[.*?\] /, "").replace(`${path} `, "") });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog ref={box} onClose={onClose} onCancel={(e) => busy && e.preventDefault()}>
      <h2>Imprimir</h2>
      {models.length > 1 && (
        <fieldset disabled={busy}>
          <legend>O que vai no arquivo</legend>
          <label><input type="radio" name="o" checked={id === null} onChange={() => setId(null)} />A mesa inteira</label>
          {models.map((m) => <label key={m.id}><input type="radio" name="o" checked={id === m.id} onChange={() => setId(m.id)} />Só {m.name}</label>)}
        </fieldset>
      )}
      <fieldset disabled={busy}>
        <legend>Formato</legend>
        <label><input type="radio" name="v" checked={version === 3} onChange={() => setVersion(3)} />CTB v3</label>
        <label><input type="radio" name="v" checked={version === 2} onChange={() => setVersion(2)} />CTB v2, se a impressora recusar o v3</label>
      </fieldset>
      <p>Luz de {num(c.exposure)} s por camada e {num(c.bottom_exposure)} s nas {c.bottom_layers} primeiras. Confira com o rótulo da sua resina; para mudar, peça ao Claude.</p>
      {error && <p className="warn" role="alert">{error}</p>}
      {done && <p className="done" role="status"><b>Salvo em {done.path}</b>{done.text}{done.path.startsWith("/Volumes/") && " Ejete o pendrive antes de tirar."}</p>}
      <div className="row">
        <button onClick={() => box.current!.close()} disabled={busy}>Fechar</button>
        {done && <button onClick={() => app.revealFile(done.path).catch((e) => setError(String(e)))}>Mostrar arquivo</button>}
        <button className="main" onClick={go} disabled={busy}>{busy ? "Fatiando…" : "Escolher onde salvar"}</button>
      </div>
    </dialog>
  );
}

import { useEffect, useState } from "react";
import { app, type Project, type Screen } from "./api";

const day = (s: number) => new Date(s * 1000).toLocaleDateString("pt-BR", { day: "numeric", month: "short" });

export default function Projects({ session, onOpen }: { session: Screen | null; onOpen: () => void }) {
  const [list, setList] = useState<Project[] | null>(null);
  const [error, setError] = useState("");
  // A sessão muda a cada comando do Claude; a lista acompanha.
  useEffect(() => { app.projects().then(setList, (e) => setError(String(e))); }, [session]);
  const open = (name: string) => app.open(name).then(onOpen, (e) => setError(String(e)));
  return (
    <section className="projects">
      {error && <p className="warn" role="alert">{error}</p>}
      {list?.length === 0 && <p>Nenhum projeto ainda. Arraste um STL para o terminal e peça ao Claude para abrir.</p>}
      <div className="cards">
        {list?.map((p) => (
          <article key={p.name} className={p.current ? "on" : ""}>
            <button className="card" onClick={() => open(p.name)} aria-current={p.current}>
              {p.cover ? <img src={p.cover} alt="" /> : <span className="blank">Sem modelo</span>}
              <b>{p.name}</b>
              <span>{p.models.join(", ") || "Mesa vazia"}</span>
            </button>
            <footer>
              <span>{p.files.length} {p.files.length === 1 ? "arquivo" : "arquivos"}, {day(p.modified)}</span>
              <button onClick={() => app.revealProject(p.name).catch((e) => setError(String(e)))}>Abrir pasta</button>
            </footer>
          </article>
        ))}
      </div>
    </section>
  );
}

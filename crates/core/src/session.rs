//! Sessão compartilhada em disco. A CLI escreve; o visualizador só lê.
use crate::{ctb, hollow::{self, Hollow, Params, Report}, islands::{self, Island}, library::{self, Library}, mesh::{self, Tri}, page, render::{self, Part, View}, slicer::*, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Arc, time::SystemTime};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Model {
    pub id: u32, pub name: String, pub path: PathBuf, pub size: [f32; 3], pub triangles: usize, pub body: usize, pub supports: usize,
    pub body_ml: f64, pub open_edges: usize, pub angle: f32, pub x: f32, pub y: f32,
    pub hollow: Option<Params>, pub report: Option<Report>, pub islands: Option<Vec<Island>>,
}
impl Model {
    fn footprint(&self) -> [f32; 2] {
        let (s, c) = self.angle.to_radians().sin_cos();
        [self.size[0] * c.abs() + self.size[1] * s.abs(), self.size[0] * s.abs() + self.size[1] * c.abs()]
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session { pub revision: u64, pub next: u32, pub models: Vec<Model>, pub settings: Settings, pub view: View, pub view_revision: u64, pub message: String }

/// Sessão do projeto aberto, ou a de `RESINA_SESSAO`.
pub fn path() -> PathBuf {
    std::env::var_os("RESINA_SESSAO").map(PathBuf::from).unwrap_or_else(|| Library::default().session())
}
/// Pasta do repositório, onde o Claude encontra as skills e guarda scripts e páginas.
pub fn project() -> PathBuf {
    let p = std::env::var_os("RESINA_PROJETO").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    p.canonicalize().unwrap_or_else(|_| library::data_dir())
}
impl Session {
    /// O que a tela precisa: a sessão mais o tempo por camada, em segundos.
    pub fn screen(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        let c = &self.settings;
        v["times"] = serde_json::json!([c.bottom_exposure + c.light_off(true), c.exposure + c.light_off(false)]);
        v
    }
    pub fn load(p: &Path) -> Result<Self> {
        match std::fs::read(p) {
            Ok(d) => {
                let mut s: Self = serde_json::from_slice(&d).map_err(|e| format!("Sessão corrompida em {}: {e}", p.display()))?;
                if let Some(d) = library::folder(p) { for m in &mut s.models { m.path = d.join(&m.path); } }
                Ok(s)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("Não consegui ler a sessão: {e}")),
        }
    }
    fn save(&mut self, p: &Path) -> Result<()> {
        self.revision += 1;
        if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
        // Caminhos relativos: a pasta do projeto pode mudar de lugar ou de nome.
        let mut disk = self.clone();
        if let Some(d) = library::folder(p) { for m in &mut disk.models { if let Ok(r) = m.path.strip_prefix(&d) { m.path = r.into(); } } }
        write_file(p, &serde_json::to_vec_pretty(&disk).map_err(|e| e.to_string())?)
    }
    fn model(&mut self, id: u32) -> Result<&mut Model> { self.models.iter_mut().find(|m| m.id == id).ok_or_else(|| format!("Não há modelo com id {id}. Use `estado` para ver os ids.")) }
    fn arrange(&mut self, pr: &Printer) {
        const GAP: f32 = 3.0;
        for m in &mut self.models { m.angle = if (m.size[0] >= m.size[1]) == (m.size[0].max(m.size[1]) <= pr.size[0]) { 0.0 } else { 90.0 }; }
        let total: f32 = self.models.iter().map(|m| m.footprint()[1] + GAP).sum::<f32>() - GAP;
        let mut y = -total / 2.0;
        for m in &mut self.models { let h = m.footprint()[1]; (m.x, m.y) = (0.0, y + h / 2.0); y += h + GAP; }
    }
}

/// Grava ao lado e renomeia: um erro no meio não deixa arquivo pela metade.
pub fn write_file(p: &Path, d: &[u8]) -> Result<()> {
    let tmp = p.with_extension(format!("{}.parcial", std::process::id()));
    std::fs::write(&tmp, d).and_then(|_| std::fs::File::open(&tmp)?.sync_all()).and_then(|_| std::fs::rename(&tmp, p))
        .map_err(|e| { let _ = std::fs::remove_file(&tmp); format!("Não consegui gravar {}: {e}", p.display()) })
}

type Stamp = (PathBuf, Option<SystemTime>, u64);
type Loaded = (Arc<Vec<Tri>>, usize, usize);
/// Carrega e escava sob demanda, guardando o resultado em memória.
#[derive(Default)]
pub struct Cache { tris: HashMap<Stamp, Loaded>, hollow: HashMap<(Stamp, [u32; 2]), Arc<Hollow>> }
impl Cache {
    fn stamp(p: &Path) -> Result<Stamp> { let m = std::fs::metadata(p).map_err(|e| format!("Não consegui abrir {}: {e}", p.display()))?; Ok((p.into(), m.modified().ok(), m.len())) }
    pub fn load(&mut self, p: &Path) -> Result<Loaded> {
        let k = Self::stamp(p)?;
        if let Some(v) = self.tris.get(&k) { return Ok(v.clone()); }
        let mut t = mesh::load_stl(p)?;
        mesh::center_on_plate(&mut t);
        let (b, n) = mesh::split_body(&mut t);
        Ok(self.tris.entry(k).or_insert((Arc::new(t), b, n)).clone())
    }
    pub fn hollow(&mut self, p: &Path, q: Params) -> Result<Arc<Hollow>> {
        let k = (Self::stamp(p)?, [q.wall.to_bits(), q.hole.to_bits()]);
        if let Some(v) = self.hollow.get(&k) { return Ok(v.clone()); }
        let (t, b, _) = self.load(p)?;
        let h = Arc::new(hollow::hollow(&t[..b], &t[b..], q)?);
        self.hollow.insert(k, h.clone());
        Ok(h)
    }
    pub fn keep(&mut self, s: &Session) {
        self.tris.retain(|k, _| s.models.iter().any(|m| m.path == k.0));
        self.hollow.retain(|k, _| s.models.iter().any(|m| m.path == k.0 .0 && m.hollow.is_some_and(|q| [q.wall.to_bits(), q.hole.to_bits()] == k.1)));
    }
    pub fn ready(&mut self, m: &Model) -> Result<Ready> {
        let (tris, body, _) = self.load(&m.path)?;
        Ok(Ready { tris, body, hollow: m.hollow.map(|q| self.hollow(&m.path, q)).transpose()?, angle: m.angle, offset: [m.x, m.y] })
    }
}
#[derive(Clone)]
pub struct Ready { pub tris: Arc<Vec<Tri>>, pub body: usize, pub hollow: Option<Arc<Hollow>>, pub angle: f32, pub offset: [f32; 2] }
impl Ready { pub fn item(&self) -> Item<'_> { Item { tris: &self.tris, hollow: self.hollow.as_deref(), angle: self.angle, offset: self.offset } } }

/// Camada reduzida 4x (405 x 640 na Mars 2 Pro).
pub fn layer_image(r: &[Ready], lh: f32, layer: usize) -> Result<(u32, u32, Vec<u8>)> {
    let it: Vec<Item> = r.iter().map(Ready::item).collect();
    let p = Printer::mars_2_pro();
    let job = Job::new(&it, &p, lh)?;
    if layer >= job.layers { return Err(format!("A última camada é a {}.", job.layers)); }
    let img = job.layer(layer);
    let [w, h] = p.res.map(|v| v as usize);
    let d = (0..h / 4 * (w / 4)).map(|i| { let (x, y) = (i % (w / 4) * 4, i / (w / 4) * 4); ((0..16).map(|k| img[(y + k / 4) * w + x + k % 4] as u32).sum::<u32>() / 16) as u8 }).collect();
    Ok((w as u32 / 4, h as u32 / 4, d))
}

pub struct Output { pub text: String, pub png: Option<Vec<u8>> }
impl From<String> for Output { fn from(text: String) -> Self { Output { text, png: None } } }

/// Parâmetro: nome, tipo, obrigatório, descrição.
type Param = (&'static str, &'static str, bool, &'static str);
pub const TOOLS: &[(&str, &str, &[Param])] = &[
    ("estado", "Mostra modelos na mesa, posições, escavação e ajustes de impressão.", &[]),
    ("projetos", "Lista os projetos e marca o que está aberto.", &[]),
    ("criar_projeto", "Cria uma pasta em modelos/, com as subpastas stl e impressao, e passa a trabalhar nela.", &[("nome", "string", true, "Nome da pasta")]),
    ("abrir_projeto", "Troca o projeto aberto, também na tela do usuário.", &[("nome", "string", true, "Nome da pasta")]),
    ("abrir_modelo", "Copia um STL para a pasta do projeto, abre e organiza a mesa. Prefira STL já com suportes: esta ferramenta não cria suportes. Avisa se a malha está aberta.", &[("caminho", "string", true, "Caminho do .stl. Sem projeto aberto, cria um com o nome do arquivo")]),
    ("remover_modelo", "Tira um modelo da mesa. Não apaga o arquivo.", &[("id", "integer", true, "Id do modelo")]),
    ("posicionar", "Move ou gira um modelo. X vai de -41 a 41 e Y de -65 a 65, a partir do centro.", &[("id", "integer", true, "Id do modelo"), ("x", "number", false, "mm"), ("y", "number", false, "mm"), ("giro", "number", false, "Graus em torno do eixo vertical")]),
    ("organizar", "Distribui os modelos na mesa com 3 mm entre eles.", &[]),
    ("checar_apoio", "Lista regiões que começariam a imprimir no ar, com posição e área. Mostra em vermelho no visualizador.", &[("id", "integer", true, "Id do modelo")]),
    ("escavar", "Deixa o modelo oco, com dois furos no fundo plano e pilares internos, e simula quanta resina fica presa em três posições. Precisa de fundo plano.", &[("id", "integer", true, "Id do modelo"), ("parede", "number", false, "mm, padrão 2"), ("furo", "number", false, "Diâmetro em mm, padrão 3.5")]),
    ("desfazer_escavacao", "Volta o modelo a maciço.", &[("id", "integer", true, "Id do modelo")]),
    ("ajustar_impressao", "Muda os parâmetros de impressão. A exposição depende da resina: confirme com o usuário antes de fatiar.", &[("camada", "number", false, "mm"), ("exposicao", "number", false, "s"), ("exposicao_base", "number", false, "s"), ("camadas_base", "integer", false, ""), ("elevacao", "number", false, "mm"), ("subida", "number", false, "mm/min"), ("subida_base", "number", false, "mm/min"), ("descida", "number", false, "mm/min"), ("espera", "number", false, "s"), ("densidade", "number", false, "g/ml")]),
    ("mostrar", "Muda a vista no visualizador do usuário e devolve a mesma imagem. Laranja é resina cortada; creme é a cavidade.", &[("azimute", "number", false, "Graus em volta da peça, padrão -51"), ("elevacao", "number", false, "Graus acima da mesa; negativo olha por baixo. Padrão 24"), ("corte", "number", false, "Esconde tudo com X acima deste valor em mm. Sem ele, não corta"), ("altura", "number", false, "Esconde tudo acima desta altura em mm"), ("suportes", "boolean", false, "Mostrar suportes, padrão true")]),
    ("ver_camada", "Devolve a imagem de uma camada, como a impressora vai expor.", &[("camada", "integer", true, "Número da camada, a partir de 1")]),
    ("pagina", "Gera um HTML único da mesa atual, que abre em qualquer navegador: 3D, corte, furos, estrutura e simulação da impressão.", &[("caminho", "string", false, "Destino .html. Padrão: <projeto>.html na pasta do projeto"), ("sobrescrever", "boolean", false, "Necessário se o caminho informado já existe")]),
    ("fatiar", "Fatia a mesa e grava o CTB para a ELEGOO Mars 2 Pro, conferindo o arquivo gravado.", &[("caminho", "string", false, "Destino .ctb. Padrão: impressao/<nome>.ctb no projeto"), ("id", "integer", false, "Só este modelo. Sem ele, fatia a mesa inteira"), ("versao", "integer", false, "3 (padrão) ou 2, para firmware antigo"), ("sobrescrever", "boolean", false, "Necessário se o arquivo já existe")]),
    ("converter_ctb", "Regrava um CTB v4/v5 em v3 ou v2 sem mudar as camadas, para impressoras que recusam o formato novo.", &[("entrada", "string", true, "CTB original"), ("saida", "string", true, "Destino .ctb"), ("versao", "integer", false, "3 (padrão) ou 2"), ("sobrescrever", "boolean", false, "Necessário se o destino já existe")]),
    ("conferir_ctb", "Decodifica todas as camadas de um CTB e mostra versão, tempos e volume.", &[("caminho", "string", true, "Arquivo .ctb")]),
];

struct Args<'a>(&'a Value);
impl Args<'_> {
    fn num(&self, k: &str) -> Result<Option<f32>> { match self.0.get(k) { None | Some(Value::Null) => Ok(None), Some(v) => v.as_f64().map(|v| Some(v as f32)).ok_or_else(|| format!("`{k}` deve ser um número.")) } }
    fn int(&self, k: &str) -> Result<Option<u32>> { match self.0.get(k) { None | Some(Value::Null) => Ok(None), Some(v) => v.as_u64().and_then(|v| u32::try_from(v).ok()).map(Some).ok_or_else(|| format!("`{k}` deve ser um inteiro positivo.")) } }
    fn flag(&self, k: &str, d: bool) -> Result<bool> { match self.0.get(k) { None | Some(Value::Null) => Ok(d), Some(v) => v.as_bool().ok_or_else(|| format!("`{k}` deve ser true ou false.")) } }
    fn id(&self) -> Result<u32> { self.int("id")?.ok_or_else(|| "Falta `id`.".into()) }
    fn path(&self, k: &str) -> Result<PathBuf> { self.0.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(PathBuf::from).ok_or_else(|| format!("Falta `{k}`.")) }
    fn target(&self, k: &str, ext: &str) -> Result<PathBuf> {
        let p = self.path(k)?;
        if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) { return Err(format!("O destino precisa terminar em .{ext}.")); }
        if p.exists() && !self.flag("sobrescrever", false)? { return Err(format!("{} já existe. Confirme com o usuário e use sobrescrever=true, ou escolha outro nome.", p.display())); }
        Ok(p)
    }
}
fn hms(s: u32) -> String { format!("{}h{:02}", s / 3600, s % 3600 / 60) }
fn describe(r: &Report) -> String {
    let d: Vec<String> = r.drain.iter().map(|d| format!("{}: {:.1} ml", d.pose, d.trapped_ml)).collect();
    format!("oco: de {:.1} para {:.1} ml, parede mínima {:.2} mm, {} furos, {} pilares. Resina presa: {}", r.before_ml, r.after_ml, r.min_wall, r.holes.len(), r.pillars.len(), d.join("; "))
}

pub struct Engine { pub file: PathBuf, pub cache: Cache, pub library: Option<Library> }
impl Engine {
    /// Uma sessão avulsa, sem projetos.
    pub fn new(file: PathBuf) -> Self { Engine { file, cache: Cache::default(), library: None } }
    pub fn with(library: Library) -> Self { Engine { file: library.session(), cache: Cache::default(), library: Some(library) } }
    pub fn current() -> Self { if std::env::var_os("RESINA_SESSAO").is_some() { Self::new(path()) } else { Self::with(Library::default()) } }

    fn projects(&mut self, tool: &str, a: &Args) -> Result<Output> {
        let l = self.library.as_ref().ok_or("RESINA_SESSAO está definida: esta sessão não usa projetos.")?;
        if tool == "projetos" {
            let v: Vec<String> = l.list().iter().map(|p| format!("{} {}: {} ({})", if p.current { "*" } else { " " }, p.name, if p.models.is_empty() { "vazio".into() } else { p.models.join(", ") }, p.path.display())).collect();
            return Ok(if v.is_empty() { "Nenhum projeto ainda.".to_string() } else { v.join("\n") }.into());
        }
        let name = a.path("nome")?.to_string_lossy().into_owned();
        self.file = if tool == "criar_projeto" { l.create(&name)? } else { l.open(&name)? };
        Ok(format!("Projeto aberto: {name}, em {}", library::folder(&self.file).unwrap_or_default().display()).into())
    }

    pub fn call(&mut self, tool: &str, args: &Value) -> Result<Output> {
        let known = TOOLS.iter().find(|t| t.0 == tool).ok_or_else(|| format!("Comando desconhecido: {tool}"))?;
        if let Some(k) = args.as_object().into_iter().flat_map(|o| o.keys()).find(|k| !known.2.iter().any(|p| p.0 == **k)) { return Err(format!("`{tool}` não tem o parâmetro `{k}`.")); }
        let a = Args(args);
        if ["projetos", "criar_projeto", "abrir_projeto"].contains(&tool) { return self.projects(tool, &a); }
        if tool == "abrir_modelo" && library::folder(&self.file).is_none() {
            if let Some(l) = &self.library {
                let p = a.path("caminho")?;
                if !p.is_file() { return Err(format!("Não achei o arquivo {}.", p.display())); }
                self.file = l.create_unique(&p.file_stem().unwrap_or_default().to_string_lossy())?;
            }
        }
        let folder = library::folder(&self.file);
        // Comandos em paralelo esperam a vez, senão um apagaria a edição do outro.
        if let Some(d) = self.file.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
        let lock = std::fs::File::create(self.file.with_extension("trava")).map_err(|e| e.to_string())?;
        lock.lock().map_err(|e| e.to_string())?;
        let mut s = Session::load(&self.file)?;
        let pr = Printer::mars_2_pro();
        let mut changed = true;
        let out: Output = match tool {
            "estado" => { changed = false; self.status(&s, &pr).into() }
            "abrir_modelo" => {
                let p = a.path("caminho")?.canonicalize().map_err(|e| format!("Não achei o arquivo: {e}"))?;
                let (t, body, parts) = self.cache.load(&p)?;
                let p = match &folder { Some(d) => library::bring(&p, d)?, None => p };
                let size = mesh::bounds(&t).size();
                s.next += 1;
                let m = Model { id: s.next, name: p.file_stem().unwrap_or_default().to_string_lossy().into(), path: p, size, triangles: t.len(), body, supports: parts - 1, body_ml: mesh::volume(&t[..body]).abs() / 1000.0, open_edges: mesh::open_edges(&t), angle: 0.0, x: 0.0, y: 0.0, hollow: None, report: None, islands: None };
                s.models.push(m);
                s.arrange(&pr);
                self.status(&s, &pr).into()
            }
            "remover_modelo" => { let id = a.id()?; let n = s.model(id)?.name.clone(); s.models.retain(|m| m.id != id); format!("{n} saiu da mesa.").into() }
            "posicionar" => {
                let (x, y, g) = (a.num("x")?, a.num("y")?, a.num("giro")?);
                let m = s.model(a.id()?)?;
                (m.x, m.y, m.angle) = (x.unwrap_or(m.x), y.unwrap_or(m.y), g.unwrap_or(m.angle));
                self.status(&s, &pr).into()
            }
            "organizar" => { s.arrange(&pr); self.status(&s, &pr).into() }
            "checar_apoio" => {
                let m = s.model(a.id()?)?;
                let v = islands::find(&self.cache.load(&m.path)?.0, 0.1);
                let list: Vec<String> = v.iter().take(30).map(|i| format!("z {:.1} mm, x {:.1}, y {:.1}: {:.2} mm²", i.pos[2], i.pos[0], i.pos[1], i.area)).collect();
                let t = format!("{}: {} pontos sem apoio.\n{}", m.name, v.len(), list.join("\n"));
                m.islands = Some(v);
                t.into()
            }
            "escavar" => {
                let q = Params { wall: a.num("parede")?.unwrap_or(2.0), hole: a.num("furo")?.unwrap_or(3.5) };
                let m = s.model(a.id()?)?;
                let h = self.cache.hollow(&m.path, q)?;
                (m.hollow, m.report) = (Some(q), Some(h.report.clone()));
                format!("{} {}", m.name, describe(&h.report)).into()
            }
            "desfazer_escavacao" => { let m = s.model(a.id()?)?; (m.hollow, m.report) = (None, None); format!("{} voltou a maciço.", m.name).into() }
            "ajustar_impressao" => {
                let c = &mut s.settings;
                for (k, v) in [("camada", &mut c.layer), ("exposicao", &mut c.exposure), ("exposicao_base", &mut c.bottom_exposure), ("elevacao", &mut c.lift), ("subida", &mut c.lift_speed), ("subida_base", &mut c.bottom_lift_speed), ("descida", &mut c.retract_speed), ("espera", &mut c.rest), ("densidade", &mut c.density)] {
                    if let Some(n) = a.num(k)? { *v = n; }
                }
                if let Some(n) = a.int("camadas_base")? { c.bottom_layers = n; }
                c.check()?;
                self.status(&s, &pr).into()
            }
            "mostrar" => {
                if s.models.is_empty() { return Err("A mesa está vazia.".into()); }
                let d = View::default();
                s.view = View { azimuth: a.num("azimute")?.unwrap_or(d.azimuth), elevation: a.num("elevacao")?.unwrap_or(d.elevation).clamp(-90.0, 90.0), cut: a.num("corte")?, top: a.num("altura")?, supports: a.flag("suportes", true)? };
                s.view_revision += 1;
                let r = self.ready(&s)?;
                let cav: Vec<Option<Vec<Tri>>> = r.iter().map(|r| r.hollow.as_ref().map(|h| h.surface())).collect();
                let mut parts = vec![];
                for (r, c) in r.iter().zip(&cav) {
                    parts.push(Part { tris: if s.view.supports { &r.tris } else { &r.tris[..r.body] }, angle: r.angle, offset: r.offset, hollow: r.hollow.as_deref(), cavity: false });
                    if let Some(c) = c { parts.push(Part { tris: c, angle: r.angle, offset: r.offset, hollow: None, cavity: true }); }
                }
                let px = render::render(&parts, &s.view, 1000, 750);
                Output { text: "Vista atualizada no visualizador.".into(), png: Some(render::png(1000, 750, png::ColorType::Rgb, px.as_flattened())?) }
            }
            "ver_camada" => {
                changed = false;
                let n = a.int("camada")?.filter(|n| *n > 0).ok_or("`camada` começa em 1.")?;
                let (w, h, d) = layer_image(&self.ready(&s)?, s.settings.layer, n as usize - 1)?;
                let lit = d.iter().filter(|v| **v > 0).count();
                Output { text: format!("Camada {n}, a {:.2} mm. {:.1}% da tela acesa.", n as f32 * s.settings.layer, lit as f32 * 100.0 / d.len() as f32), png: Some(render::png(w, h, png::ColorType::Grayscale, &d)?) }
            }
            "pagina" => {
                changed = false;
                let first = s.models.first().ok_or("A mesa está vazia.")?;
                let p = match (&folder, args.get("caminho")) {
                    (_, Some(_)) => a.target("caminho", "html")?,
                    (Some(d), _) => d.join(format!("{}.html", d.file_name().unwrap_or_default().to_string_lossy())),
                    _ => self.file.with_file_name(format!("{}.html", first.name)),
                };
                let d = page::build(&s, &self.ready(&s)?)?;
                write_file(&p, &d)?;
                format!("Página gravada em {} ({:.1} MB). Ela contém o modelo 3D: só publique com permissão do autor.", p.display(), d.len() as f32 / 1e6).into()
            }
            "fatiar" => {
                let id = a.int("id")?;
                let args = match (&folder, args.get("caminho")) {
                    (Some(d), None | Some(Value::Null)) => {
                        let name = match id { Some(id) => s.model(id)?.name.clone(), None => d.file_name().unwrap_or_default().to_string_lossy().into_owned() };
                        let mut v = args.clone();
                        v["caminho"] = d.join(library::PRINTS).join(format!("{name}.ctb")).to_string_lossy().into();
                        std::fs::create_dir_all(d.join(library::PRINTS)).map_err(|e| e.to_string())?;
                        v
                    }
                    _ => args.clone(),
                };
                let p = Args(&args).target("caminho", "ctb")?;
                if let Some(id) = id { s.model(id)?; s.models.retain(|m| m.id == id); }
                changed = false;
                let r = self.ready(&s)?;
                let it: Vec<Item> = r.iter().map(Ready::item).collect();
                let v = a.int("versao")?.unwrap_or(3);
                let (d, sum) = Job::new(&it, &pr, s.settings.layer)?.export(&s.settings, v, |w, h| render::thumbnail(&it, w, h), |_, _| {})?;
                check_and_save(&p, &d)?;
                format!("{} gravado e conferido (CTB v{v}): {} camadas, {:.1} ml, {:.1} g, cerca de {}. Exposição {} s, base {} s em {} camadas.", p.display(), sum.layers, sum.ml, sum.grams, hms(sum.seconds), s.settings.exposure, s.settings.bottom_exposure, s.settings.bottom_layers).into()
            }
            "converter_ctb" => {
                changed = false;
                let (i, o, v) = (a.path("entrada")?, a.target("saida", "ctb")?, a.int("versao")?.unwrap_or(3));
                if o.canonicalize().ok().is_some_and(|x| Some(x) == i.canonicalize().ok()) { return Err("A saída não pode ser o próprio arquivo de entrada.".into()); }
                check_and_save(&o, &ctb::convert(&std::fs::read(&i).map_err(|e| format!("Não consegui ler {}: {e}", i.display()))?, v)?)?;
                format!("{} gravado em CTB v{v}, com as mesmas camadas.", o.display()).into()
            }
            "conferir_ctb" => {
                changed = false;
                let p = a.path("caminho")?;
                let c = ctb::read(&std::fs::read(&p).map_err(|e| format!("Não consegui ler {}: {e}", p.display()))?)?;
                format!("CTB v{} íntegro, {}: {} camadas de {} mm, {} x {} pixels, exposição {} s, base {} s em {} camadas, {:.1} ml.", c.version, c.printer.name, c.layers.len(), c.settings.layer, c.printer.res[0], c.printer.res[1], c.settings.exposure, c.settings.bottom_exposure, c.settings.bottom_layers, c.verify()?).into()
            }
            _ => unreachable!(),
        };
        if changed {
            if tool != "mostrar" { s.message = out.text.lines().next().unwrap_or_default().into(); }
            self.cache.keep(&s);
            s.save(&self.file)?;
            if ["abrir_modelo", "remover_modelo", "escavar", "desfazer_escavacao"].contains(&tool) { self.cover(&s)?; }
        }
        // O usuário pode trocar de projeto na tela: cada resposta diz onde a edição caiu.
        Ok(match &folder { Some(d) => Output { text: format!("[{}] {}", d.file_name().unwrap_or_default().to_string_lossy(), out.text), png: out.png }, None => out })
    }

    pub fn ready(&mut self, s: &Session) -> Result<Vec<Ready>> { s.models.iter().map(|m| self.cache.ready(m)).collect() }

    /// Miniatura da aba Projetos.
    fn cover(&mut self, s: &Session) -> Result<()> {
        let p = self.file.with_file_name("capa.png");
        if s.models.is_empty() { let _ = std::fs::remove_file(p); return Ok(()); }
        let r = self.ready(s)?;
        let parts: Vec<Part> = r.iter().map(|r| Part { tris: &r.tris[..r.body], angle: r.angle, offset: r.offset, hollow: None, cavity: false }).collect();
        write_file(&p, &render::png(400, 300, png::ColorType::Rgb, render::render(&parts, &View::default(), 400, 300).as_flattened())?)
    }

    fn status(&self, s: &Session, pr: &Printer) -> String {
        if s.models.is_empty() { return "A mesa está vazia. Abra um STL com `abrir_modelo`.".into(); }
        let mut o = vec![format!("{} modelo(s) na mesa da {}.", s.models.len(), pr.name)];
        for m in &s.models {
            let f = m.footprint();
            o.push(format!("[{}] {}: {:.1} x {:.1} x {:.1} mm em x {:.1}, y {:.1}, giro {}°; {} peças de suporte; modelo com {:.1} ml", m.id, m.name, f[0], f[1], m.size[2], m.x, m.y, m.angle, m.supports, m.body_ml));
            if let Some(r) = &m.report { o.push(format!("    {}", describe(r))); }
            if m.open_edges > 50 { o.push(format!("    ATENÇÃO: malha aberta ({} arestas). Pode fatiar errado: repare o STL ou confira as camadas.", m.open_edges)); }
            if m.supports == 0 { o.push("    ATENÇÃO: sem suportes. Use checar_apoio antes de fatiar.".into()); }
            if m.x.abs() + f[0] / 2.0 > pr.size[0] / 2.0 || m.y.abs() + f[1] / 2.0 > pr.size[1] / 2.0 || m.size[2] > pr.size[2] { o.push("    ATENÇÃO: não cabe na mesa.".into()); }
        }
        let c = &s.settings;
        o.push(format!("Impressão: camada {} mm, exposição {} s, base {} s em {} camadas, elevação {} mm, espera {} s.", c.layer, c.exposure, c.bottom_exposure, c.bottom_layers, c.lift, c.rest));
        o.join("\n")
    }
}

fn check_and_save(p: &Path, d: &[u8]) -> Result<()> {
    ctb::read(d)?.verify()?;
    write_file(p, d)?;
    if std::fs::read(p).map_err(|e| e.to_string())? != d { return Err("O arquivo gravado não confere. Tente outro disco.".into()); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fluxo_completo() {
        let dir = std::env::temp_dir().join(format!("resina-teste-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (stl, ctb) = (dir.join("caixa.stl"), dir.join("caixa.ctb"));
        let t = mesh::cuboid([0.0; 3], [30.0, 30.0, 20.0]);
        let mut d = vec![0u8; 80];
        d.extend((t.len() as u32).to_le_bytes());
        for f in &t { d.extend([0; 12]); for v in f.iter().flatten() { d.extend(v.to_le_bytes()); } d.extend([0; 2]); }
        std::fs::write(&stl, d).unwrap();
        let file = dir.join("sessao.json");
        // Um motor novo por chamada, como na CLI.
        let call = &|n: &str, a: Value| Engine::new(file.clone()).call(n, &a);
        call("abrir_modelo", json!({ "caminho": stl })).unwrap();
        call("escavar", json!({ "id": 1 })).unwrap();
        assert!(call("mostrar", json!({ "corte": 0 })).unwrap().png.unwrap().starts_with(b"\x89PNG"));
        call("ver_camada", json!({ "camada": 200 })).unwrap();
        assert!(call("ver_camada", json!({ "camada": 401 })).is_err());
        call("fatiar", json!({ "caminho": ctb })).unwrap();
        call("conferir_ctb", json!({ "caminho": ctb })).unwrap();
        assert!(call("fatiar", json!({ "caminho": ctb })).is_err(), "não sobrescreve sem pedir");
        assert!(call("posicionar", json!({ "id": 1, "z": 3 })).is_err(), "parâmetro desconhecido");
        std::thread::scope(|s| for k in ["x", "y", "giro"] { s.spawn(move || call("posicionar", json!({ "id": 1, k: 5 })).unwrap()); });
        let m = Session::load(&file).unwrap().models.remove(0);
        assert_eq!((m.x, m.y, m.angle), (5.0, 5.0, 5.0), "edições paralelas se perderam");
        call("posicionar", json!({ "id": 1, "x": 35 })).unwrap();
        assert!(call("fatiar", json!({ "caminho": dir.join("fora.ctb") })).is_err(), "fora da mesa");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn projetos_guardam_copia_e_nao_se_misturam() {
        let dir = std::env::temp_dir().join(format!("resina-projetos-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stl = dir.join("peça.stl");
        let mut d = vec![0u8; 80];
        let t = mesh::cuboid([0.0; 3], [10.0; 3]);
        d.extend((t.len() as u32).to_le_bytes());
        for f in &t { d.extend([0; 12]); for v in f.iter().flatten() { d.extend(v.to_le_bytes()); } d.extend([0; 2]); }
        std::fs::write(&stl, &d).unwrap();
        let lib = || Library { root: dir.join("modelos"), pointer: dir.join("atual") };
        let call = |n: &str, a: Value| Engine::with(lib()).call(n, &a).map(|o| o.text);
        // Sem projeto aberto, abrir um modelo cria um.
        assert!(call("abrir_modelo", json!({ "caminho": stl })).unwrap().starts_with("[peça]"));
        std::fs::remove_file(&stl).unwrap();
        assert!(call("ver_camada", json!({ "camada": 1 })).is_ok(), "o projeto tem a própria cópia");
        call("criar_projeto", json!({ "nome": "Outro" })).unwrap();
        assert!(call("estado", json!({})).unwrap().contains("vazia"));
        assert!(call("criar_projeto", json!({ "nome": "Outro" })).is_err());
        for n in ["../fora", "a/b", ".oculto", " "] { assert!(call("criar_projeto", json!({ "nome": n })).is_err(), "{n}"); }
        // Renomear a pasta não quebra os caminhos.
        std::fs::rename(dir.join("modelos/peça"), dir.join("modelos/Renomeado")).unwrap();
        call("abrir_projeto", json!({ "nome": "Renomeado" })).unwrap();
        assert!(call("ver_camada", json!({ "camada": 1 })).is_ok());
        call("fatiar", json!({ "id": 1 })).unwrap();
        assert!(dir.join("modelos/Renomeado/stl/peça.stl").is_file() && dir.join("modelos/Renomeado/impressao/peça.ctb").is_file());
        assert!(call("fatiar", json!({ "id": 1 })).is_err(), "não sobrescreve");
        let l = lib().list();
        assert_eq!(l.len(), 2);
        assert!(l.iter().any(|p| p.name == "Renomeado" && p.current && p.models == ["peça"] && p.cover.is_some()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

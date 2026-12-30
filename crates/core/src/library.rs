//! Biblioteca: uma pasta por projeto. `stl` guarda os modelos, `impressao` os CTB, e a página fica na raiz.
//! O que é da ferramenta fica em `.resina`.
use crate::{session::{self, Session}, Result};
use std::{path::{Path, PathBuf}, time::UNIX_EPOCH};

const INNER: &str = ".resina";
pub const MODELS: &str = "stl";
pub const PRINTS: &str = "impressao";

pub fn data_dir() -> PathBuf { PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default()).join(".resina-studio") }
/// Pasta do projeto a que uma sessão pertence.
pub fn folder(session: &Path) -> Option<PathBuf> {
    let d = session.parent()?;
    (d.file_name()? == INNER).then(|| d.parent().map(Path::to_path_buf)).flatten()
}

#[derive(Clone)]
pub struct Library { pub root: PathBuf, pub pointer: PathBuf }
impl Default for Library { fn default() -> Self { Library { root: session::project().join("modelos"), pointer: data_dir().join("atual") } } }

#[derive(serde::Serialize)]
pub struct Project { pub name: String, pub path: PathBuf, pub current: bool, pub models: Vec<String>, pub files: Vec<String>, pub modified: u64, #[serde(skip)] pub cover: Option<PathBuf> }

impl Library {
    pub fn session(&self) -> PathBuf {
        std::fs::read_to_string(&self.pointer).ok().map(|s| PathBuf::from(s.trim_end_matches('\n'))).filter(|p| p.is_dir())
            .map(|p| p.join(INNER).join("sessao.json")).unwrap_or_else(|| self.pointer.with_file_name("sessao.json"))
    }
    fn dir(&self, name: &str) -> Result<PathBuf> {
        if name.trim() != name || name.is_empty() || name.starts_with('.') || name.chars().count() > 80 || name.contains(|c: char| "/\\:*?\"<>|".contains(c) || c.is_control()) {
            return Err("Nome de projeto inválido: use letras, números, espaços e hífens.".into());
        }
        Ok(self.root.join(name))
    }
    fn point(&self, d: &Path) -> Result<PathBuf> {
        if let Some(p) = self.pointer.parent() { std::fs::create_dir_all(p).map_err(|e| e.to_string())?; }
        session::write_file(&self.pointer, d.to_str().ok_or("Caminho com caracteres inválidos.")?.as_bytes())?;
        Ok(self.session())
    }
    pub fn create(&self, name: &str) -> Result<PathBuf> {
        let d = self.dir(name)?;
        if d.exists() { return Err(format!("O projeto {name} já existe. Use abrir_projeto.")); }
        for sub in [INNER, MODELS, PRINTS] { std::fs::create_dir_all(d.join(sub)).map_err(|e| format!("Não consegui criar {}: {e}", d.display()))?; }
        self.point(&d)
    }
    pub fn create_unique(&self, stem: &str) -> Result<PathBuf> {
        let base: String = stem.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '-' }).take(70).collect();
        let base = match base.trim() { "" => "Projeto", b => b };
        let name = (1..).map(|n| if n == 1 { base.to_owned() } else { format!("{base} {n}") }).find(|n| !self.root.join(n).exists()).unwrap();
        self.create(&name)
    }
    pub fn open(&self, name: &str) -> Result<PathBuf> {
        let d = self.dir(name)?;
        if !d.is_dir() { return Err(format!("Não há projeto {name}. Use `projetos` para ver a lista.")); }
        self.point(&d)
    }
    /// Do mexido mais recentemente ao mais antigo.
    pub fn list(&self) -> Vec<Project> {
        let now = folder(&self.session());
        let mut v: Vec<Project> = std::fs::read_dir(&self.root).into_iter().flatten().flatten().filter_map(|e| {
            let (path, name) = (e.path(), e.file_name().into_string().ok()?);
            if !path.is_dir() || name.starts_with('.') { return None; }
            let s = path.join(INNER).join("sessao.json");
            let mut files: Vec<String> = [path.clone(), path.join(MODELS), path.join(PRINTS)].iter().flat_map(std::fs::read_dir).flatten().flatten().filter(|f| f.path().is_file()).filter_map(|f| f.file_name().into_string().ok()).filter(|f| !f.starts_with('.')).collect();
            files.sort();
            let time = std::fs::metadata(&s).or_else(|_| std::fs::metadata(&path)).ok().and_then(|m| m.modified().ok());
            let cover = Some(path.join(INNER).join("capa.png")).filter(|p| p.is_file());
            Some(Project { current: now.as_deref() == Some(&*path), models: Session::load(&s).map(|s| s.models.into_iter().map(|m| m.name).collect()).unwrap_or_default(), files, cover,
                modified: time.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()), name, path })
        }).collect();
        v.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
        v
    }
}

/// Copia o STL para a pasta do projeto. O original fica onde está e nada é sobrescrito.
pub fn bring(p: &Path, dir: &Path) -> Result<PathBuf> {
    if let Ok(r) = p.strip_prefix(dir.canonicalize().map_err(|e| e.to_string())?) { return Ok(dir.join(r)); }
    let dir = dir.join(MODELS);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = p.file_stem().unwrap_or_default().to_string_lossy();
    for n in 1.. {
        let to = dir.join(if n == 1 { format!("{stem}.stl") } else { format!("{stem}_{n}.stl") });
        if !to.exists() {
            std::fs::copy(p, &to).map_err(|e| { let _ = std::fs::remove_file(&to); format!("Não consegui copiar o STL para o projeto: {e}") })?;
            return Ok(to);
        }
        let len = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
        if len(p) == len(&to) && std::fs::read(p).ok() == std::fs::read(&to).ok() { return Ok(to); }
    }
    unreachable!()
}

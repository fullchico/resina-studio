//! Visualizador: lê a sessão que a CLI escreve e hospeda o terminal do Claude.
//! Só troca de projeto e grava o CTB; quem edita modelos é a CLI.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use resina_core::{cli, library::{self, Library}, mesh::Tri, page::base64, session::{self, Cache, Engine, Ready, Session}, Result};
use std::{io::{Read, Write}, path::{Path, PathBuf}, sync::{Arc, Mutex}, time::Duration};
use tauri::{ipc::{Channel, InvokeResponseBody, Response}, AppHandle, Emitter, Manager, RunEvent, State};

type Shared = Arc<Mutex<Cache>>;
struct Term { master: Box<dyn MasterPty + Send>, writer: Box<dyn Write + Send>, child: Box<dyn Child + Send + Sync> }
#[derive(Default)]
struct Pty(Mutex<Option<Term>>);

async fn work<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|_| "O motor falhou ao processar este modelo.".to_string())?
}
fn raw(t: &[Tri]) -> Response { Response::new(t.iter().flatten().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()) }
/// O caminho confere o projeto: os ids se repetem entre projetos, e o usuário pode trocar no meio da carga.
fn ready(c: &Shared, id: u32, path: &Path) -> Result<Ready> {
    let s = Session::load(&session::path())?;
    let m = s.models.iter().find(|m| m.id == id && m.path == path).ok_or("Este modelo saiu da mesa.")?;
    c.lock().unwrap_or_else(|e| e.into_inner()).ready(m)
}

#[tauri::command]
fn current_session() -> Result<serde_json::Value> {
    let p = session::path();
    let mut v = Session::load(&p)?.screen();
    v["project"] = library::folder(&p).and_then(|d| Some(d.file_name()?.to_string_lossy().into_owned())).into();
    Ok(v)
}
#[tauri::command]
async fn projects() -> Result<Vec<serde_json::Value>> {
    work(|| Library::default().list().into_iter().map(|p| {
        let mut v = serde_json::to_value(&p).map_err(|e| e.to_string())?;
        v["cover"] = p.cover.and_then(|c| std::fs::read(c).ok()).map(|d| format!("data:image/png;base64,{}", base64(&d))).into();
        Ok(v)
    }).collect()).await
}
#[tauri::command]
fn open_project(name: String) -> Result<()> { Library::default().open(&name).map(|_| ()) }
#[tauri::command]
fn create_project(name: String) -> Result<()> { Library::default().create(name.trim()).map(|_| ()) }
/// Mostra a pasta do projeto, ou o arquivo dado, no gerenciador de arquivos.
#[tauri::command]
fn reveal(project: Option<String>, file: Option<String>) -> Result<()> {
    let target = match (project, file) {
        (Some(n), _) => Library::default().list().into_iter().find(|p| p.name == n).ok_or("Este projeto não existe mais.")?.path,
        (_, Some(f)) => f.into(),
        _ => return Err("Nada para mostrar.".into()),
    };
    let mut c = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" });
    if cfg!(target_os = "macos") && target.is_file() { c.arg("-R"); }
    c.arg(if cfg!(target_os = "macos") || target.is_dir() { target.as_path() } else { target.parent().unwrap_or(&target) });
    c.status().map(|_| ()).map_err(|e| format!("Não consegui abrir a pasta: {e}"))
}
/// O usuário escolheu o destino no diálogo do sistema, que já perguntou antes de substituir.
#[tauri::command]
async fn export_ctb(path: String, id: Option<u32>, version: u32) -> Result<String> {
    work(move || Ok(Engine::current().call("fatiar", &serde_json::json!({ "caminho": path, "id": id, "versao": version, "sobrescrever": true }))?.text)).await
}
#[tauri::command]
async fn model_mesh(c: State<'_, Shared>, id: u32, path: PathBuf) -> Result<Response> {
    let c = c.inner().clone();
    work(move || Ok(raw(&ready(&c, id, &path)?.tris))).await
}
#[tauri::command]
async fn hollow_mesh(c: State<'_, Shared>, id: u32, path: PathBuf) -> Result<Response> {
    let c = c.inner().clone();
    work(move || Ok(raw(&ready(&c, id, &path)?.hollow.ok_or("Este modelo não está oco.")?.surface()))).await
}
#[tauri::command]
async fn layer_preview(c: State<'_, Shared>, layer: usize) -> Result<Response> {
    let c = c.inner().clone();
    work(move || {
        let s = Session::load(&session::path())?;
        let r = { let mut c = c.lock().unwrap_or_else(|e| e.into_inner()); c.keep(&s); s.models.iter().map(|m| c.ready(m)).collect::<Result<Vec<_>>>()? };
        Ok(Response::new(session::layer_image(&r, s.settings.layer, layer)?.2))
    }).await
}

/// `resina` no PATH do terminal aponta para este mesmo executável.
fn install_cli() -> Result<PathBuf> {
    let dir = session::path().parent().ok_or("Sem pasta de dados.")?.join("bin");
    let link = dir.join("resina");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&link);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(exe, link).map_err(|e| e.to_string())?;
    #[cfg(not(unix))]
    std::fs::copy(exe, dir.join("resina.exe")).map(|_| ()).map_err(|e| e.to_string())?;
    Ok(dir)
}

#[tauri::command]
fn term_open(pty: State<Pty>, rows: u16, cols: u16, output: Channel<InvokeResponseBody>) -> Result<()> {
    let e = |e: &dyn std::fmt::Display| format!("Não consegui abrir o terminal: {e}");
    let bin = install_cli()?;
    let pair = native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).map_err(|x| e(&x))?;
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let mut c = CommandBuilder::new(&shell);
    // Shell de login para achar o `claude` mesmo quando o app abre pelo Finder. Ao sair do Claude, sobra o shell.
    c.args(["-l", "-i", "-c", r#"export PATH="$RESINA_BIN:$PATH"; if command -v claude >/dev/null; then claude; else echo "Claude Code não encontrado. Instale e digite: claude"; fi; exec "$SHELL" -i"#]);
    for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("CLAUDE")) { c.env_remove(k); }
    c.env("SHELL", &shell);
    c.env("TERM", "xterm-256color");
    c.env("COLORTERM", "truecolor");
    if std::env::var_os("LANG").is_none() { c.env("LANG", "pt_BR.UTF-8"); }
    c.env("RESINA_BIN", &bin);
    c.cwd(session::project()); // é aqui que o Claude acha as skills
    let child = pair.slave.spawn_command(c).map_err(|x| e(&x))?;
    let mut reader = pair.master.try_clone_reader().map_err(|x| e(&x))?;
    let writer = pair.master.take_writer().map_err(|x| e(&x))?;
    if let Some(mut old) = pty.0.lock().unwrap().replace(Term { master: pair.master, writer, child }) { let _ = old.child.kill(); let _ = old.child.wait(); }
    std::thread::spawn(move || {
        let mut b = [0; 16384];
        while let Ok(n @ 1..) = reader.read(&mut b) { if output.send(InvokeResponseBody::Raw(b[..n].to_vec())).is_err() { break; } }
    });
    Ok(())
}
#[tauri::command]
fn term_write(pty: State<Pty>, data: String) -> Result<()> {
    match pty.0.lock().unwrap().as_mut() { Some(t) => t.writer.write_all(data.as_bytes()).and_then(|_| t.writer.flush()).map_err(|e| e.to_string()), None => Ok(()) }
}
#[tauri::command]
fn term_resize(pty: State<Pty>, rows: u16, cols: u16) -> Result<()> {
    match pty.0.lock().unwrap().as_ref() { Some(t) => t.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).map_err(|e| e.to_string()), None => Ok(()) }
}

fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            let now = std::fs::metadata(session::path()).ok().map(|m| (m.modified().ok(), m.len()));
            let now = (session::path(), now);
            if Some(&now) != last.as_ref() { last = Some(now); let _ = app.emit("session", ()); }
            std::thread::sleep(Duration::from_millis(250));
        }
    });
}

fn main() {
    let mut a = std::env::args();
    if a.next().is_some_and(|p| std::path::Path::new(&p).file_stem().is_some_and(|n| n == "resina")) { std::process::exit(cli::run(&a.collect::<Vec<_>>())); }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Shared::default())
        .manage(Pty::default())
        .setup(|app| { watch(app.handle().clone()); Ok(()) })
        .invoke_handler(tauri::generate_handler![current_session, projects, open_project, create_project, reveal, export_ctb, model_mesh, hollow_mesh, layer_preview, term_open, term_write, term_resize])
        .build(tauri::generate_context!())
        .expect("falha ao abrir o Resina Studio")
        .run(|app, e| if let RunEvent::Exit = e { if let Some(t) = app.state::<Pty>().0.lock().unwrap().as_mut() { let _ = t.child.kill(); } });
}

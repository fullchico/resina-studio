use crate::{session::{self, Engine, TOOLS}, Result};
use serde_json::{Map, Value};

fn usage() -> String {
    let mut s = String::from("Uso: resina <comando> [chave=valor ...]\n\n");
    for (n, about, ps) in TOOLS {
        s += &format!("{n}\n    {about}\n");
        for p in *ps { s += &format!("    {}=<{}>{}  {}\n", p.0, p.1, if p.2 { " obrigatório." } else { "" }, p.3); }
    }
    s
}

fn exec(a: &[String]) -> Result<String> {
    let Some(tool) = a.first() else { return Ok(usage()) };
    if ["ajuda", "--help", "-h"].contains(&tool.as_str()) { return Ok(usage()); }
    let params = TOOLS.iter().find(|t| t.0 == tool).ok_or_else(|| format!("Comando desconhecido: {tool}. Veja `resina ajuda`."))?.2;
    let mut args = Map::new();
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').ok_or_else(|| format!("Use chave=valor, não `{kv}`."))?;
        let text = params.iter().any(|p| p.0 == k && p.1 == "string");
        args.insert(k.into(), if text { v.into() } else { serde_json::from_str(v).map_err(|_| format!("Valor inválido em `{kv}`."))? });
    }
    let mut e = Engine::current();
    let o = e.call(tool, &Value::Object(args))?;
    let file = e.file;
    let Some(d) = o.png else { return Ok(o.text) };
    let p = file.with_file_name(format!("{tool}.png"));
    session::write_file(&p, &d)?;
    Ok(format!("{}\nImagem: {}", o.text, p.display()))
}

/// Devolve o código de saída.
pub fn run(a: &[String]) -> i32 {
    match exec(a) { Ok(s) => { println!("{s}"); 0 } Err(e) => { eprintln!("Erro: {e}"); 1 } }
}

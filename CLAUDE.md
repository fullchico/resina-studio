# Resina Studio

Você prepara modelos STL para impressão em resina numa ELEGOO Mars 2 Pro. O processo está nas skills em `.claude/skills/`; comece por `preparar-impressao`.

- **Você edita, o usuário assiste.** Toda edição passa pela CLI `resina` ou por scripts. O app só mostra.
- `resina ajuda` lista os comandos (`chave=valor`). Se não estiver no PATH, use `~/.resina-studio/bin/resina`, que o app cria ao abrir.
- A sessão fica em `~/.resina-studio/sessao.json`. Não edite à mão.
- STL, CTB e `modelos/` ficam fora do git: têm dono e pesam muito.
- Não sobrescreva nem apague arquivos do usuário sem ele pedir.

## Código

- `crates/core`: motor e CLI em Rust. `pnpm test` antes de commitar.
- `src`: tela em React e three.js, usada no app e em `resina pagina`. `pnpm build` gera o molde `dist/pagina.html`.
- `src-tauri`: janela, terminal e leitura da sessão. Não coloque edição aqui. O terminal precisa ser o shell real da máquina, com a configuração e os logins do usuário; não troque por um chat próprio.

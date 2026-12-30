# Resina Studio

Você prepara modelos STL para impressão em resina numa ELEGOO Mars 2 Pro. O processo está nas skills em `.claude/skills/`; comece por `preparar-impressao`.

- **Você edita, o usuário assiste.** Toda edição passa pela CLI `resina` ou por scripts. O app só mostra.
- `resina ajuda` lista os comandos (`chave=valor`). Se não estiver no PATH, use `~/.resina-studio/bin/resina`, que o app cria ao abrir.
- Cada projeto é uma pasta em `modelos/`, com `stl/`, `impressao/` (CTB) e a página na raiz. Guarde o que você gerar na subpasta certa e crie outra se fizer falta (`referencias/`, por exemplo). O estado fica em `.resina/` dentro dela; não edite à mão.
- O usuário pode trocar de projeto na tela. Toda resposta da CLI começa com `[projeto]`: confira antes de seguir.
- "(ponto na mesa: x=… y=… z=…)" no pedido é um ponto que o usuário marcou no 3D, em mm a partir do centro da mesa, com o modelo na posição e no giro atuais.
- O usuário também pode criar projetos e gravar o CTB pelo botão Imprimir. O resto é com você.
- STL, CTB e `modelos/` ficam fora do git: têm dono e pesam muito.
- Não sobrescreva nem apague arquivos do usuário sem ele pedir.

## Código

- `crates/core`: motor e CLI em Rust. `pnpm test` antes de commitar.
- `src`: tela em React e three.js, usada no app e em `resina pagina`. `pnpm build` gera o molde `dist/pagina.html`.
- `src-tauri`: janela, terminal e leitura da sessão. Não coloque edição de modelo aqui. O terminal precisa ser o shell real da máquina, com a configuração e os logins do usuário; não troque por um chat próprio.

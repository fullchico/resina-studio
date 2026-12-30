# Resina Studio

Prepara modelos STL para impressão em resina na ELEGOO Mars 2 Pro. O Claude Code faz o trabalho por skills, scripts e uma CLI; você acompanha em 3D e conversa no terminal ao lado.

## O que faz

- Monta a mesa e aponta regiões que começariam a imprimir no ar.
- Escava a peça, faz os furos, põe pilares internos e simula se a resina escorre.
- Fatia em CTB v3 ou v2 e converte CTB v4/v5 que a impressora recusa.
- Mostra corte, furos numerados, estrutura interna e a impressão camada por camada.
- Gera uma página HTML por projeto, que abre sem o app.
- Guarda cada projeto numa pasta em `modelos/`, e a aba Projetos cria e troca entre eles.
- Tem zoom, giroscópio com X, Y e Z, régua em mm, e marca um ponto da peça para você mandar ao Claude.
- Grava o CTB onde você escolher, pelo botão Imprimir.

Não cria suportes: use o STL que já vem com eles.

## Instalar

Precisa de [Rust](https://rustup.rs) 1.89+, Node 20+, pnpm e [Claude Code](https://code.claude.com).

```sh
pnpm install
pnpm tauri build
cp -R "target/release/bundle/macos/Resina Studio.app" /Applications/
pnpm cli           # opcional: `resina` em qualquer terminal
```

Mantenha a pasta do projeto no lugar: o terminal do app abre nela para o Claude achar as skills.

## Usar

Abra o app, arraste um STL para o terminal e diga o que quer, inclusive para procurar modelos. Quando estiver pronto, clique em Imprimir e escolha onde salvar. O painel é o shell da sua máquina, com sua configuração e seu login do Claude; ao sair do Claude, o shell continua ali.

Se preferir o Terminal do sistema, rode `claude` na pasta do projeto: a tela do app acompanha do mesmo jeito. Ou use a CLI direto:

```sh
resina abrir_modelo caminho=peca.stl
resina escavar id=1
resina mostrar corte=0
resina pagina
resina fatiar caminho=peca.ctb
```

| Skill | Para quê |
| --- | --- |
| `preparar-impressao` | O processo inteiro, do STL ao CTB |
| `escavar-e-furar` | Peça oca, furos e drenagem |
| `fatiar-ctb` | Exposição, CTB e arquivo recusado |
| `mostrar-modelo` | Vistas, imagens e página HTML |
| `criar-processo` | Scripts e skills novos |

## Limites

- O arquivo gerado foi comparado com o Chitubox em amostras de camadas: mesma posição e contagem, com bordas até 6% menores em área. O fatiador ainda não foi testado na impressora. Comece por uma peça pequena.
- Só a Mars 2 Pro está configurada. O app foi testado no macOS.
- A exposição inicial é genérica. Use a da sua resina.

---
name: criar-processo
description: Cria scripts e skills novos para o que a CLI resina ainda não faz, e instala skills de terceiros. Use quando faltar um passo no processo de modelagem ou impressão, ou quando o usuário pedir uma skill.
---

# Criar um processo novo

1. Veja se `resina ajuda` ou `scripts/` já resolvem.
2. Escreva o script em `scripts/`. Para geometria, importe `scripts/stl.py` (`ler`, `gravar`, `componentes`, `volume`, `arestas_abertas`): triângulos são um array `(n, 3, 3)` em milímetros.
3. Leia o original e grave em arquivo novo. O usuário não tem cópia do que você sobrescrever.
4. Prove que funcionou com medida (volume, malha fechada, dimensões) e com imagem (`resina abrir_modelo`, `resina mostrar`).
5. Se o processo vai se repetir, crie `.claude/skills/<nome>/SKILL.md` com a descrição de quando usar, os comandos e os erros que você encontrou.

Mudança no motor fica em `crates/core`; comando novo entra em `TOOLS` e em `Engine::call`, em `session.rs`, com teste.

## Skills de terceiros

Leia o SKILL.md e os scripts inteiros antes de instalar em `.claude/skills/`. Eles rodam com o acesso do usuário. Diga o que a skill faz e espere a confirmação.

---
name: mostrar-modelo
description: Mostra o modelo ao usuário em 3D, no app ou numa página HTML, com corte, furos, estrutura e simulação da impressão. Use quando o usuário quiser ver, conferir ou guardar o resultado.
---

# Mostrar o modelo

O usuário só assiste. No app Resina Studio a tela muda sozinha a cada comando da CLI.

- `resina mostrar` move a câmera dele e grava um PNG. Abra o PNG e confira antes de afirmar qualquer coisa.
  - furos por baixo: `elevacao=-50 suportes=false`
  - cavidade: `corte=0` (laranja é resina cortada, creme é a parede de dentro)
  - uma altura: `altura=20`
- `resina pagina` grava `<projeto>.html` na pasta do projeto, um arquivo só, que abre em qualquer navegador sem o app. Gere quando o projeto estiver pronto, e abra com `open`.

Nos dois, os botões Corte, Furos, Estrutura e Impressão trocam a vista. "Impressão" mostra a peça crescendo pendurada, camada por camada, com o tempo e o momento em que cada furo se forma.

A página contém o modelo 3D. Não publique sem o usuário confirmar que o autor permite.

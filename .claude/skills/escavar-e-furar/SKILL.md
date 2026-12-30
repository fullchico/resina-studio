---
name: escavar-e-furar
description: Deixa um modelo oco, com furos de drenagem e pilares internos, e confere se a resina escorre. Use quando o usuário quiser gastar menos resina, pedir peça oca, ou perguntar sobre furos e drenagem.
---

# Escavar e furar

`resina escavar id=1 parede=2 furo=3.5`

O comando faz dois furos no fundo plano da peça, em lados opostos, e põe pilares onde o teto da cavidade ficaria sem apoio. Peça sem fundo plano ou fina demais é recusada: deixe maciça ou escreva um script próprio (`criar-processo`).

Leia a resina presa em cada posição:

- **Pendurada na impressora**: como a peça imprime. Um pouco preso aqui é comum.
- **Virada** ou **Em pé**: como o usuário vai escorrer. Se as duas prenderem mais de 0,5 ml, os furos estão no lugar errado.

Diga ao usuário onde ficam os furos e como virar a peça. Resina líquida fechada lá dentro pode rachar a peça semanas depois: precisa escorrer, lavar por dentro e só então curar.

Mostre com `resina mostrar elevacao=-50 suportes=false` (furos) e `resina mostrar corte=0` (cavidade). `resina desfazer_escavacao id=1` volta a peça a maciça.

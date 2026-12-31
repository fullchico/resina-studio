---
name: suportes-avancados
description: Planeja, cria, corrige e confere suportes de resina, com orientação, ilhas, tipo e densidade de contato, sucção, peças altas e malha com defeito. Use quando o STL vier sem suportes, quando `checar_apoio` acusar pontos no ar, quando uma impressão falhar ou marcar a peça, ou quando o usuário falar em suporte, apoio ou inclinação.
---

# Suportes avançados

Decida nesta ordem. Mais suporte não conserta orientação ruim.

## 1. Malha

`python3 scripts/stl.py info peca.stl`. Se houver arestas abertas, veja as camadas perto delas com `resina ver_camada`: interior trocado por exterior cria ilhas falsas e esconde as verdadeiras. STL não tem unidade; confira o tamanho com o usuário. Fechar ou refazer a malha muda a forma: grave em arquivo novo e compare o volume.

Para investigar um defeito a fundo, siga `mesh-quality-review` (de terceiros, em inglês). Aqui há uma exceção: ela trata cascas que se cruzam como erro crítico, mas suportes entram na peça de propósito e o motor une as cascas. Avalie a peça **sem** suportes.

Não reduza polígonos só para suportar. Se o arquivo pesar demais, reduza a peça **antes** de criar suportes e compare o rosto e as mãos de perto.

## 2. Orientação

- Escolha primeiro a face que pode ficar marcada (costas, sola, parte de baixo da capa). O rosto olha para longe da mesa ou para o lado.
- Incline faces planas grandes. Partida: 10° a 30° [Make]. Isso reduz a área por camada e a força para soltar do filme.
- Peça alta e fina oscila. Entre duas inclinações boas, prefira a mais baixa e larga.
- Concavidade voltada para a mesa vira ventosa. Gire a peça ou abra um respiro; ocas seguem `escavar-e-furar`. Suporte não resolve sucção.
- Gire com `scripts/stl.py girar`, antes de suportar. `posicionar giro=` só gira no eixo vertical e não muda os apoios.

Teste duas ou três inclinações com `checar_apoio` e fique com a que tem menos ilhas em área visível.

## 3. O que precisa de contato

1. **Ilhas:** toda região que começa no ar falha sem apoio. São obrigatórias: dedos, pontas de cabelo, queixo, barra de capa, ponta de arma.
2. **Pontos mais baixos** da peça, que carregam tudo no começo.
3. **Saliências:** superfícies a menos de uns 40° a 45° da horizontal [Carbon, Make].
4. **Bordas** de áreas planas, que levantam antes do meio.

## 4. Contato

Diâmetros de ponta usuais vão de 0,2 a 1 mm e penetram de 0,1 a 0,7 mm [Make]. Pontos de partida deste projeto, a validar com a resina do usuário:

| Uso | `ponta` | `passo` |
|---|---|---|
| Rosto, mãos, detalhe fino | 0,3 | 2,0 |
| Miniatura em geral | 0,4 | 2,4 |
| Área escondida, base ou peça pesada | 0,6 | 2,4 a 3 |

- Ponta menor pede mais contatos: ao reduzir uma, reduza também o `passo`.
- `ponta` e `passo` valem para a peça toda. Se rosto e base pedem valores diferentes, suporte as partes separadas ou proteja o rosto com `livre` e ponha ali contatos com `extra`.
- Nunca em olhos, boca ou bochecha. Use queixo, mandíbula, ponta do nariz e mechas.
- Escalar uma peça já suportada escala as pontas: 0,4 mm a 75% vira 0,3 mm. Escale antes.

## 5. Criar

```bash
python3 scripts/suportes.py peca.stl peca_sup.stl altura=6 ponta=0.4 passo=2.4 livre="x,y,z,r" extra="x,y,z"
```

- A peça já deve estar girada. `livre` protege uma esfera (olhos, encaixes, furos de drenagem); `extra` força um contato. Vários pontos: separe com `;`.
- `livre` também impede suportes automáticos em **ilhas** ali dentro. Confira de novo depois de usar.
- Leia a saída: "sem apoio … sendo N ilhas" com N acima de zero ainda falha. `na_peca` são apoios que nascem na própria peça e deixam duas marcas; veja se girar evita.

## 6. Conferir e corrigir

1. `resina abrir_modelo caminho=...` e `resina checar_apoio id=N`.
2. As coordenadas de `checar_apoio` e do "ponto na mesa" **não** são as do STL de entrada. Converta:
   ```bash
   python3 scripts/ponto.py peca.stl peca_sup.stl 10.2,-0.1,20.1 altura=6            # de checar_apoio
   python3 scripts/ponto.py peca.stl peca_sup.stl 5.1,0.2,20.1 mesa=5,-10,90         # marcado no 3D: x, y e giro do modelo
   ```
3. Rode `suportes.py` de novo **a partir da peça sem suportes**, com o ponto em `extra`, em outro arquivo.
4. Repita até sobrar zero ou só ilhas minúsculas que você olhou uma a uma. Compare com o original: ilha interna de malha sobreposta pode ser falsa.
5. `resina mostrar elevacao=-30` olha por baixo; confira também de frente para o rosto. `ver_camada` na altura da ilha mostra se ela nasce ligada ao suporte.

`checar_apoio` só acha o que nasce solto. Não mede se o suporte aguenta: área grande presa por poucos contatos passa no teste e cai na impressão.

## 7. Diagnóstico de falha

Ache a primeira camada ruim e mude uma coisa por vez.

| Sintoma | Causa provável | Primeiro ajuste |
|---|---|---|
| Suportes na mesa, peça no filme | Contato fraco ou área grande | Inclinar mais; `ponta` +0,1 ou `passo` menor |
| Nada na mesa | Aderência da base | Nivelamento e exposição da base, não o suporte |
| Falta um dedo ou uma mecha | Ilha | `extra` no ponto mais baixo dela |
| Linhas ou degraus numa altura | Peça oscilou ou a área mudou de repente | Mais contatos antes dessa altura; outra inclinação |
| Borda de face plana levantada | Borda sem apoio | `extra` ao longo da borda |
| Crateras ao tirar o suporte | Ponta grossa | `ponta` menor com `passo` menor |
| Parede estourada, vazio dentro | Sucção | Respiro, não suporte |

Exposição baixa imita suporte fraco. Se a peça falha em lugares diferentes, faça um teste de exposição da resina antes de refazer os suportes.

## Fontes

[Make]: makezine.com/projects/fine-tune-your-resin-3d-print-supports. [Carbon]: learn.carbon3d.com/process/orientation-and-supports. O que não tem marca é regra de partida deste projeto, não medida de fabricante.

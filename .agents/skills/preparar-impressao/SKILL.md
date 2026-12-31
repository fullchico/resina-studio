---
name: preparar-impressao
description: Conduz um modelo STL do arquivo original até o CTB pronto para a ELEGOO Mars 2 Pro. Use quando o usuário trouxer um STL ou pedir para montar, juntar, dividir ou preparar uma impressão em resina.
---

# Preparar uma impressão

0. **Abra o projeto certo.** `resina projetos` lista as pastas; `resina abrir_projeto nome="..."` troca; `resina criar_projeto nome="..."` começa outro. Um projeto por personagem ou encomenda.
1. **Entenda o pacote.** Liste os arquivos. Se houver versão com suportes ("presupport"), use essa. Se não houver, siga `suportes-avancados`: quem cria suportes é um script, não a CLI. `python3 scripts/stl.py info arquivo.stl` mostra medidas e se a malha está fechada.
2. **Transforme, se preciso.** Escalar, girar, juntar ou separar peças é com `scripts/stl.py`, sempre em arquivo novo. Escalar um modelo já suportado também afina as pontas dos suportes; avise.
3. **Monte a mesa.** `resina abrir_modelo caminho="..."` para cada peça. O STL é copiado para a pasta do projeto; o original não muda. A mesa tem 82 × 130 mm e 160 mm de altura.
4. **Cheque o apoio.** `resina checar_apoio id=1`. Regiões grandes no ar costumam falhar. Compare com o original antes de culpar uma edição sua. Para corrigir, siga `suportes-avancados`.
   **Rosto sempre com suporte.** Em todo personagem, apoie o rosto para ele sair com mais detalhe: queixo, mandíbula, ponta do nariz e mechas de cabelo que descem na frente. Use ponta fina (0,3 a 0,4 mm) e ponha o contato nas partes viradas para baixo e nas bordas, nunca em olhos, boca ou bochecha: cada contato deixa uma marca. Confira com `resina mostrar` de frente para o rosto antes de fatiar. `scripts/suportes.py` cria suportes; `extra=x,y,z` força um contato e `livre=x,y,z,r` protege uma área.
5. **Economize resina.** Peça volumosa: siga `escavar-e-furar`.
6. **Mostre.** Siga `mostrar-modelo` para o usuário acompanhar e para você conferir as imagens.
7. **Fatie.** Siga `fatiar-ctb`.

"ATENÇÃO" na saída da CLI é um problema real: resolva ou conte ao usuário.

## Achar um modelo ou um arquivo

O usuário pede a busca aqui no terminal; não há busca na tela.

- **No computador:** procure em `modelos/`, Downloads e no pendrive, e mostre o que achou antes de abrir.
- **Na internet:** procure em sites de modelos e diga o autor, a licença e se vem com suportes. Baixe só o que o usuário escolher, para uma pasta nova.

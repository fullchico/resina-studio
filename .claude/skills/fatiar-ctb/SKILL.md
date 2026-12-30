---
name: fatiar-ctb
description: Fatia a mesa em CTB para a ELEGOO Mars 2 Pro, converte versões e resolve arquivo recusado pela impressora. Use ao fatiar, gravar no pendrive, ou quando a impressora não reconhecer o arquivo.
---

# Fatiar e entregar o CTB

1. Pergunte qual é a resina e use a exposição da embalagem: `resina ajustar_impressao exposicao=2.5 exposicao_base=35`. Os valores iniciais são genéricos.
2. Olhe algumas camadas com `resina ver_camada camada=300`, incluindo uma da base e uma no meio da parte mais fina.
3. `resina fatiar`. Sem `caminho`, grava em `impressao/` no projeto; para o pendrive, `caminho="/Volumes/NOME/peca.ctb"`. O comando relê e confere o que gravou. Com `id=1`, grava só aquele modelo. O usuário pode fazer este passo sozinho pelo botão Imprimir.
4. No pendrive, grave na raiz, com nome curto e sem acento. Ejete antes de tirar: `diskutil eject "/Volumes/NOME"`.

## A impressora recusou o arquivo

O firmware antigo da Mars 2 Pro lê CTB v2 e v3. O Chitubox novo grava v4 ou v5.

- `resina conferir_ctb caminho=x.ctb` mostra a versão e se o arquivo está íntegro.
- `resina converter_ctb entrada=x.ctb saida=y.ctb versao=3`. Se ainda recusar, `versao=2`.

Nunca use `sobrescrever=true` sem o usuário pedir. Enquanto ninguém imprimir um arquivo deste fatiador, diga que ele ainda não foi testado na máquina e sugira começar por uma peça pequena.

---
title: Instale o MyXterm no Windows com o Scoop
slug: windows-scoop-install
publish: 2026-12-04
kind: announcement
summary: O MyXterm tem seu próprio bucket do Scoop: dois comandos instalam o release candidate no Windows, o download é conferido e seus dados são mantidos.
source: e53cd93dee50
---

Desde 4 de dezembro de 2026 o MyXterm tem seu próprio bucket do [Scoop](https://scoop.sh/), [adramelech/scoop-bucket](https://github.com/adramelech/scoop-bucket). Se você já usa o Scoop no Windows, dois comandos no PowerShell instalam o release candidate atual:

```
scoop bucket add myxterm https://github.com/adramelech/scoop-bucket
scoop install myxterm/myxterm-rc
```

## Adicionado

- **O pacote `myxterm-rc`.** É o `.zip` portátil do [GitHub Releases](https://github.com/adramelech/MyXterm/releases), descompactado pelo Scoop, com um atalho no menu Iniciar. Não precisa de direitos de administrador. Os release candidates ainda não têm assinatura de código.
- **Download conferido.** O Scoop compara o arquivo com o SHA-256 publicado junto com o release e o recusa se forem diferentes.
- **Dados que sobrevivem às atualizações.** Configurações, sessões, logs e hosts SSH confiáveis ficam na pasta persist do Scoop, `~\scoop\persist\myxterm-rc\data`, e por isso continuam lá depois de atualizar ou reinstalar. `scoop uninstall --purge myxterm-rc` remove esses dados também. As senhas salvas ficam, como sempre, no Gerenciador de Credenciais do Windows.
- **Releases novos sem esforço.** O bucket consulta o GitHub Releases a cada quatro horas e passa a oferecer cada novo release candidate sem ninguém precisar mexer.
- **O MyXterm sabe que veio do Scoop.** A partir do próximo release candidate, uma cópia instalada assim não substitui mais os próprios arquivos quando a verificação de atualizações encontra uma versão nova. A página Updates mostra o comando no lugar: `scoop update myxterm-rc`. Assim a versão que o Scoop tem registrada continua correta. Até lá, no 0.1.0-rc.5, atualize com esse comando, e não por dentro do aplicativo.

Os detalhes estão na [página de download para Windows](/download-windows) e em [Onde o MyXterm guarda seus dados](https://github.com/adramelech/MyXterm/blob/main/docs/user/DATA_LOCATIONS.md) (em inglês).

## Corrigido

Nada neste post.

## Não testado

- A instalação passa num runner `windows-latest` do GitHub Actions, nas [verificações](https://github.com/adramelech/scoop-bucket/actions) do próprio bucket. Ninguém ainda a experimentou à mão num desktop com Windows 10 ou 11.
- A forma como o MyXterm reconhece uma instalação do Scoop é coberta por testes automáticos da estrutura de pastas, mas ainda não por uma execução dentro de uma instalação real do Scoop.

Se você experimentar, conte como foi no [GitHub Discussions](https://github.com/adramelech/MyXterm/discussions).

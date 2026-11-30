---
title: Pacotes de release para cada sistema e por que ainda não são assinados
slug: release-packages-unsigned
publish: 2027-03-29
summary: O workflow de release gera pacotes .deb, .rpm, AppImage, .dmg e .msi com um único SHA256SUMS. Nenhum é assinado ainda. O que isso significa e qual é o plano.
source: 10ea9aafcf84
---

Desde 28 de novembro de 2026, o workflow de release do MyXterm gera pacotes instaláveis de verdade, não só arquivos zip ([503740a](https://github.com/adramelech/MyXterm/commit/503740a)). Todos são não assinados, e esta publicação explica por quê.

## O que é gerado

A partir de uma execução do `release-build.yml`, usando o perfil `release` com otimização completa em tempo de linkagem:

| Sistema | Arquivos |
|---|---|
| Linux x86_64 | `.tar.gz`, `.deb`, `.rpm`, AppImage |
| macOS Apple silicon | `.zip` e `.dmg` (MyXterm.app com um atalho para Aplicativos) |
| Windows x86_64 | `.zip` e `.msi` (instalação para toda a máquina, com entrada no menu Iniciar) |

Um único arquivo `SHA256SUMS` cobre todos eles. No Linux há uma entrada de desktop e metadados AppStream, e a janela informa o id `org.myxterm.MyXterm` para que as docks a agrupem com o lançador ([d2ab4b7](https://github.com/adramelech/MyXterm/commit/d2ab4b7)). Os builds de release mostram a versão da tag no `--version`, na página About e no Info.plist do macOS. As ferramentas de empacotamento são fixadas em versões exatas, e a ferramenta do AppImage e o runtime dela são conferidos contra somas SHA-256 registradas antes do uso.

O workflow também testa o que gera, nos runners do CI. Ele confere os metadados do `.deb` e do `.rpm`, executa o AppImage com `--version`, monta o `.dmg` e roda o app de dentro dele, e instala, executa e desinstala o MSI. Uma execução manual em 28 de novembro [passou](https://github.com/adramelech/MyXterm/actions/runs/46162473662). Uma correção no mesmo dia removeu dependências de biblioteca duplicadas que as ferramentas do `.deb` e do `.rpm` já detectam sozinhas ([9d1aa43](https://github.com/adramelech/MyXterm/commit/9d1aa43)).

Enviar uma tag `v*` termina em um pre-release **rascunho**, que fica privado até ser revisado e publicado à mão. Uma execução manual não publica nada. Como tudo isso funciona está descrito no [guia de build](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/BUILD_GUIDE.md).

Em 28 de novembro de 2026 não existe nenhuma tag `v*`, então não há release do MyXterm. As prévias no GitHub Releases são builds de teste do CI e dizem isso.

## Por que não assinados

No Windows, o SmartScreen diz "O Windows protegeu o computador" e "Editor desconhecido" para um programa não assinado. No macOS, o Gatekeeper se recusa a abrir um app baixado até você permitir em Ajustes do Sistema > Privacidade e Segurança. Só uma assinatura com um certificado em que o sistema confia remove esses avisos, e todos os caminhos para obter um exigem a identidade do mantenedor e, no caso da Apple, uma assinatura paga. Então assinar é um passo que o mantenedor precisa dar; o CI não consegue fazer isso sozinho.

O plano está registrado em [SIGNING.md](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/release/SIGNING.md):

- **Windows:** SignPath Foundation, que assina projetos de código aberto de graça. O pedido foi enviado em 28 de novembro de 2026. Um pacote para a Microsoft Store e o winget também estão planejados, e já existe um gerador de manifesto do winget ([0747db9](https://github.com/adramelech/MyXterm/commit/0747db9)).
- **macOS:** um certificado Developer ID e a notarização da Apple.
- **Linux:** nenhuma barreira. Repositórios apt e dnf assinados e o Flathub são possíveis mais adiante.

Os passos de CI para a assinatura estão descritos nesse documento. Eles serão ligados quando os certificados existirem.

Até lá, a página de download identifica os builds de prévia como "Download unsigned preview", e toda prévia no GitHub Releases vem com um arquivo `SHA256SUMS` para conferir o download. "Mais informações > Executar assim mesmo" no Windows, ou "Abrir Mesmo Assim" no macOS, é aceitável para uma prévia que você verificou. Não desligue o SmartScreen nem o Gatekeeper para rodar o MyXterm, e não use um build de prévia contra hosts de produção.

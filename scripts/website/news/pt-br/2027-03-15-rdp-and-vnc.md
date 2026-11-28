---
title: RDP e VNC: o cliente do sistema e o novo modo em aba
slug: rdp-and-vnc
publish: 2027-03-15
summary: Sessões RDP e VNC abrem no cliente do próprio sistema, sem passar senha. O RDP também pode abrir em uma aba do MyXterm: experimental e desligado por padrão.
source: b12888da9dde
---

Quem administra servidores raramente administra só Linux. O MyXterm guarda sessões RDP e VNC ao lado das SSH e, desde 27 de novembro de 2026, consegue abri-las ([5c7f4b9](https://github.com/adramelech/MyXterm/commit/5c7f4b9)). Por padrão, elas abrem no cliente do próprio sistema. Desde 28 de novembro de 2026, uma sessão RDP também pode abrir dentro de uma aba do MyXterm, como opção experimental. Esta publicação trata dos dois caminhos.

## O padrão: o cliente do sistema

RDP e VNC são blocos no editor de sessões: host, porta, nome de usuário RDP, tela cheia e confiança no primeiro uso para o FreeRDP. Eles têm ícones próprios na barra lateral, nos cartões da página Hosts e na paleta. Abrir uma dessas sessões inicia o cliente da plataforma:

| | RDP | VNC |
|---|---|---|
| macOS | Windows App por meio de um arquivo `.rdp` temporário; FreeRDP do Homebrew se nenhum app da Microsoft estiver instalado | Compartilhamento de Tela (`vnc://`) |
| Windows | `mstsc.exe` | TigerVNC, RealVNC, TightVNC ou UltraVNC |
| Linux | Remmina ou FreeRDP | `vncviewer` ou Remmina |

Um banner diz qual cliente abriu ou, exatamente, por que nenhum conseguiu abrir, e o que instalar.

**Nenhuma senha é gravada ou passada ao cliente.** O arquivo `.rdp` guarda só o endereço, o nome de usuário e o modo de tela. Ele fica em uma pasta privada (0700, o arquivo 0600) e é apagado depois da abertura. Cada abertura ganha sua própria pasta, e o arquivo recebe o nome da sessão, então o título da janela remota mostra o nome da sessão ([86c81bb](https://github.com/adramelech/MyXterm/commit/86c81bb)). Sessões de produção exigem uma segunda abertura.

Uma opção "via SSH" inicia um encaminhamento local através de uma sessão SSH salva, usando o motor de túneis, e aponta o cliente para `127.0.0.1`.

No Mac de desenvolvimento, o Compartilhamento de Tela e o Windows App abriram com os endereços corretos, e o arquivo `.rdp` sumiu 22 segundos depois da abertura. Em 28 de novembro de 2026, as aberturas no Windows e no Linux e o caminho "via SSH" completo estão cobertos só por testes unitários dos argumentos gerados, sem conferência em máquinas reais.

## Novo: RDP em uma aba do MyXterm (experimental)

O [modo em aba](/news/rdp-in-a-tab) mostra a área de trabalho do Windows na própria aba, com a mesma faixa de identidade e as mesmas regras de teclado de um painel SSH. Ele vem desligado: ative em **Settings → Remote desktop → "Open RDP sessions in a tab"** ou, por sessão, com **"Open in: MyXterm tab"**. O VNC continua abrindo no cliente do sistema.

- O protocolo é tratado pelo [IronRDP](https://github.com/Devolutions/IronRDP) em um processo auxiliar separado por aba, então um servidor problemático custa só uma aba.
- O próprio MyXterm verifica o certificado do servidor. Na primeira conexão você vê o certificado e a impressão digital SHA-256 antes de qualquer coisa ser enviada; depois ele é fixado, e um certificado alterado bloqueia a conexão.
- A senha só é lida depois que o certificado é aceito, e apenas dentro do Network Level Authentication, que é obrigatório por padrão.
- Testado no CI contra o xrdp e à mão, do macOS para o Windows Server 2022, em 28 de novembro de 2026; dois bugs de teclado encontrados ali estão sendo corrigidos. Ainda não testado: a aba em áreas de trabalho Windows e Linux.
- Ainda não existe: área de transferência, compartilhamento de unidades e impressoras, áudio, vários monitores, RD Gateway, reconexão automática e a aba através de um túnel SSH (uma sessão tunelada abre no cliente do sistema).

O cliente do sistema continua a um clique de distância para tudo o que a aba ainda não faz.

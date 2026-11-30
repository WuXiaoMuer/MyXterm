---
title: RDP y VNC: el cliente del sistema y el nuevo modo en pestaña
slug: rdp-and-vnc
publish: 2027-03-15
summary: RDP y VNC se abren en el cliente del sistema, sin pasarle ninguna contraseña. RDP también puede abrirse en una pestaña: experimental y desactivado por defecto.
source: b12888da9dde
---

Quien administra servidores rara vez administra solo Linux. MyXterm guarda las sesiones RDP y VNC junto a las SSH, y desde el 27 de noviembre de 2026 puede abrirlas ([5c7f4b9](https://github.com/adramelech/MyXterm/commit/5c7f4b9)). Por defecto se abren en el cliente propio del sistema. Desde el 28 de noviembre de 2026 una sesión RDP también puede abrirse en una pestaña de MyXterm, de forma experimental.

## Lo predeterminado: el cliente del sistema

RDP y VNC son mosaicos en el editor de sesiones: host, puerto, un nombre de usuario RDP, pantalla completa y confianza en el primer uso para FreeRDP. Tienen sus propios iconos en la barra lateral, en las tarjetas de Hosts y en la paleta. Al abrir una se inicia el cliente de la plataforma:

| | RDP | VNC |
|---|---|---|
| macOS | Windows App mediante un archivo `.rdp` temporal; FreeRDP de Homebrew si no hay ninguna aplicación de Microsoft instalada | Compartir Pantalla (`vnc://`) |
| Windows | `mstsc.exe` | TigerVNC, RealVNC, TightVNC o UltraVNC |
| Linux | Remmina o FreeRDP | `vncviewer` o Remmina |

Un aviso indica qué cliente se abrió o por qué no se pudo abrir ninguno y qué instalar.

**Nunca se escribe ni se pasa una contraseña al cliente.** El archivo `.rdp` contiene solo la dirección, el nombre de usuario y el modo de pantalla. Está en una carpeta privada (0700, el archivo 0600) y se borra después del arranque. Cada arranque tiene su propia carpeta y el archivo lleva el nombre de la sesión, así que el título de la ventana remota muestra el nombre de la sesión ([86c81bb](https://github.com/adramelech/MyXterm/commit/86c81bb)). Las sesiones de producción necesitan una segunda apertura.

Un ajuste opcional «via SSH» inicia un reenvío local a través de una sesión SSH guardada, con el motor de túneles, y dirige el cliente a `127.0.0.1`.

En el Mac de desarrollo, Compartir Pantalla y Windows App se iniciaron con las direcciones correctas, y el archivo `.rdp` había desaparecido 22 segundos después del arranque. A 28 de noviembre de 2026, los arranques en Windows y Linux y el camino completo «via SSH» solo están cubiertos por pruebas unitarias de los argumentos generados, sin comprobar en máquinas reales.

## Novedad: RDP en una pestaña de MyXterm (experimental)

El [modo en pestaña](/news/rdp-in-a-tab) muestra el escritorio de Windows en su propia pestaña, con la misma franja de identidad y las mismas reglas de teclado que un panel SSH. Está desactivado por defecto: se activa en **Settings → Remote desktop → "Open RDP sessions in a tab"**, o por sesión con **"Open in: MyXterm tab"**. VNC sigue abriéndose en el cliente del sistema.

- El protocolo lo gestiona [IronRDP](https://github.com/Devolutions/IronRDP) en un proceso auxiliar independiente por pestaña, de modo que un servidor problemático cuesta una sola pestaña.
- MyXterm comprueba él mismo el certificado del servidor. En la primera conexión se ven el certificado y su huella digital SHA-256 antes de enviar nada; después queda fijado, y un certificado cambiado detiene la conexión sin excepciones.
- La contraseña solo se lee después de aceptar el certificado, y solo dentro de Network Level Authentication, que es obligatoria por defecto.
- Probado en la CI contra xrdp, y a mano desde macOS a Windows Server 2022 el 28 de noviembre de 2026; los dos fallos de teclado encontrados allí se están corrigiendo. Sin probar todavía: la pestaña en escritorios Windows y Linux.
- Lo que falta: portapapeles, uso compartido de unidades e impresoras, audio, varios monitores, RD Gateway, reconexión automática y la pestaña a través de un túnel SSH (una sesión tunelizada se abre en el cliente del sistema).

Para lo que la pestaña aún no hace, el cliente del sistema sigue a un clic.

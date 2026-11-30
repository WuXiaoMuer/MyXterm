---
title: Paquetes para cada sistema operativo y por qué de momento no están firmados
slug: release-packages-unsigned
publish: 2027-03-29
summary: El workflow de versiones genera paquetes .deb, .rpm, AppImage, .dmg y .msi con un único SHA256SUMS. Ninguno está firmado todavía: qué significa y el plan.
source: 10ea9aafcf84
---

Desde el 28 de noviembre de 2026 el workflow de versiones de MyXterm genera paquetes instalables de verdad, no solo archivos zip ([503740a](https://github.com/adramelech/MyXterm/commit/503740a)). Ninguno está firmado, y esta publicación explica por qué.

## Qué se genera

En una sola ejecución de `release-build.yml`, con el perfil `release` y optimización completa en el enlazado:

| Sistema | Archivos |
|---|---|
| Linux x86_64 | `.tar.gz`, `.deb`, `.rpm`, AppImage |
| macOS Apple silicon | `.zip` y `.dmg` (MyXterm.app con un enlace a Aplicaciones) |
| Windows x86_64 | `.zip` y `.msi` (instalación para todo el equipo con una entrada en el menú Inicio) |

Un único archivo `SHA256SUMS` cubre todos. En Linux hay una entrada de escritorio y metadatos AppStream, y la ventana informa del id `org.myxterm.MyXterm` para que los docks la agrupen con su lanzador ([d2ab4b7](https://github.com/adramelech/MyXterm/commit/d2ab4b7)). Las compilaciones de versión muestran la versión de la etiqueta en `--version`, en la página About y en el Info.plist de macOS. Las herramientas de empaquetado están fijadas a versiones exactas, y la herramienta de AppImage y su runtime se comprueban contra sumas SHA-256 registradas antes de usarse.

El workflow también prueba lo que genera en los runners de CI. Comprueba los metadatos de `.deb` y `.rpm`, ejecuta el AppImage con `--version`, monta el `.dmg` y ejecuta la aplicación que contiene, e instala, ejecuta y desinstala el MSI. Una ejecución manual el 28 de noviembre [pasó](https://github.com/adramelech/MyXterm/actions/runs/46162473662). Una corrección del mismo día eliminó dependencias de bibliotecas duplicadas que las herramientas de `.deb` y `.rpm` ya detectan ([9d1aa43](https://github.com/adramelech/MyXterm/commit/9d1aa43)).

Subir una etiqueta `v*` termina en una versión preliminar en **borrador** que sigue siendo privada hasta que se revisa y se publica a mano. Una ejecución manual no publica nada. Cómo funciona todo se describe en la [guía de compilación](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/BUILD_GUIDE.md).

A 28 de noviembre de 2026 no existe ninguna etiqueta `v*`, así que no hay ninguna versión de MyXterm. Las versiones preliminares de GitHub Releases son compilaciones de prueba de la CI y lo indican.

## Por qué sin firmar

En Windows, SmartScreen muestra «Windows protegió su PC» y «Editor desconocido» para un programa sin firmar. En macOS, Gatekeeper se niega a abrir una aplicación descargada hasta que se permite en Ajustes del Sistema > Privacidad y seguridad. Solo una firma con un certificado en el que confíe el sistema operativo elimina esos avisos, y todas las formas de conseguirlo requieren la identidad del responsable del proyecto y, en el caso de Apple, una suscripción de pago. Por eso firmar es un paso que tiene que dar el responsable; la CI no puede hacerlo sola.

El plan está escrito en [SIGNING.md](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/release/SIGNING.md):

- **Windows:** SignPath Foundation, que firma proyectos de código abierto de forma gratuita. La solicitud se presentó el 28 de noviembre de 2026. También están previstos un paquete para Microsoft Store y winget, y ya existe un generador de manifiestos de winget ([0747db9](https://github.com/adramelech/MyXterm/commit/0747db9)).
- **macOS:** un certificado Developer ID y la notarización de Apple.
- **Linux:** sin barrera. Más adelante es posible tener repositorios apt y dnf firmados y Flathub.

Los pasos de CI para firmar están descritos en ese documento. Se activarán cuando existan los certificados.

Hasta entonces, la página de descarga etiqueta las versiones preliminares como «Descargar versión preliminar sin firmar», y cada versión preliminar de GitHub Releases incluye un archivo `SHA256SUMS` con el que comprobar la descarga. «Más información > Ejecutar de todas formas» en Windows, o «Abrir igualmente» en macOS, es aceptable para una versión preliminar verificada. No hay que desactivar SmartScreen ni Gatekeeper para ejecutar MyXterm, ni usar una versión preliminar contra hosts de producción.

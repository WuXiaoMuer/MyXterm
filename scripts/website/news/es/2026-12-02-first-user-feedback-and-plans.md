---
title: Los primeros usuarios prueban MyXterm. Esto es lo que pidieron
slug: first-user-feedback-and-plans
publish: 2026-12-02
kind: announcement
summary: Corregido: RDP integrado por defecto. En curso: copiar al seleccionar, el icono de Mac, cambiar contraseñas y etiquetas propias. Y el plan tras las pruebas RC.
source: fc05b2b763f2
---

Personas ajenas al proyecto usan ya las versiones preliminares y escriben en [GitHub Discussions](https://github.com/adramelech/MyXterm/discussions). Entre el 1 y el 2 de diciembre de 2026 llegaron seis hilos. Gracias. Este es el estado a la noche del 2 de diciembre.

## Qué pidieron quienes lo prueban

| Petición | Estado |
|---|---|
| Abrir sesiones RDP en un Mac sin la aplicación de Microsoft ([#89](https://github.com/adramelech/MyXterm/discussions/89)) | **Corregido** en [#93](https://github.com/adramelech/MyXterm/pull/93) |
| Copiar al seleccionar, como en PuTTY ([#90](https://github.com/adramelech/MyXterm/discussions/90)) | En curso, en revisión ([#95](https://github.com/adramelech/MyXterm/pull/95)) |
| Icono en blanco en el Dock con el macOS más reciente ([#88](https://github.com/adramelech/MyXterm/discussions/88)) | En curso, en revisión ([#96](https://github.com/adramelech/MyXterm/pull/96)) |
| Cambiar u olvidar una contraseña guardada ([#87](https://github.com/adramelech/MyXterm/discussions/87)) | En curso |
| Etiquetas de entorno propias junto a PROD ([#86](https://github.com/adramelech/MyXterm/discussions/86)) | En curso |
| Un plugin de Git ([#66](https://github.com/adramelech/MyXterm/discussions/66)) | Llegará con el sistema de plugins, más adelante |

Solo escribimos «corregido» cuando el pull request está fusionado.

**RDP.** Al abrir una sesión RDP guardada en un Mac, se pedía instalar Windows App, aunque MyXterm tiene su propia pestaña RDP. Ahora las sesiones RDP se abren por defecto en esa pestaña. **Settings → Remote desktop → RDP client** cambia entre Built-in y System app, y cada sesión tiene su propia opción **Open in**. Quedan dos límites: una sesión que pasa por un túnel SSH sigue necesitando la aplicación del sistema, y VNC sigue abriéndose en el visor del sistema. El cambio entra en la próxima versión preliminar.

**En curso.** Copiar al seleccionar será un ajuste desactivado por defecto, con pegado opcional en un botón del ratón; pegar en PROD seguirá pidiendo confirmación. El icono nuevo usa el formato que esperan las versiones recientes de macOS. No hemos visto el icono en blanco en macOS 26, así que pediremos confirmación a quien lo informó. **Change password** y **Forget password** llegan al editor de sesiones y a la ventana Credentials. Las etiquetas propias (DEV, QA, DR, un cliente) tendrán color propio y una marca opcional «como producción», con las confirmaciones de PROD. Mientras no haya plugins, `git`, `lazygit` y `tig` funcionan en cualquier pestaña.

## Qué encontraron las pruebas de la versión candidata

Las pruebas manuales independientes de la primera compilación candidata en macOS, Windows y Linux encontraron problemas reales, y RC1 no saldrá con ellos:

- En macOS, guardar una credencial podía bloquear la aplicación.
- **Remember password** no siempre funcionaba.
- Una de las vías de pegado en una sesión PROD se saltaba la protección de pegado.
- Los paquetes portables de Linux fallaban al arrancar.
- Una pestaña RDP no siempre se redibujaba tras cambiar de tamaño.

Ninguno está corregido todavía.

## Descargas firmadas para Mac: en curso

MyXterm ya tiene una cuenta de Apple Developer y un certificado Developer ID. La firma y la notarización en la CI están en revisión ([#98](https://github.com/adramelech/MyXterm/pull/98)). A partir de la primera compilación posterior a esa fusión, las descargas para Mac estarán firmadas con Developer ID y notarizadas por Apple, así que se abrirán sin el aviso de «dañada» o de «desarrollador no identificado». No usaremos la Mac App Store: su sandbox bloquea los shells, ssh-agent, los puertos serie y `~/.ssh`. En su lugar, está previsto Homebrew.

## Qué viene y cuándo

Todo esto está **previsto**. Las fechas son aproximadas y pueden cambiar.

| Cuándo (aproximado) | Qué |
|---|---|
| Diciembre de 2026 | **RC1**, tras las correcciones de arriba y el nuevo icono de Mac. |
| Diciembre de 2026 o enero de 2027 | **RC2**, para probar dentro de la aplicación los avisos de actualización firmados. Las claves de firma de actualizaciones del propietario ya están integradas ([#94](https://github.com/adramelech/MyXterm/pull/94)), así que RC1 podrá enterarse de que existe RC2. |
| Primer trimestre de 2027 | La Microsoft Store; Homebrew para macOS. |
| 2027 | El sistema de plugins (y Git con él), una pantalla para la bóveda, VNC integrado. |

La [hoja de ruta](/roadmap) recoge el mismo plan.

## Cuéntenos qué falta

¿Ha probado una versión preliminar? Cuéntenos qué falló o qué echa de menos en [GitHub Discussions](https://github.com/adramelech/MyXterm/discussions). En las capturas, conviene ocultar nombres de host y direcciones.

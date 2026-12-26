<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../icons/portrove/portrove-white-lockup.svg">
    <img alt="Portrove" src="../icons/portrove/portrove-black-lockup.svg" width="265">
  </picture>

  <p><a href="../README.md">English</a> · <strong>Español</strong></p>

  <p><strong>Descubre qué sigue activo en localhost. Detén solo el servidor que ya no necesitas.</strong><br>
  Una aplicación para Windows que organiza tus proyectos, puertos y servicios locales, incluidos los que inicia tu asistente de IA.</p>

  <p>
    <a href="https://github.com/Dist6/portrove/actions/workflows/windows.yml"><img alt="Compilación de Windows" src="https://github.com/Dist6/portrove/actions/workflows/windows.yml/badge.svg?branch=main"></a>
    <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-0078D4?style=flat">
    <a href="https://github.com/Dist6/portrove/blob/main/Cargo.toml"><img alt="Rust" src="https://img.shields.io/badge/Rust-343A40?logo=rust&amp;logoColor=white"></a>
    <a href="../LICENSE"><img alt="Licencia MIT" src="https://img.shields.io/badge/Licencia-MIT-287C56"></a>
  </p>

  <p><a href="#primeros-pasos">Primeros pasos</a> · <a href="#asistentes-de-ia">Asistentes de IA</a> · <a href="../CONTRIBUTING.md">Contribuir</a> · <a href="https://github.com/Dist6/portrove/issues/new/choose">Abrir una incidencia</a></p>

  <picture><source media="(prefers-color-scheme: dark)" srcset="screenshots/projects-dark.png"><img width="48%" src="screenshots/projects-light.png" alt="Projects muestra Atlas Store en el puerto 5173 y las pruebas de Field Notes iniciadas por MCP."></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="screenshots/processes-dark.png"><img width="48%" src="screenshots/processes-light.png" alt="Processes muestra la memoria, la CPU, el tiempo restante y los controles Keep y Stop de Field Notes."></picture>
</div>

## Dos servidores llamados `node.exe`

Abriste **Atlas Store** en el puerto 5173. Tu asistente inició **Field Notes** para probar la interfaz. La prueba terminó y ambos servidores siguen activos. ¿Cuál puedes cerrar?

En las capturas, **Field Notes** tiene un temporizador de ocho minutos y la etiqueta **MCP · UI tests**. Pulsa **Stop** en esa fila y Atlas Store seguirá funcionando. Si todavía necesitas Field Notes, pulsa **Keep**.

Las capturas son de la aplicación real en Windows con proyectos de ejemplo. Portrove solo puede detener los servicios que administra. Los servidores iniciados directamente en una terminal son de solo lectura, incluso si el comando lo ejecutó un asistente de IA.

## Primeros pasos

**Windows x64 · Versión preliminar disponible como código fuente.** Instala Git, Rust mediante rustup y Visual Studio Build Tools con las herramientas de desarrollo de escritorio con C++. Ejecuta estos comandos en PowerShell.

```powershell
git clone https://github.com/Dist6/portrove.git
cd portrove
rustup toolchain install 1.98.1 --profile minimal
cargo +1.98.1 build --locked --release
.\target\release\portrove.exe
```

### Inicia tu primer proyecto

1. Arrastra una carpeta de confianza a **Projects**. Revisa el comando sugerido. **Add only** guarda el proyecto sin ejecutar nada.
2. Pulsa **Add & start** y luego **Open** cuando el servidor esté listo. Si falla el inicio, abre **Logs → Diagnose**.
3. Guarda en favoritos la dirección de **Setup → Local address**. Con el puerto predeterminado del supervisor, `atlas-store` puede seguir disponible en `http://atlas-store.localhost:47831` aunque cambie el puerto del servidor.

Cerrar la ventana normalmente deja los servicios activos en la bandeja. **Settings → Quit Portrove** detiene todas las ejecuciones administradas. Para recibir avisos sin sonido, desactiva **Settings → Monitoring → Notification sounds**.

## ¿Qué más puedo revisar?

| Si necesitas… | Abre |
| --- | --- |
| Averiguar qué ocupa un puerto | **Ports** para identificar el proceso y copiar la dirección. **Processes → Find apps** sugiere carpetas cuando hay información suficiente. |
| Iniciar la interfaz y la API juntas | **Setup → Linked services** para elegir el orden de inicio y reutilizar servicios activos. |
| Entender por qué tu equipo va lento | **Processes** para ver CPU, memoria y tiempo de ejecución. **Activity** para consultar el historial y los registros. |
| Revisar cómo cambia el proyecto | **Repository** para commits y worktrees locales, **Stack** para dependencias y **Setup** para el espacio en disco. |
| Elegir dónde probar una app Android | **Android** para revisar perfiles de emuladores, aplicaciones instaladas y espacio disponible en dispositivos conectados. |

<details>
<summary>Cómo consultar las versiones instaladas</summary>

<p align="center"><img width="440" src="screenshots/versions.png" alt="Hay una actualización para React. Portrove no detectó la versión instalada de Express."></p>

**Stack → Versions** distingue las versiones instaladas de las declaradas. La búsqueda de actualizaciones envía los nombres de paquetes reconocidos al registro público de npm. Evítala con paquetes privados. Portrove deja la instalación y las migraciones en tus manos.

</details>

## Asistentes de IA

Puedes usar Portrove sin un asistente. Si conectas uno mediante el servidor local [MCP](https://modelcontextprotocol.io/), ambos verán los mismos proyectos, temporizadores y registros. Conecta solo clientes de confianza, ya que podrán ejecutar los comandos guardados.

En **Settings → MCP**, selecciona **Codex**, pulsa **Set up Codex** y reinicia el cliente. Mantén el ejecutable en la misma ruta. Prueba este mensaje en un proyecto registrado.

> Usa Portrove para comprobar si el proyecto ya está funcionando. Si está activo, reutilízalo. Si hace falta, inícialo para la prueba. Al terminar, detén solo lo que hayas iniciado y dime qué sigue activo.

Las ejecuciones por MCP normalmente caducan a los 30 minutos o cuando se cierra la conexión. Terminar un turno de chat puede dejar la conexión abierta. El asistente solo puede detener las ejecuciones de su propia conexión.

<details>
<summary>Plugin opcional de Codex y otros clientes</summary>

Para instalar el plugin local con la skill de Portrove, ejecuta este comando desde la raíz del repositorio con Codex CLI instalado. Elige un único método de configuración para evitar registros duplicados.

```powershell
.\integrations\install-codex.ps1 -Binary .\target\release\portrove.exe
```

Para Claude Code, registra el servidor en el proyecto donde quieras usarlo. Sustituye la ruta de ejemplo por la del ejecutable.

```powershell
claude mcp add --scope local --transport stdio portrove -- "C:\Tools\Portrove\portrove.exe" mcp
claude mcp get portrove
```

La compatibilidad con Claude Code y Antigravity es experimental.

</details>

## Guía del proyecto

<details>
<summary>Puertos, servicios, diagnóstico, almacenamiento y Android</summary>

- Usa **Ctrl+K** para buscar. **Processes → Find apps** propone carpetas asociadas a procesos locales. Los procesos externos son de solo lectura.
- En **Setup → Linked services**, enlaza primero las dependencias y al final inicia el grupo. El orden de inicio no garantiza que una base de datos ya acepte conexiones.
- En **Setup → Local address**, copia la dirección con el nombre del proyecto. El puerto habitual de Portrove es 47831. Para compartir con un teléfono usa solo una red de confianza.
- **Stack → Check packages and environment** muestra versiones locales. **Stack → Versions → Check for updates** envía los nombres de paquetes Node reconocidos al registro público de npm. Evita consultarlo con paquetes privados.
- **Setup → Disk usage** permite enviar ciertas cachés a la papelera previa confirmación. Cierra antes las compilaciones externas.
- En **Android → Manage**, reserva **Testing** para pruebas y **Primary** para tu equipo principal. Otros clientes de ADB no están sujetos a esta preferencia.
- **Logs → Diagnose** permite comprobar la respuesta HTTP local. **Copy for AI** copia un resumen sin los registros completos.

</details>

<details>
<summary>Instalación, actualizaciones y migración</summary>

Si generaste un ZIP local, descomprímelo y abre **portrove.exe** o usa **Install.cmd** para instalar Portrove en tu cuenta. Esta versión preliminar aún no tiene firma digital.

Sal por completo de la versión anterior antes de abrir Portrove. Al primer inicio se copian proyectos, preferencias, iconos, perfiles Android e historial a `%LOCALAPPDATA%\Portrove\data`. Se conserva la carpeta original, incluidos los registros antiguos. Si ya tienes una integración MCP, desactiva la anterior y vuelve a configurarla con el nuevo ejecutable.

Sal de Portrove antes de instalar una versión nueva. Para desinstalar, ejecuta **.\Install.ps1 -Uninstall** desde el ZIP extraído. El perfil local y la integración de Codex se conservan. Consulta las [instrucciones de compilación y pruebas](../README.md) y la [licencia MIT del código propio](../LICENSE).

</details>

## Comunidad

¿Encontraste un problema? [Abre una incidencia](https://github.com/Dist6/portrove/issues/new/choose) en español o inglés. Para proponer cambios, consulta la [guía de contribución](../CONTRIBUTING.md). [Informa de problemas de seguridad en privado](../SECURITY.md).

## Licencia y créditos

Ripple y Drop son sonidos de notificación creados con ElevenLabs que se reproducen localmente.

El código propio de Portrove se distribuye bajo la [licencia MIT](../LICENSE). Los componentes de terceros conservan sus licencias.

<details>
<summary>Software de terceros, iconos y tipografías</summary>

[Solar](https://www.figma.com/community/file/1166831539721848736) por 480 Design, bajo [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Portrove empaqueta una selección de SVG de [Iconify](https://icon-sets.iconify.design/solar/) en `ui/solar.svg`.

Portrove incluye [Geist y Geist Mono 1.9.2](https://github.com/vercel/geist-font) con la licencia SIL Open Font License 1.1 en `ui/fonts/OFL.txt`.

La interfaz de escritorio se creó con [Slint](https://slint.dev/). Su [licencia para aplicaciones de escritorio](https://slint.dev/faqs) describe los requisitos de atribución al distribuir con la opción libre de regalías.

Los iconos de [Codex](https://lobehub.com/icons/codex) y [Claude](https://lobehub.com/icons/claude) provienen de LobeHub. El icono de Antigravity proviene de los [recursos de prensa de Google](https://antigravity.google/press). Android is a trademark of Google LLC. The Android robot is reproduced or modified from work created and shared by Google and used according to terms described in the [Creative Commons 3.0 Attribution License](https://creativecommons.org/licenses/by/3.0/).

</details>

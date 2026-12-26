<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../icons/portrove/portrove-white-lockup.svg">
    <img alt="Portrove" src="../icons/portrove/portrove-black-lockup.svg" width="265">
  </picture>

  <p><a href="../README.md">English</a> · <strong>Español</strong></p>

  <h2>¿Qué dejó tu asistente de IA funcionando en tu PC?</h2>
  <p>Portrove es una aplicación ligera para Windows. Cuando tu asistente inicia servidores a través de Portrove, ves a qué proyecto pertenece cada uno y cuánto consume. Puedes detener los que ya no necesitas.</p>

  <h3><a href="https://github.com/Dist6/portrove/releases/download/v0.2.0-beta.1/Portrove-0.2.0-beta.1-windows-x64.zip">Descargar para Windows x64 ↓</a></h3>
  <p>Portrove 0.2.0 Beta 1 · ZIP · 13 MB · <a href="https://github.com/Dist6/portrove/releases/tag/v0.2.0-beta.1">Notas de la beta</a></p>

  <p>
    <a href="https://github.com/Dist6/portrove/actions/workflows/windows.yml"><img alt="Compilación de Windows" src="https://github.com/Dist6/portrove/actions/workflows/windows.yml/badge.svg?branch=main"></a>
    <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-0078D4?style=flat">
    <a href="https://github.com/Dist6/portrove/blob/main/Cargo.toml"><img alt="Rust" src="https://img.shields.io/badge/Rust-343A40?logo=rust&amp;logoColor=white"></a>
    <a href="../LICENSE"><img alt="Licencia MIT" src="https://img.shields.io/badge/Licencia-MIT-287C56"></a>
  </p>

  <p><a href="#primeros-pasos">Primeros pasos</a> · <a href="#asistentes-de-ia">Asistentes de IA</a> · <a href="../CONTRIBUTING.md">Contribuir</a> · <a href="https://github.com/Dist6/portrove/issues/new/choose">Abrir una incidencia</a></p>
</div>

Le pides a Codex que abra tu tienda para revisar un cambio. Después pruebas los pagos y el panel de ventas. Cuando terminas, cambias de proyecto. **Solo cuando tu PC empieza a ir lento descubres que los tres servidores siguen consumiendo memoria.** En el Administrador de tareas los tres se llaman `node.exe`. ¿Cuál puedes cerrar?

## Las mismas tres pruebas, con y sin Portrove

Conecta tu asistente a Portrove mediante **MCP**, la conexión que le permite consultar y controlar tus servidores desde el chat. Pídele que inicie las pruebas a través de Portrove y que al terminar deje abierta solo la tienda.

![Sin Portrove quedan tres procesos node.exe. Con Portrove el asistente detuvo el servidor de pagos y el panel de ventas. La tienda sigue activa en el puerto 5173.](test-run.es.svg)

*Los proyectos, el puerto y el consumo son ilustrativos.*

### Pregúntalo desde el mismo chat

> Consulta en Portrove qué se inició hoy, qué se detuvo y qué sigue activo. Dime qué puerto y cuánta memoria usa cada servidor activo.

En **Activity** puedes revisar cuándo se inició cada servidor y cómo terminó. En **Processes** ves cuáles siguen activos y puedes detenerlos tú mismo.

**Si el asistente se olvida de cerrar un servidor**, Portrove detiene por defecto las ejecuciones temporales iniciadas por MCP a los 30 minutos o cuando se cierra la conexión, lo que ocurra primero. El asistente puede terminar de responder y seguir conectado.

## Tus proyectos y sus servidores en Windows

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="screenshots/projects-dark.png"><img width="48%" src="screenshots/projects-light.png" alt="Hay dos proyectos activos de cuatro guardados. Uno tiene un temporizador."></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="screenshots/processes-dark.png"><img width="48%" src="screenshots/processes-light.png" alt="Memoria, CPU y tiempo restante de la prueba, con los controles Keep y Stop."></picture>
</div>

| Si quieres… | Abre… |
| --- | --- |
| Volver a abrir tu web sin recordar el comando ni la dirección | **Projects** (izquierda). Elige tu proyecto y pulsa **Start** y luego **Open**. |
| Saber qué consume memoria o CPU | **Processes** (derecha). Busca el proyecto y revisa cuánto lleva activo. |
| Seguir probando o terminar ahora | **Keep** cancela el temporizador. **Stop** detiene esa ejecución y los procesos que creó. |
| Averiguar por qué un puerto está ocupado | **Ports** muestra qué programa lo usa. **Find apps** puede sugerir su carpeta. |

Las capturas usan proyectos de ejemplo. Puedes usar Portrove sin IA. Si un servidor se inició fuera de Portrove, puedes consultar su puerto y proceso, pero Portrove no lo detiene ni puede saber con certeza qué chat lo abrió.

## Primeros pasos

[Descarga el ZIP para Windows x64](https://github.com/Dist6/portrove/releases/download/v0.2.0-beta.1/Portrove-0.2.0-beta.1-windows-x64.zip), extrae todos los archivos y abre `portrove.exe`. Si prefieres tener un acceso en el menú Inicio, ejecuta `Install.cmd`. La beta aún no tiene firma digital.

<details>
<summary>Opcional · Compilar desde el código fuente</summary>

Para compilar la aplicación necesitas Windows de 64 bits, Git, Rust instalado con rustup y Visual Studio Build Tools con la opción **Desarrollo para el escritorio con C++**.

Ejecuta estos comandos en la carpeta donde guardas tus proyectos. La primera compilación descarga las dependencias. Después puedes abrir `target\release\portrove.exe` directamente.

```powershell
git clone https://github.com/Dist6/portrove.git
cd portrove
rustup toolchain install 1.98.1 --profile minimal
cargo +1.98.1 build --locked --release
.\target\release\portrove.exe
```

</details>

### Inicia tu primer proyecto

1. **Elige la carpeta.** Arrastra a **Projects** la carpeta que contiene los archivos de una aplicación de confianza o pulsa **Add project**.
2. **Revisa el comando de inicio.** Es la instrucción que normalmente escribirías en una terminal. Portrove te sugiere una cuando reconoce el proyecto. Si tienes dudas, pulsa **Add only** para guardarlo sin ejecutar nada. Puedes consultar las instrucciones del proyecto y cambiar el comando después en **Setup → Edit project**.
3. **Prueba la aplicación.** Pulsa **Add & start** o **Start** si ya la guardaste. Si tiene una página web, pulsa **Open** para verla. Si falla el inicio, abre **Logs → Diagnose** para investigar el motivo.
4. **Decide cuándo detenerla.** Pulsa **Stop** cuando termines. Si necesitas dejarla un rato más, elige **Setup → Stop in 30 minutes** para que se detenga sola.

Por defecto, al cerrar la ventana, Portrove sigue activo en la bandeja de Windows. **Settings → Quit Portrove** detiene todos los servicios que administra. En **Settings → Monitoring → Notification sounds** puedes silenciar los recordatorios y avisos de error.

## Trabajar con varios proyectos

### Usa siempre el mismo marcador del navegador

El puerto es el número que aparece después de `localhost`. Si dos servidores intentan usar la misma dirección y puerto, uno podría no arrancar. En **Ports** puedes ver qué programa ocupa ese puerto. Si tu proyecto requiere uno concreto, configúralo en **Setup → Edit project**.

Para una aplicación web, abre **Setup → Local address and HTTPS** y guarda en favoritos la dirección con el nombre del proyecto. Por ejemplo, `http://store.localhost:47831` puede seguir abriendo tu tienda aunque cambie el puerto del servidor. Portrove debe estar activo para dirigir la visita al puerto correcto.

### Inicia juntas las partes de tu aplicación

Una tienda puede tener un programa que muestra las páginas y otro que entrega los datos de los productos. Registra ambos y usa **Setup → Linked services** para elegir en qué orden arrancan. Portrove puede reutilizar un servicio que ya está activo. Si inicias una base de datos primero, recuerda que puede tardar unos segundos en aceptar conexiones.

### Averigua qué cambió

| Lo que quieres saber | Dónde mirarlo |
| --- | --- |
| ¿Por qué se detuvo la aplicación? | **Activity** muestra el historial y el resultado de cada ejecución. **Logs** permite leer los mensajes de esa ejecución. |
| ¿Qué tecnologías usa el proyecto? | **Stack** identifica las tecnologías y las versiones de los paquetes que encuentra en tu equipo. |
| ¿Cuánto espacio ocupa? | **Setup → Disk usage** mide la carpeta del proyecto. En **Processes** puedes ver la memoria que consume al ejecutarse. |
| ¿Qué versión del código estoy probando? | **Repository** muestra los cambios guardados en Git, las etiquetas y los *worktrees*. Un *worktree* es otra carpeta que te permite trabajar en una rama distinta del mismo repositorio. |

<details>
<summary>Cómo consultar las versiones instaladas</summary>

<p align="center"><img width="440" src="screenshots/versions.png" alt="Hay una actualización para React. Portrove no detectó la versión instalada de Express."></p>

**Stack → Versions** distingue las versiones instaladas de las declaradas. La búsqueda de actualizaciones envía los nombres de paquetes reconocidos al registro público de npm. Evítala con paquetes privados. Portrove deja la instalación y las migraciones en tus manos.

</details>

### Elige dónde probar una aplicación Android

Abre **Android** para ver los emuladores y dispositivos conectados. Puedes consultar las aplicaciones instaladas y el espacio disponible en un dispositivo autorizado. Marca un emulador como **Testing** para darle prioridad en las pruebas o como **Primary** para excluirlo de las recomendaciones y de los inicios mediante asistentes. Esta preferencia solo se aplica dentro de Portrove.

## Asistentes de IA

**MCP** es la conexión que permite al asistente consultar qué está activo, leer registros y ejecutar comandos guardados. Conecta solo clientes de confianza.

1. Deja `portrove.exe` en una ubicación estable. En **Settings → MCP**, selecciona **Codex** y pulsa **Set up Codex**.
2. Reinicia Codex, abre un proyecto que ya hayas agregado a Portrove y prueba este mensaje.

> Usa Portrove para comprobar si el proyecto ya está funcionando. Si está activo, reutilízalo. Si hace falta, inícialo para la prueba. Al terminar, detén solo lo que hayas iniciado y dime qué sigue activo.

La integración con Codex se configura desde Portrove. La compatibilidad con Claude Code y Antigravity es experimental.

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

Usa el mismo mensaje de prueba para comprobar que el cliente puede consultar tus proyectos.

</details>

## Más controles del proyecto

<details>
<summary>Diagnóstico, limpieza de archivos y acceso desde la red local</summary>

- **Logs → Diagnose** explica problemas habituales de inicio. **Copy for AI** copia un resumen sin incluir los registros completos. Que el servidor responda a una solicitud no garantiza que toda la aplicación funcione.
- **Setup → Disk usage** permite enviar a la Papelera algunas cachés de compilación de Vite, Next.js y Rust, previa confirmación. Cierra las compilaciones activas primero. Los archivos en la Papelera siguen ocupando espacio.
- **Setup → Local address and HTTPS** ofrece una configuración de ejemplo para Caddy. Para acceder desde el teléfono, el servidor debe escuchar en todas las interfaces IPv4. Comparte la aplicación solo en redes de confianza.
- **Ctrl+K** abre la búsqueda. **Ctrl+N** abre el selector de carpetas.

</details>

<details>
<summary>Instalación, actualizaciones y migración</summary>

Si generaste un ZIP local, descomprímelo y abre **portrove.exe** o usa **Install.cmd** para instalar Portrove en tu cuenta. Esta versión preliminar aún no tiene firma digital.

Sal por completo de la versión anterior antes de abrir Portrove. Al primer inicio se copian proyectos, preferencias, iconos, perfiles Android e historial a `%LOCALAPPDATA%\Portrove\data`. Se conserva la carpeta original, incluidos los registros antiguos. Si ya tienes una integración MCP, desactiva la anterior y vuelve a configurarla con el nuevo ejecutable.

Sal de Portrove antes de instalar una versión nueva. Para desinstalar, ejecuta **.\Install.ps1 -Uninstall** desde el ZIP extraído. El perfil local y la integración de Codex se conservan. Consulta las [instrucciones de compilación y pruebas](../README.md#build-and-verify) y la [licencia MIT del código propio](../LICENSE).

</details>

## Comunidad

[Abrir una incidencia](https://github.com/Dist6/portrove/issues/new/choose) · [Contribuir](../CONTRIBUTING.md) · [Informar de una vulnerabilidad en privado](../SECURITY.md)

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

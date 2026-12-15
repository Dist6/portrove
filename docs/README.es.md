<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../icons/portrove/portrove-white-lockup.svg">
    <img alt="Portrove" src="../icons/portrove/portrove-black-lockup.svg" width="265">
  </picture>

  <p><a href="../README.md">English</a> · <strong>Español</strong></p>

  <p><strong>Gestiona tus proyectos de localhost en un solo panel de Windows.</strong><br>
  Abre tus aplicaciones por nombre, identifica qué puertos usan y detén los servidores temporales que inician tus asistentes de IA.</p>

  <p>
    <a href="https://github.com/Dist6/portrove/actions/workflows/windows.yml"><img alt="Compilación de Windows" src="https://github.com/Dist6/portrove/actions/workflows/windows.yml/badge.svg?branch=main"></a>
    <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-0078D4?style=flat">
    <a href="https://github.com/Dist6/portrove/blob/main/Cargo.toml"><img alt="Rust" src="https://img.shields.io/badge/Rust-343A40?logo=rust&amp;logoColor=white"></a>
    <a href="../LICENSE"><img alt="Licencia MIT" src="https://img.shields.io/badge/Licencia-MIT-287C56"></a>
  </p>

  <p>
    <a href="#primeros-pasos">Primeros pasos</a> ·
    <a href="#asistentes-de-ia">Asistentes de IA</a> ·
    <a href="../CONTRIBUTING.md">Contribuir</a> ·
    <a href="https://github.com/Dist6/portrove/issues/new/choose">Abrir una incidencia</a>
  </p>

  <picture>
    <source media="(max-width: 650px)" srcset="mobile.es.svg">
    <img src="workflow.es.svg" width="100%" alt="Alpine Shop inicia una tienda en el puerto 5173 y una API en el 3000. Un servidor de prueba independiente libera el puerto 4173 a los 30 minutos.">
  </picture>
</div>

## Cómo funciona

1. **Elige una carpeta.** Revisa el comando sugerido y reserva un puerto. Agregar un proyecto no ejecuta sus scripts.
2. **Inicia los servicios.** Vincula la API con el frontend, elige el orden de inicio y abre la aplicación por nombre. Revisa la CPU, la memoria y los registros en el mismo panel.
3. **Termina una prueba.** Las ejecuciones temporales del asistente suelen detenerse a los 30 minutos o al cerrarse la conexión MCP. Usa **Keep running** para conservar una. Los servidores iniciados fuera de Portrove son de solo lectura.

¿Trabajas con Android? Consulta los emuladores disponibles, revisa su espacio libre y elige uno para pruebas.

<details>
<summary>Ver el panel con seis proyectos de ejemplo</summary>

<p align="center">
  <img src="quick-panel.png" width="450" alt="Panel de Portrove con seis proyectos, un servidor activo y su consumo de memoria y CPU">
</p>

</details>

## Primeros pasos

El proyecto se distribuye como código fuente. Necesitas Windows x64, Git, Rust con la cadena de herramientas MSVC y las herramientas de compilación de C++ de Visual Studio. Abre PowerShell y ejecuta estos comandos.

```powershell
git clone https://github.com/Dist6/portrove.git
cd portrove
rustup toolchain install 1.98.1 --profile minimal
cargo +1.98.1 build --locked --release
.\target\release\portrove.exe
```

### Inicia tu primer proyecto

1. Pulsa **Ctrl+N** y elige una carpeta de confianza. Agregarla no ejecuta sus scripts.
2. Revisa el comando sugerido en **Edit**. Si hay varias opciones o ninguna, abre **Set up** para elegir o escribir un comando.
3. Pulsa **Start**. La flecha abre la aplicación en el navegador. Si el inicio falla, abre **Tools → Diagnose**.
4. Usa el cuadrado rojo para detener el servidor. Al cerrar la ventana, los servicios suelen seguir activos en la bandeja. **Settings → Quit Portrove** detiene todos los que administra Portrove.

Pulsa **Ctrl+K** para cambiar de proyecto. Abre **Workspace** para consultar los puertos, procesos, dispositivos Android y el historial de ejecuciones.

## Asistentes de IA

Portrove ofrece un servidor local compatible con [Model Context Protocol (MCP)](https://modelcontextprotocol.io/). El panel y tu asistente comparten la misma lista de proyectos en ejecución.

### Codex

Si tienes instalada la CLI de Codex, ejecuta este comando desde la raíz del repositorio después de compilar Portrove.

```powershell
.\integrations\install-codex.ps1 -Binary .\target\release\portrove.exe
```

Si descomprimiste un ZIP portátil, usa `.\portrove.exe` como ruta. Si instalaste Portrove, usa como ruta del ejecutable **%LOCALAPPDATA%\Programs\Portrove\portrove.exe**, expandiendo la variable de entorno. Reinicia Codex y solicita **portrove_status**. El plugin incluye la skill y la configuración MCP. Para configurar solo MCP, usa **AI assistants**. Claude Code y Antigravity son experimentales.

Las pruebas temporales suelen terminar al cerrarse la conexión MCP o a los 30 minutos. Cancelar un mensaje puede dejar la conexión abierta. Usa **Keep running** para conservar una ejecución.

### Claude Code

Después de compilar, ejecuta estos comandos en la raíz del repositorio. La configuración se limita al proyecto actual. Para usarlo en otro proyecto, ejecuta los comandos allí con la ruta absoluta del ejecutable.

```powershell
claude mcp add --scope local --transport stdio portrove -- (Resolve-Path .\target\release\portrove.exe).Path mcp
claude mcp get portrove
```

Se comprobó la conexión local con Claude Code 2.1.79. Falta validar el flujo completo con el modelo. Para quitar la integración, usa `claude mcp remove --scope local portrove`.

## Guía del proyecto

<details>
<summary>Puertos, servicios, diagnóstico, almacenamiento y Android</summary>

- Usa **Ctrl+K** para buscar. **Discover** propone carpetas asociadas a procesos locales. Los procesos externos son de solo lectura.
- En **Tools → Services**, enlaza primero las dependencias y al final inicia el grupo. El orden de inicio no garantiza que una base de datos ya acepte conexiones.
- En **Tools → Local address**, copia la dirección con el nombre del proyecto. El puerto habitual de Portrove es 47831. Para compartir con un teléfono usa solo una red de confianza.
- **Requirements** muestra versiones locales. **Latest** envía el nombre elegido al registro público de npm. Evita consultarlo con paquetes privados.
- **Storage** permite enviar ciertas cachés a la papelera previa confirmación. Cierra antes las compilaciones externas.
- En **Workspace → Android → Manage**, reserva **Testing** para pruebas y **Primary** para tu equipo principal. Otros clientes de ADB no están sujetos a esta preferencia.
- **Tools → Diagnose** permite comprobar la respuesta HTTP local. **Copy for AI** copia un resumen sin los registros completos.

</details>

<details>
<summary>Instalación, actualizaciones y migración</summary>

Si generaste un ZIP local, descomprímelo y abre **portrove.exe** o usa **Install.cmd** para instalar Portrove en tu cuenta. Esta versión preliminar aún no tiene firma digital.

Sal por completo de la versión anterior antes de abrir Portrove. Al primer inicio se copian proyectos, preferencias, iconos, perfiles Android e historial a `%LOCALAPPDATA%\Portrove\data`. Se conserva la carpeta original, incluidos los registros antiguos. Si ya tienes una integración MCP, desactiva la anterior y vuelve a configurarla con el nuevo ejecutable.

Sal de Portrove antes de instalar una versión nueva. Para desinstalar, ejecuta **.\Install.ps1 -Uninstall** desde el ZIP extraído. El perfil local y la integración de Codex se conservan. Consulta las [instrucciones de compilación y pruebas](../README.md) y la [licencia MIT del código propio](../LICENSE).

</details>

## Comunidad

| Quiero… | Por dónde empezar |
| --- | --- |
| Informar de un error o sugerir una mejora | [Abre una incidencia](https://github.com/Dist6/portrove/issues/new/choose) en español o inglés. |
| Contribuir al proyecto | Lee la [guía de contribución](../CONTRIBUTING.md) y trabaja en una rama. |
| Informar de una vulnerabilidad | Consulta la [política de seguridad](../SECURITY.md) y envía un informe privado. |
| Administrar el repositorio | Consulta la [guía de mantenimiento](maintaining.es.md). |

## Licencia y créditos

El código propio de Portrove se distribuye bajo la [licencia MIT](../LICENSE). Los componentes de terceros conservan sus licencias.

<details>
<summary>Software de terceros, iconos y tipografías</summary>

[Solar](https://www.figma.com/community/file/1166831539721848736) por 480 Design, bajo [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Portrove empaqueta una selección de SVG de [Iconify](https://icon-sets.iconify.design/solar/) en `ui/solar.svg`.

Portrove incluye [Geist y Geist Mono 1.9.2](https://github.com/vercel/geist-font) con la licencia SIL Open Font License 1.1 en `ui/fonts/OFL.txt`.

La interfaz de escritorio se creó con [Slint](https://slint.dev/). Su [licencia para aplicaciones de escritorio](https://slint.dev/faqs) describe los requisitos de atribución al distribuir con la opción libre de regalías.

Los iconos de [Codex](https://lobehub.com/icons/codex) y [Claude](https://lobehub.com/icons/claude) provienen de LobeHub. El icono de Antigravity proviene de los [recursos de prensa de Google](https://antigravity.google/press). Android is a trademark of Google LLC. The Android robot is reproduced or modified from work created and shared by Google and used according to terms described in the [Creative Commons 3.0 Attribution License](https://creativecommons.org/licenses/by/3.0/).

</details>

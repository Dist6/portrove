# Portrove

Portrove reúne tus proyectos locales de Windows en un panel compacto. Elige una carpeta, inicia tu aplicación y comprueba qué sigue funcionando cuando terminas.

En el panel puedes buscar por nombre, alias o puerto y filtrar por **Running**, **Pinned** o **All**. Pulsa una fila para ver sus detalles. La carpeta abre el Explorador de Windows, el triángulo inicia el proyecto y el cuadrado rojo lo detiene. La flecha diagonal abre la aplicación en el navegador cuando está disponible. Pasa el cursor sobre cada icono para ver su función. **Workspace** amplía la misma ventana con puertos, procesos, Android e historial. En esa vista puedes cambiar de lista a cuadrícula desde **…**.

## Tu primer proyecto

El repositorio público incluye solo el código fuente. Para compilar en Windows x64, instala Rust y las herramientas de C++ de Visual Studio. En la raíz del repositorio ejecuta lo siguiente.

```powershell
rustup toolchain install 1.98.1 --profile minimal
cargo +1.98.1 build --locked --release
.\target\release\portrove.exe
```

1. Si generaste un ZIP local, descomprímelo y abre **portrove.exe** o usa **Install.cmd** para instalar Portrove en tu cuenta. Esta versión preliminar aún no tiene firma digital.
2. Pulsa **Ctrl+N** y elige la carpeta de un proyecto de confianza. Agregarlo no ejecuta sus scripts.
3. Si ves **Set up**, elige o escribe el comando de inicio. Si Portrove encontró una única opción, revisa el comando en **Edit**. Ahí también puedes reservar el puerto.
4. Pulsa **Start**. La flecha abre la aplicación en el navegador y la carpeta abre el Explorador. Si falla, abre **Tools → Diagnose**. **Copy for AI** copia un resumen sin los registros completos.
5. Usa el cuadrado rojo para detener la ejecución. Cerrar la ventana puede dejar los servicios activos en la bandeja. Para detener los que administra Portrove, usa **Settings → Quit Portrove**.

## Si tienes varios proyectos

- Usa **Ctrl+K** para buscar. **Discover** propone carpetas asociadas a procesos locales. Los procesos externos son de solo lectura.
- En **Tools → Services**, enlaza primero las dependencias y al final inicia el grupo. El orden de inicio no garantiza que una base de datos ya acepte conexiones.
- En **Tools → Local address**, copia la dirección con el nombre del proyecto. El puerto habitual de Portrove es 47831. Para compartir con un teléfono usa solo una red de confianza.
- **Requirements** muestra versiones locales. **Latest** envía el nombre elegido al registro público de npm. Evita consultarlo con paquetes privados.
- **Storage** permite enviar ciertas cachés a la papelera previa confirmación. Cierra antes las compilaciones externas.
- En **Workspace → Android → Manage**, reserva **Testing** para pruebas y **Primary** para tu equipo principal. Otros clientes de ADB no están sujetos a esta preferencia.

## Si usaste el prototipo anterior

Sal por completo de la versión anterior antes de abrir Portrove. Al primer inicio se copian proyectos, preferencias, iconos, perfiles Android e historial a `%LOCALAPPDATA%\Portrove\data`. Se conserva la carpeta original, incluidos los registros antiguos. Si ya tienes una integración MCP, desactiva la anterior y vuelve a configurarla con el nuevo ejecutable.

## Codex

En la carpeta extraída, ejecuta en PowerShell el siguiente comando si tienes la CLI de Codex y vas a conservar el ejecutable portátil en esa ubicación.

~~~powershell
.\integrations\install-codex.ps1 -Binary .\portrove.exe
~~~

Si instalaste Portrove, usa como ruta del ejecutable **%LOCALAPPDATA%\Programs\Portrove\portrove.exe**, expandiendo la variable de entorno. Reinicia Codex y solicita **portrove_status**. El plugin incluye la skill y la configuración MCP. Para configurar solo MCP, usa **AI assistants**. Claude Code y Antigravity son experimentales.

Las pruebas temporales suelen terminar al cerrarse la conexión MCP o a los 30 minutos. Cancelar un mensaje puede dejar la conexión abierta. Usa **Keep running** para conservar una ejecución.

## Claude Code

Después de compilar, ejecuta estos comandos en la raíz del repositorio. La configuración se limita al proyecto actual. Para usarlo en otro proyecto, ejecuta los comandos allí con la ruta absoluta del ejecutable.

```powershell
claude mcp add --scope local --transport stdio portrove -- (Resolve-Path .\target\release\portrove.exe).Path mcp
claude mcp get portrove
```

Se comprobó la conexión local con Claude Code 2.1.79. Falta validar el flujo completo con el modelo. Para quitar la integración, usa `claude mcp remove --scope local portrove`.

## Actualizar o desinstalar

Sal de Portrove antes de instalar una versión nueva. Para desinstalar, ejecuta **.\Install.ps1 -Uninstall** desde el ZIP extraído. El perfil local y la integración de Codex se conservan. Consulta las [instrucciones de compilación y pruebas](../README.md) y la [licencia MIT del código propio](../LICENSE).

## Iconos y tipografía

[Solar](https://www.figma.com/community/file/1166831539721848736) por 480 Design, bajo [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Portrove empaqueta una selección de SVG de [Iconify](https://icon-sets.iconify.design/solar/) en `ui/solar.svg`.

Portrove incluye [Geist y Geist Mono 1.9.2](https://github.com/vercel/geist-font) con la licencia SIL Open Font License 1.1 en `ui/fonts/OFL.txt`.

La interfaz de escritorio se creó con [Slint](https://slint.dev/). Su [licencia para aplicaciones de escritorio](https://slint.dev/faqs) describe los requisitos de atribución al distribuir con la opción libre de regalías.

Los iconos de [Codex](https://lobehub.com/icons/codex) y [Claude](https://lobehub.com/icons/claude) provienen de LobeHub. El icono de Antigravity proviene de los [recursos de prensa de Google](https://antigravity.google/press). Android is a trademark of Google LLC. The Android robot is reproduced or modified from work created and shared by Google and used according to terms described in the [Creative Commons 3.0 Attribution License](https://creativecommons.org/licenses/by/3.0/).

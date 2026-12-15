# Mantener Portrove en GitHub

[Repositorio](https://github.com/Dist6/portrove) · [Incidencias](https://github.com/Dist6/portrove/issues) · [Cambios en revisión](https://github.com/Dist6/portrove/pulls) · [Pruebas](https://github.com/Dist6/portrove/actions/workflows/windows.yml)

Portrove se distribuye como código fuente. Trabajamos sobre una rama principal, `main`, y abrimos una rama temporal por cambio. No hace falta mantener una rama `develop` ni publicar una versión al integrar cada mejora.

## Qué significa cada término

| Elemento | Para qué sirve | Ejemplo |
| --- | --- | --- |
| Issue | Registrar un problema o una propuesta. | «El puerto sigue ocupado al terminar la prueba». |
| Label | Clasificar una incidencia o un PR. | `bug`, `enhancement`, `documentation`. |
| Branch | Trabajar en un cambio sin afectar a `main`. | `fix/port-cleanup`. |
| Commit | Guardar un cambio en el historial de la rama. | «Release the test port when the session ends». |
| Pull request (PR) | Comparar la rama con `main`, discutirla y probarla antes de integrarla. | Un PR que incluye la corrección y una prueba. |
| Check | Resultado de una comprobación automática. | `build` compila el proyecto y prueba el paquete en Windows. |
| Tag de Git | Marcar un commit concreto del historial. | En el futuro, `vX.Y.Z`. |
| Release | Publicar una versión en GitHub con notas y, opcionalmente, archivos. | Una descarga anunciada para Windows. |

## Cuando llega una incidencia

1. **Busca datos sensibles.** Si el informe expone un fallo de seguridad, dirige al autor al [canal privado](https://github.com/Dist6/portrove/security/advisories/new). Si publicó una credencial, solicita su revocación y evita copiarla al responder.
2. **Clasifica el problema.** Los formularios asignan `bug` o `enhancement`. Usa `documentation` para guías y `accessibility` para barreras de accesibilidad. Si falta un dato para reproducir el problema, pide ese dato concreto.
3. **Decide el siguiente paso.** Si es un duplicado, enlaza el original antes de cerrar. Si aceptas el cambio, explica cómo comprobar que quedó resuelto. Usa `help wanted` para invitar a colaborar y `good first issue` solo si la tarea es pequeña y tiene pasos claros.
4. **Cierra con contexto.** Al integrar la solución, comparte el PR. Si la propuesta queda fuera del alcance, explica el motivo sin prometer una fecha.

## Para hacer un cambio propio

Desde una copia limpia, actualiza `main` y crea una rama. Usa un nombre corto como `fix/port-cleanup`, `feat/android-filter` o `docs/setup`.

```powershell
git switch main
git pull --ff-only
git switch -c docs/setup
```

Edita los archivos y ejecuta las [pruebas pertinentes](../CONTRIBUTING.md#choose-your-checks). Revisa los cambios antes de subirlos.

```powershell
git status --short
git add README.md docs/README.es.md
git diff --cached
git commit -m "Clarify Windows setup"
git push -u origin HEAD
```

En GitHub, selecciona **Compare & pull request** y verifica que el destino sea `main`. Usa **Draft** si sigues trabajando. Los commits posteriores de la misma rama actualizan el PR. Si resuelve una incidencia, escribe `Closes #123` con su número real.

## Para revisar un PR

- Lee la descripción y **Files changed**. Comprueba que el cambio se limite al problema planteado.
- Examina con especial cuidado los comandos de inicio, los permisos, las dependencias, los scripts del instalador y los cambios en `.github/workflows`. Revisa el código antes de ejecutar una rama ajena en tu equipo.
- En **Checks**, espera a que `build` termine en verde. Si falla, abre el primer paso fallido. Corrige la misma rama. Repite una prueba sin cambiar código solo cuando haya evidencia de un fallo transitorio.
- Verifica el comportamiento que la automatización no cubre. Para interfaz, revisa una ventana compacta. Para procesos, confirma que un servidor externo siga vivo.
- Cuando el cambio esté listo, marca **Ready for review** si era borrador y usa **Squash and merge**. El título será el resumen del cambio en `main`. Puedes integrar tu propio PR sin pedir una segunda aprobación.
- Borra la rama remota después de integrar si ya no se necesita. Actualiza tu copia local con `git switch main` y `git pull --ff-only`. Conserva cualquier rama local que aún tenga trabajo pendiente.

## Cuándo publicar

**Ahora no se publican versiones.** El número de Cargo identifica una compilación de desarrollo. Los cambios de `main` no generan tags de Git, releases ni descargas públicas automáticamente.

Cuando decidas distribuir una versión, elige un commit verificado, sincroniza las versiones de Cargo y del plugin, revisa las licencias y prueba instalación, actualización y desinstalación. Prepara las notas y el SHA-256. Decide expresamente si corresponde crear un tag y una versión preliminar. No reutilices el mismo tag para dos contenidos distintos.

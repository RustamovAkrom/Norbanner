# Plugins de Norbanner

Un plugin es un programa de Windows independiente que tienes junto a Norbanner.
Ninguno viene con él: tú eliges cuáles instalar en *Configuración → Plugins*, y
ahí mismo los puedes quitar.

[Read it in English](/plugins/README.md)

## Los que hay

| Plugin | Qué hace |
| --- | --- |
| [Norbanner Mascot](/plugins/mascot/README.es.md) | Una pequeña chica tiburón que vive en tu pantalla. |
| [WinRaptor](https://github.com/NobodyNot543/WinRaptor) | Optimiza Windows, explica lo que hace y lo deshace. |

## Qué sirve como plugin

Cualquier programa que esté publicado así:

1. Está en un **repositorio público de GitHub** con una **versión publicada** (ni
   borrador ni preliminar).
2. La versión trae un **programa de Windows de 64 bits**: lo mejor es un `.exe`
   que funcione solo; un instalador (`.exe` o `.msi`) también sirve. Los archivos
   cuyo nombre dice `arm64`, `linux`, `macos` o `debug` no se tienen en cuenta.
3. El repositorio tiene un **`README.md`** que cuenta qué hace el programa.
   Norbanner lo muestra antes y después de instalar.

Qué no sirve: extensiones de otros programas (navegadores, editores), temas,
scripts y repositorios que solo tienen código fuente.

Buenas ideas: personajes que viven en la pantalla, ventanas pequeñas con algo a
la vista, herramientas que abres de vez en cuando, reproductores y visualizadores
de música, atajos de teclado y buscadores de archivos.

## Haz el tuyo

Publica el programa como arriba y pega la dirección de tu repositorio en
*Configuración → Plugins*. Un plugin no necesita más. Esto hace que encaje mejor:

- **Un README en más idiomas.** `README.es.md`, `README.fr.md`, `README.pt.md`…
  se muestran a quien tiene Norbanner en ese idioma. Las imágenes deben ser
  archivos del repositorio.
- **Cerrarse cuando se lo piden.** Antes de actualizar o quitar un plugin,
  Norbanner envía `WM_CLOSE` a sus ventanas y espera cinco segundos. Guarda y
  termina ahí.
- **Abrirse una sola vez.** Si ya está abierto, un segundo inicio debe avisar al
  primero.
- **Cuidar el equipo.** No hacer nada mientras no haya nada que mostrar.
- **Publicar la huella.** GitHub calcula una para cada archivo de una versión, y
  Norbanner la compara con lo que descargó.

### Hablar con Norbanner

Envía `WM_COPYDATA` a la ventana de clase `NorbannerShellControl`, con `dwData` =
`0x4D55454C` y la orden como texto UTF-8 (4096 bytes como mucho). La respuesta es
`0` cuando no la entiende.

| Orden | Qué hace |
| --- | --- |
| `shelf add <ruta>` | Guarda un archivo o una carpeta en la estantería del panel. |
| `weather now` | Responde `1`, más `2` si llueve, más `4` si hace frío. |
| `launcher open`, `dashboard open`, `session open` | Abre uno de sus paneles (también `close` y `toggle`). |
| `mpris playPause`, `mpris next`, `mpris previous` | Controla la música. |
| `wallpaper set <ruta>` | Cambia el fondo de pantalla. |
| `scheme mode dark`, `scheme mode light` | Cambia el tema. |
| `workspace <n>` | Va a un escritorio virtual. |

El idioma elegido en Norbanner está en `%APPDATA%\Norbanner\shell.json`, en
`general.language` (`system` es el de Windows). Lee ese archivo, nunca lo escribas.

Para parecerse a Norbanner, lee `%LOCALAPPDATA%\Norbanner\look.json`. Se escribe
de nuevo cada vez que cambia el tema:

| Clave | Qué es |
| --- | --- |
| `dark` | Si el tema es oscuro. |
| `font` | El tipo de letra. |
| `rounding` | Por cuánto se multiplica el radio de cada esquina. |
| `colors` | `#rrggbb` de cada papel: `primary`, `onPrimary`, `surfaceContainer`, `onSurface`, `error`… |

### Varios en un repositorio

Un repositorio puede tener cada plugin en `plugins/<nombre>`, con su propio README
y versiones cuya etiqueta es `<nombre>-v1.0.0`. Su dirección es entonces
`dueño/repositorio/plugins/<nombre>`. Así están los de aquí.

## Entrar en la lista

*Compatibles con Norbanner* muestra [`catalog.json`](/plugins/catalog.json). Para añadir el
tuyo, abre un pull request con su entrada: `id`, `name`, `kind` (`companion`,
`widget`, `tool`, `media` o `launcher`), `icon` (un archivo de tu repositorio) y
`description` al menos en inglés y español. Tiene que ser de código abierto,
instalarse y cerrarse bien, y decir en su README qué lee y qué envía.

Los plugins tienen los mismos permisos que tú. Instala solo los de confianza.

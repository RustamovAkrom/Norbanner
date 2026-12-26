# Templates / Plantillas

## English

Every `.norbanner` file here shows up in Norbanner under **Settings → Export
and import → Templates**. Whoever picks one sees what is in it first, chooses
the screen it goes on, and can undo it.

**Add yours**

1. In **Settings → Export and import → Export**, use **One screen** (the
   wallpaper and widgets of one screen) or **Only the theme** (the whole look). Do
   not use *Your whole setup*: it has your notes and the names of your icons,
   and it is not accepted here.
2. Name it with letters, numbers and hyphens: `blue-night.norbanner`. It is
   shown as "blue night".
3. Optional: put a picture of it beside it, with the same name:
   `blue-night.jpg` (`.png` and `.webp` work too), about 960×540 and under
   4 MB.
4. Add both files to this folder and open a pull request.

Each file must be under 100 MB. Only add wallpapers you made or may share.
`cargo test -p norbanner-settings` checks that every template here loads.

To use a template that is not in the list, download it and open it with
**Import**.

## Español

Cada archivo `.norbanner` de esta carpeta aparece en Norbanner, en **Ajustes →
Exportar e importar → Plantillas**. Quien elige una ve primero lo que trae,
decide en qué pantalla ponerla y puede deshacerlo.

**Añadir la tuya**

1. En **Ajustes → Exportar e importar → Exportar**, usa **Una pantalla** (el
   fondo y los widgets de una pantalla) o **Solo el tema** (todo el aspecto).
   No uses *Toda tu configuración*: lleva tus notas y los nombres de tus
   iconos, y aquí no se acepta.
2. Ponle un nombre con letras, números y guiones: `noche-azul.norbanner`. Se
   verá como "noche azul".
3. Opcional: añade al lado una imagen con el mismo nombre: `noche-azul.jpg`
   (también `.png` o `.webp`), de unos 960×540 y menos de 4 MB.
4. Pon los dos archivos en esta carpeta y abre un pull request.

Cada archivo debe pesar menos de 100 MB. Añade solo fondos hechos por ti o que
puedas compartir. `cargo test -p norbanner-settings` comprueba que todas las
plantillas de aquí se cargan.

Para usar una plantilla que no está en la lista, descárgala y ábrela con
**Importar**.

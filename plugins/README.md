# Plugins for Norbanner

A plugin is a Windows program of its own that you have along with Norbanner.
None comes with it: you choose which to install in *Settings → Plugins*, and you
can remove it there too.

[Léelo en español](/plugins/README.es.md)

## Those there are

| Plugin | What it does |
| --- | --- |
| [Norbanner Mascot](/plugins/mascot/README.md) | A little shark girl who lives on your screen. |
| [WinRaptor](https://github.com/NobodyNot543/WinRaptor) | Tunes Windows, explains what it does and undoes it. |

## What works as a plugin

Any program that is published like this:

1. It is in a **public GitHub repository** with a **published release** (not a
   draft nor a pre-release).
2. The release has a **64-bit Windows program**: an `.exe` that runs alone is
   best; an installer (`.exe` or `.msi`) works too. Files whose name says
   `arm64`, `linux`, `macos` or `debug` are passed over.
3. The repository has a **`README.md`** that tells what the program does.
   Norbanner shows it before and after installing.

What does not work: extensions of other programs (browsers, editors), themes,
scripts, and repositories that only have source code.

Good ideas: characters that live on the screen, small windows with something at
a glance, tools you open now and then, music players and visualisers, keyboard
shortcuts and file finders.

## Make yours

Publish the program as above and paste your repository's address in *Settings →
Plugins*. That is all a plugin needs. These make it feel at home:

- **A README in more languages.** `README.es.md`, `README.fr.md`, `README.pt.md`…
  are shown to who has Norbanner in that language. Pictures must be files of the
  repository.
- **Close when asked.** Before updating or removing a plugin, Norbanner sends
  `WM_CLOSE` to its windows and waits five seconds. Save and end there.
- **Run once.** If it is already open, a second start should call the first one.
- **Mind the computer.** Do nothing while there is nothing to show.
- **Publish the checksum.** GitHub computes one for each file of a release, and
  Norbanner compares it with what it downloaded.

### Talk to Norbanner

Send `WM_COPYDATA` to the window of class `NorbannerShellControl`, with `dwData`
= `0x4D55454C` and the command as UTF-8 text (4096 bytes at most). The answer is
`0` when it is not understood.

| Command | What it does |
| --- | --- |
| `shelf add <path>` | Keeps a file or a folder on the dashboard's shelf. |
| `weather now` | Answers `1`, plus `2` if it rains, plus `4` if it is cold. |
| `launcher open`, `dashboard open`, `session open` | Opens one of its panels (`close`, `toggle` too). |
| `mpris playPause`, `mpris next`, `mpris previous` | Controls the music. |
| `wallpaper set <path>` | Changes the wallpaper. |
| `scheme mode dark`, `scheme mode light` | Changes the theme. |
| `workspace <n>` | Goes to a virtual desktop. |

The language chosen in Norbanner is in `%APPDATA%\Norbanner\shell.json`, at
`general.language` (`system` means Windows' own). Read that file, never write it.

To look like Norbanner, read `%LOCALAPPDATA%\Norbanner\look.json`. It is written
again whenever the theme changes:

| Key | What it is |
| --- | --- |
| `dark` | Whether the theme is dark. |
| `font` | The letter it is written in. |
| `rounding` | What every corner's radius is multiplied by. |
| `colors` | `#rrggbb` for each role: `primary`, `onPrimary`, `surfaceContainer`, `onSurface`, `error`… |

### Several in one repository

A repository may keep each plugin in `plugins/<name>`, with its own README and
releases whose tag is `<name>-v1.0.0`. Its address is then
`owner/repo/plugins/<name>`. That is how the ones here are kept.

## Be on the list

*Works with Norbanner* shows [`catalog.json`](/plugins/catalog.json). To add yours, open a
pull request with its entry: `id`, `name`, `kind` (`companion`, `widget`, `tool`,
`media` or `launcher`), `icon` (a file of your repository) and `description` in
at least English and Spanish. It has to be open source, install and close well,
and say in its README what it reads and what it sends.

Plugins have the same permissions as you. Install only those you trust.

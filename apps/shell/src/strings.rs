//! User-facing text. Follows the Windows display language unless
//! `general.language` picks one. Languages without a table fall back to
//! English; dates and weekday names always come from Windows' locale data.

use std::sync::atomic::{AtomicU8, Ordering};

use norbanner_config::Language;

pub struct Strings {
    pub launcher_placeholder: &'static str,
    pub no_results: &'static str,
    pub everything: &'static str,
    pub view_list: &'static str,
    pub apps_count: &'static str,
    pub cat_social: &'static str,
    pub cat_productivity: &'static str,
    pub cat_creativity: &'static str,
    pub cat_entertainment: &'static str,
    pub cat_games: &'static str,
    pub cat_development: &'static str,
    pub cat_utilities: &'static str,
    pub cat_other: &'static str,
    pub most_used: &'static str,
    pub search_web: &'static str,
    pub pinned: &'static str,
    pub all_apps: &'static str,
    pub calculator: &'static str,
    pub copy_result: &'static str,
    pub action_calc: &'static str,
    pub action_wallpaper: &'static str,
    pub action_variant: &'static str,
    pub action_dark: &'static str,
    pub action_light: &'static str,
    pub action_lock: &'static str,
    pub action_logout: &'static str,
    pub action_sleep: &'static str,
    pub action_shutdown: &'static str,
    pub action_reboot: &'static str,
    pub action_settings: &'static str,
    pub action_quit: &'static str,
    pub action_calc_desc: &'static str,
    pub action_variant_desc: &'static str,
    pub action_dark_desc: &'static str,
    pub action_light_desc: &'static str,
    pub action_lock_desc: &'static str,
    pub action_logout_desc: &'static str,
    pub action_sleep_desc: &'static str,
    pub action_shutdown_desc: &'static str,
    pub action_reboot_desc: &'static str,
    pub action_settings_desc: &'static str,
    pub action_quit_desc: &'static str,
    pub nothing_playing: &'static str,
    pub os_build: &'static str,
    /// The background apps bubble.
    pub tray_close: &'static str,
    /// The bubble about a newer version.
    pub update_title: &'static str,
    /// The right-click menu of an app in the bar or the launcher.
    pub pin_to_bar: &'static str,
    pub unpin_from_bar: &'static str,
    pub new_window: &'static str,
    pub close_window: &'static str,
    pub close_windows: &'static str,
    /// The bar's right-click menu on empty space.
    pub task_manager: &'static str,
    /// The launcher's menu entry that opens an app as administrator.
    pub run_as_admin: &'static str,
    /// The desktop's widgets.
    pub notes_hint: &'static str,
    pub w_clock: &'static str,
    pub w_music: &'static str,
    pub w_calendar: &'static str,
    pub w_notes: &'static str,
    pub w_system: &'static str,
    pub desk_done: &'static str,
    pub desk_edit: &'static str,
    pub desk_remove: &'static str,
    pub action_desktop: &'static str,
    pub action_desktop_desc: &'static str,
    pub unknown_artist: &'static str,
    pub up_for: &'static str,
    pub cpu: &'static str,
    pub memory: &'static str,
    pub storage: &'static str,
    pub day: &'static str,
    pub days: &'static str,
    pub hour: &'static str,
    pub hours: &'static str,
    pub minute: &'static str,
    pub minutes: &'static str,
}

const EN: Strings = Strings {
    launcher_placeholder: "Search apps and commands",
    no_results: "No results",
    everything: "All",
    view_list: "A–Z list",
    apps_count: "{} apps",
    cat_social: "Internet & social",
    cat_productivity: "Productivity",
    cat_creativity: "Creativity",
    cat_entertainment: "Entertainment",
    cat_games: "Games",
    cat_development: "Development",
    cat_utilities: "Utilities",
    cat_other: "Other",
    most_used: "Most used",
    search_web: "Search the web for “{}”",
    pinned: "Pinned",
    all_apps: "All apps",
    calculator: "Calculator",
    copy_result: "Press Enter to copy",
    action_calc: "Calculator",
    action_wallpaper: "Wallpaper",
    action_variant: "Scheme variant",
    action_dark: "Dark",
    action_light: "Light",
    action_lock: "Lock",
    action_logout: "Sign out",
    action_sleep: "Sleep",
    action_shutdown: "Shut down",
    action_reboot: "Restart",
    action_settings: "Settings",
    action_quit: "Quit shell",
    action_calc_desc: "Do simple maths",
    action_variant_desc: "Change how colours are picked from the wallpaper",
    action_dark_desc: "Use dark colours",
    action_light_desc: "Use light colours",
    action_lock_desc: "Lock the computer",
    action_logout_desc: "End this session",
    action_sleep_desc: "Suspend to memory",
    action_shutdown_desc: "Turn the computer off",
    action_reboot_desc: "Restart the computer",
    action_settings_desc: "Configure the shell",
    action_quit_desc: "Close Norbanner and bring back the taskbar",
    nothing_playing: "Nothing playing",
    os_build: "Build",
    tray_close: "Close",
    update_title: "New version",
    pin_to_bar: "Pin to bar",
    task_manager: "Task Manager",
    run_as_admin: "Run as administrator",
    unpin_from_bar: "Unpin from bar",
    new_window: "New window",
    close_window: "Close window",
    close_windows: "Close all windows",
    notes_hint: "Click to write a note…",
    w_clock: "Clock",
    w_music: "Music",
    w_calendar: "Calendar",
    w_notes: "Notes",
    w_system: "System",
    desk_done: "Done",
    desk_edit: "Edit desktop",
    desk_remove: "Remove widget",
    action_desktop: "Desktop widgets",
    action_desktop_desc: "Add, move and style the widgets on the desktop",
    unknown_artist: "Unknown artist",
    up_for: "Up",
    cpu: "CPU",
    memory: "Memory",
    storage: "Storage",
    day: "day",
    days: "days",
    hour: "hour",
    hours: "hours",
    minute: "minute",
    minutes: "minutes",
};

const ES: Strings = Strings {
    launcher_placeholder: "Buscar aplicaciones y comandos",
    no_results: "Sin resultados",
    everything: "Todo",
    view_list: "Lista A–Z",
    apps_count: "{} apps",
    cat_social: "Internet y social",
    cat_productivity: "Productividad",
    cat_creativity: "Creatividad",
    cat_entertainment: "Entretenimiento",
    cat_games: "Juegos",
    cat_development: "Desarrollo",
    cat_utilities: "Utilidades",
    cat_other: "Otros",
    most_used: "Más usadas",
    search_web: "Buscar «{}» en la web",
    pinned: "Fijadas",
    all_apps: "Todas las apps",
    calculator: "Calculadora",
    copy_result: "Pulsa Intro para copiar",
    action_calc: "Calculadora",
    action_wallpaper: "Fondo de pantalla",
    action_variant: "Variante de esquema",
    action_dark: "Oscuro",
    action_light: "Claro",
    action_lock: "Bloquear",
    action_logout: "Cerrar sesión",
    action_sleep: "Suspender",
    action_shutdown: "Apagar",
    action_reboot: "Reiniciar",
    action_settings: "Configuración",
    action_quit: "Salir de la shell",
    action_calc_desc: "Haz cuentas sencillas",
    action_variant_desc: "Cambia cómo se eligen los colores del fondo",
    action_dark_desc: "Usa colores oscuros",
    action_light_desc: "Usa colores claros",
    action_lock_desc: "Bloquea el equipo",
    action_logout_desc: "Termina esta sesión",
    action_sleep_desc: "Suspende a memoria",
    action_shutdown_desc: "Apaga el equipo",
    action_reboot_desc: "Reinicia el equipo",
    action_settings_desc: "Configura la shell",
    action_quit_desc: "Cierra Norbanner y devuelve la barra de tareas",
    nothing_playing: "No se reproduce nada",
    os_build: "Compilación",
    tray_close: "Cerrar",
    update_title: "Nueva versión",
    pin_to_bar: "Fijar en la barra",
    task_manager: "Administrador de tareas",
    run_as_admin: "Ejecutar como administrador",
    unpin_from_bar: "Desfijar de la barra",
    new_window: "Nueva ventana",
    close_window: "Cerrar ventana",
    close_windows: "Cerrar todas las ventanas",
    notes_hint: "Haz clic para escribir una nota…",
    w_clock: "Reloj",
    w_music: "Música",
    w_calendar: "Calendario",
    w_notes: "Notas",
    w_system: "Sistema",
    desk_done: "Listo",
    desk_edit: "Editar escritorio",
    desk_remove: "Quitar widget",
    action_desktop: "Widgets del escritorio",
    action_desktop_desc: "Añade, mueve y personaliza los widgets del escritorio",
    unknown_artist: "Artista desconocido",
    up_for: "Encendido",
    cpu: "CPU",
    memory: "Memoria",
    storage: "Disco",
    day: "día",
    days: "días",
    hour: "hora",
    hours: "horas",
    minute: "minuto",
    minutes: "minutos",
};

const FR: Strings = Strings {
    launcher_placeholder: "Rechercher des applis et commandes",
    no_results: "Aucun résultat",
    everything: "Tout",
    view_list: "Liste A–Z",
    apps_count: "{} applis",
    cat_social: "Internet et social",
    cat_productivity: "Productivité",
    cat_creativity: "Créativité",
    cat_entertainment: "Divertissement",
    cat_games: "Jeux",
    cat_development: "Développement",
    cat_utilities: "Utilitaires",
    cat_other: "Autres",
    most_used: "Les plus utilisées",
    search_web: "Rechercher « {} » sur le web",
    pinned: "Épinglées",
    all_apps: "Toutes les apps",
    calculator: "Calculatrice",
    copy_result: "Entrée pour copier",
    action_calc: "Calculatrice",
    action_wallpaper: "Fond d'écran",
    action_variant: "Variante du thème",
    action_dark: "Sombre",
    action_light: "Clair",
    action_lock: "Verrouiller",
    action_logout: "Se déconnecter",
    action_sleep: "Veille",
    action_shutdown: "Arrêter",
    action_reboot: "Redémarrer",
    action_settings: "Paramètres",
    action_quit: "Quitter le shell",
    action_calc_desc: "Faire des calculs simples",
    action_variant_desc: "Changer la façon de choisir les couleurs",
    action_dark_desc: "Utiliser des couleurs sombres",
    action_light_desc: "Utiliser des couleurs claires",
    action_lock_desc: "Verrouiller l'ordinateur",
    action_logout_desc: "Fermer cette session",
    action_sleep_desc: "Mettre en veille",
    action_shutdown_desc: "Éteindre l'ordinateur",
    action_reboot_desc: "Redémarrer l'ordinateur",
    action_settings_desc: "Configurer le shell",
    action_quit_desc: "Fermer Norbanner et rendre la barre des tâches",
    nothing_playing: "Aucune lecture",
    os_build: "Build",
    tray_close: "Fermer",
    update_title: "Nouvelle version",
    pin_to_bar: "Épingler à la barre",
    task_manager: "Gestionnaire des tâches",
    run_as_admin: "Exécuter en tant qu'administrateur",
    unpin_from_bar: "Détacher de la barre",
    new_window: "Nouvelle fenêtre",
    close_window: "Fermer la fenêtre",
    close_windows: "Fermer toutes les fenêtres",
    notes_hint: "Cliquez pour écrire une note…",
    w_clock: "Horloge",
    w_music: "Musique",
    w_calendar: "Calendrier",
    w_notes: "Notes",
    w_system: "Système",
    desk_done: "Terminé",
    desk_edit: "Modifier le bureau",
    desk_remove: "Retirer le widget",
    action_desktop: "Widgets du bureau",
    action_desktop_desc: "Ajoutez, déplacez et personnalisez les widgets du bureau",
    unknown_artist: "Artiste inconnu",
    up_for: "Allumé",
    cpu: "CPU",
    memory: "Mémoire",
    storage: "Disque",
    day: "jour",
    days: "jours",
    hour: "heure",
    hours: "heures",
    minute: "minute",
    minutes: "minutes",
};

const PT: Strings = Strings {
    launcher_placeholder: "Pesquisar apps e comandos",
    no_results: "Nenhum resultado",
    everything: "Tudo",
    view_list: "Lista A–Z",
    apps_count: "{} apps",
    cat_social: "Internet e social",
    cat_productivity: "Produtividade",
    cat_creativity: "Criatividade",
    cat_entertainment: "Entretenimento",
    cat_games: "Jogos",
    cat_development: "Desenvolvimento",
    cat_utilities: "Utilitários",
    cat_other: "Outros",
    most_used: "Mais usados",
    search_web: "Pesquisar “{}” na web",
    pinned: "Fixados",
    all_apps: "Todos os apps",
    calculator: "Calculadora",
    copy_result: "Enter para copiar",
    action_calc: "Calculadora",
    action_wallpaper: "Papel de parede",
    action_variant: "Variante do esquema",
    action_dark: "Escuro",
    action_light: "Claro",
    action_lock: "Bloquear",
    action_logout: "Sair",
    action_sleep: "Suspender",
    action_shutdown: "Desligar",
    action_reboot: "Reiniciar",
    action_settings: "Configurações",
    action_quit: "Fechar a shell",
    action_calc_desc: "Faça contas simples",
    action_variant_desc: "Mude como as cores são escolhidas",
    action_dark_desc: "Use cores escuras",
    action_light_desc: "Use cores claras",
    action_lock_desc: "Bloqueie o computador",
    action_logout_desc: "Encerre esta sessão",
    action_sleep_desc: "Suspenda para a memória",
    action_shutdown_desc: "Desligue o computador",
    action_reboot_desc: "Reinicie o computador",
    action_settings_desc: "Configure a shell",
    action_quit_desc: "Feche o Norbanner e devolva a barra de tarefas",
    nothing_playing: "Nada tocando",
    os_build: "Build",
    tray_close: "Fechar",
    update_title: "Nova versão",
    pin_to_bar: "Fixar na barra",
    task_manager: "Gerenciador de tarefas",
    run_as_admin: "Executar como administrador",
    unpin_from_bar: "Desafixar da barra",
    new_window: "Nova janela",
    close_window: "Fechar janela",
    close_windows: "Fechar todas as janelas",
    notes_hint: "Clique para escrever uma nota…",
    w_clock: "Relógio",
    w_music: "Música",
    w_calendar: "Calendário",
    w_notes: "Notas",
    w_system: "Sistema",
    desk_done: "Concluído",
    desk_edit: "Editar área de trabalho",
    desk_remove: "Remover widget",
    action_desktop: "Widgets da área de trabalho",
    action_desktop_desc: "Adicione, mova e personalize os widgets da área de trabalho",
    unknown_artist: "Artista desconhecido",
    up_for: "Ligado",
    cpu: "CPU",
    memory: "Memória",
    storage: "Disco",
    day: "dia",
    days: "dias",
    hour: "hora",
    hours: "horas",
    minute: "minuto",
    minutes: "minutos",
};

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_language(language: Language) {
    use norbanner_shell::system::{UiLanguage, ui_language};
    let resolved = match language {
        Language::System => match ui_language() {
            UiLanguage::Spanish => 1,
            UiLanguage::French => 2,
            UiLanguage::Portuguese => 3,
            UiLanguage::Russian => 4,
            UiLanguage::Uzbek => 5,
            _ => 0,
        },
        Language::Es => 1,
        Language::Fr => 2,
        Language::Pt => 3,
        Language::Ru => 4,
        Language::Uz => 5,
        _ => 0,
    };
    CURRENT.store(resolved, Ordering::Relaxed);
}

pub fn text() -> &'static Strings {
    match CURRENT.load(Ordering::Relaxed) {
        1 => &ES,
        2 => &FR,
        3 => &PT,
        4 => &crate::strings_more::RU,
        5 => &crate::strings_more::UZ,
        _ => &EN,
    }
}

/// The language the shell speaks: 0 English, 1 Spanish, 2 French, 3
/// Portuguese, 4 Russian, 5 Uzbek.
pub fn language() -> u8 {
    CURRENT.load(Ordering::Relaxed)
}

/// Words for the desktop's menus: widget styles, parts, colours,
/// backgrounds and the rest, by key, in the current language. Unknown keys
/// come back as given.
pub fn word(key: &str) -> &str {
    word_in(key, CURRENT.load(Ordering::Relaxed))
}

/// `word` in the language numbered `lang` (see [`language`]).
fn word_in(key: &str, lang: u8) -> &str {
    if lang >= 4 {
        let more = crate::strings_more::WORDS.iter().find(|(k, _)| *k == key);
        if let Some((_, words)) = more {
            return words[usize::from(lang.min(5) - 4)];
        }
    }
    let row = WORDS.iter().find(|(k, _)| *k == key);
    row.map_or(key, |(_, words)| {
        words[if lang < 4 { usize::from(lang) } else { 0 }]
    })
}

/// English, Spanish, French, Portuguese.
const WORDS: &[(&str, [&str; 4])] = &[
    (
        "notice_battery",
        ["Battery {}%", "Batería {}%", "Batterie {} %", "Bateria {}%"],
    ),
    (
        "notice_battery_body",
        [
            "Plug in the charger",
            "Conecta el cargador",
            "Branchez le chargeur",
            "Conecte o carregador",
        ],
    ),
    (
        "notice_output",
        [
            "Sound output",
            "Salida de sonido",
            "Sortie audio",
            "Saída de som",
        ],
    ),
    (
        "notice_input",
        ["Microphone", "Micrófono", "Micro", "Microfone"],
    ),
    (
        "fav_add",
        [
            "Add to favourites",
            "Añadir a favoritos",
            "Ajouter aux favoris",
            "Adicionar aos favoritos",
        ],
    ),
    (
        "fav_remove",
        [
            "Remove from favourites",
            "Quitar de favoritos",
            "Retirer des favoris",
            "Remover dos favoritos",
        ],
    ),
    (
        "hide_app",
        [
            "Hide from the menu",
            "Ocultar del menú",
            "Masquer du menu",
            "Ocultar do menu",
        ],
    ),
    (
        "notice_caps_on",
        [
            "Caps Lock on",
            "Bloq Mayús activado",
            "Verr. maj activé",
            "Caps Lock ativado",
        ],
    ),
    (
        "notice_caps_off",
        [
            "Caps Lock off",
            "Bloq Mayús desactivado",
            "Verr. maj désactivé",
            "Caps Lock desativado",
        ],
    ),
    (
        "notice_num_on",
        [
            "Num Lock on",
            "Bloq Num activado",
            "Verr. num activé",
            "Num Lock ativado",
        ],
    ),
    (
        "notice_num_off",
        [
            "Num Lock off",
            "Bloq Num desactivado",
            "Verr. num désactivé",
            "Num Lock desativado",
        ],
    ),
    ("cc_game", ["Game", "Juego", "Jeu", "Jogo"]),
    (
        "cmd_game",
        ["Game mode", "Modo juego", "Mode jeu", "Modo jogo"],
    ),
    (
        "cmd_game_desc",
        [
            "Turns the shell's effects off or on",
            "Apaga o enciende los efectos",
            "Coupe ou rétablit les effets",
            "Desliga ou liga os efeitos",
        ],
    ),
    (
        "cmd_control",
        [
            "Control Center",
            "Centro de control",
            "Centre de contrôle",
            "Central de controle",
        ],
    ),
    (
        "cmd_control_desc",
        [
            "Keep awake, screen recorder and quick toggles",
            "Grabadora y ajustes rápidos",
            "Enregistreur et réglages rapides",
            "Gravador e atalhos rápidos",
        ],
    ),
    (
        "cmd_notifications_desc",
        [
            "Windows notifications by app",
            "Notificaciones de Windows por aplicación",
            "Notifications Windows par application",
            "Notificações do Windows por aplicativo",
        ],
    ),
    (
        "terminal_windows_hint",
        [
            "Tabs, panes and every shell in one window",
            "Pestañas y paneles en una sola ventana",
            "Onglets et volets dans une seule fenêtre",
            "Abas e painéis em uma só janela",
        ],
    ),
    (
        "terminal_powershell_hint",
        [
            "Scripts and Windows administration",
            "Scripts y administración de Windows",
            "Scripts et administration de Windows",
            "Scripts e administração do Windows",
        ],
    ),
    (
        "terminal_cmd_hint",
        [
            "The classic command line",
            "La línea de comandos clásica",
            "L’invite de commandes classique",
            "A linha de comando clássica",
        ],
    ),
    ("lyrics_title", ["Lyrics", "Letra", "Paroles", "Letra"]),
    (
        "cc_awake_left",
        ["{} left", "Quedan {}", "Encore {}", "Restam {}"],
    ),
    (
        "notice_awake_over",
        [
            "Keep awake is off",
            "Ya se puede suspender",
            "Rester actif est terminé",
            "Manter ativo terminou",
        ],
    ),
    (
        "notice_awake_over_body",
        [
            "The chosen time is up: the PC can sleep again",
            "Se acabó el tiempo elegido: el PC puede suspenderse",
            "Le temps choisi est écoulé : le PC peut se mettre en veille",
            "O tempo escolhido acabou: o PC já pode suspender",
        ],
    ),
    (
        "cc_keep_awake",
        ["Keep awake", "No suspender", "Rester actif", "Manter ativo"],
    ),
    (
        "cc_keep_display",
        [
            "Keep display on",
            "Pantalla encendida",
            "Écran allumé",
            "Manter a tela ligada",
        ],
    ),
    (
        "cc_sleep_off",
        [
            "Preventing sleep mode",
            "La suspensión está bloqueada",
            "Mise en veille bloquée",
            "Suspensão bloqueada",
        ],
    ),
    (
        "cc_sleep_on",
        [
            "Normal power management",
            "Energía normal",
            "Gestion d’énergie normale",
            "Energia normal",
        ],
    ),
    (
        "cc_display_stays",
        [
            "The display stays on",
            "La pantalla no se apaga",
            "L’écran reste allumé",
            "A tela fica ligada",
        ],
    ),
    (
        "cc_display_off",
        [
            "The display may turn off",
            "La pantalla puede apagarse",
            "L’écran peut s’éteindre",
            "A tela pode desligar",
        ],
    ),
    (
        "cc_refused",
        [
            "Windows refused · try again",
            "Windows lo rechazó · reintenta",
            "Refusé par Windows · réessayez",
            "O Windows recusou · tente de novo",
        ],
    ),
    ("cc_screen", ["Screen", "Pantalla", "Écran", "Tela"]),
    ("cc_window", ["Window", "Ventana", "Fenêtre", "Janela"]),
    ("cc_region", ["Region", "Región", "Zone", "Região"]),
    (
        "cc_recorder",
        [
            "Screen recorder",
            "Grabadora de pantalla",
            "Enregistreur d’écran",
            "Gravador de tela",
        ],
    ),
    ("cc_ready", ["Ready", "Lista", "Prêt", "Pronto"]),
    (
        "cc_choosing",
        [
            "Choosing what to record…",
            "Eligiendo qué grabar…",
            "Choix de la source…",
            "Escolhendo o que gravar…",
        ],
    ),
    (
        "cc_rec_screen",
        [
            "Recording the screen",
            "Grabando la pantalla",
            "Enregistrement de l’écran",
            "Gravando a tela",
        ],
    ),
    (
        "cc_rec_window",
        [
            "Recording the window",
            "Grabando la ventana",
            "Enregistrement de la fenêtre",
            "Gravando a janela",
        ],
    ),
    (
        "cc_rec_region",
        [
            "Recording the region",
            "Grabando la región",
            "Enregistrement de la zone",
            "Gravando a região",
        ],
    ),
    ("cc_paused", ["Paused", "En pausa", "En pause", "Pausado"]),
    (
        "cc_saving",
        ["Saving…", "Guardando…", "Enregistrement…", "Salvando…"],
    ),
    (
        "cc_saved",
        [
            "Recording saved",
            "Grabación guardada",
            "Vidéo enregistrée",
            "Gravação salva",
        ],
    ),
    (
        "cc_failed",
        [
            "Recording failed",
            "La grabación falló",
            "Échec de l’enregistrement",
            "A gravação falhou",
        ],
    ),
    ("cc_paused_chip", ["PAUSED", "PAUSA", "PAUSE", "PAUSA"]),
    ("cc_cancel", ["Cancel", "Cancelar", "Annuler", "Cancelar"]),
    (
        "cc_writing",
        [
            "Writing the video file…",
            "Escribiendo el vídeo…",
            "Écriture de la vidéo…",
            "Gravando o arquivo…",
        ],
    ),
    (
        "cc_recordings",
        ["Recordings", "Grabaciones", "Enregistrements", "Gravações"],
    ),
    (
        "cc_loading",
        ["Loading…", "Cargando…", "Chargement…", "Carregando…"],
    ),
    (
        "cc_no_recordings",
        [
            "No recordings yet",
            "Aún no hay grabaciones",
            "Aucun enregistrement",
            "Ainda não há gravações",
        ],
    ),
    (
        "cc_just_recorded",
        [
            "Just recorded",
            "Recién grabado",
            "À l’instant",
            "Agora mesmo",
        ],
    ),
    (
        "cc_toggles",
        [
            "Quick toggles",
            "Ajustes rápidos",
            "Réglages rapides",
            "Atalhos rápidos",
        ],
    ),
    ("cc_mic", ["Mic", "Micro", "Micro", "Micro"]),
    ("cc_focus", ["Focus", "Enfoque", "Focus", "Foco"]),
    (
        "cc_settings",
        ["Settings", "Ajustes", "Réglages", "Ajustes"],
    ),
    ("cc_toggle_failed", ["Failed", "Error", "Échec", "Falhou"]),
    ("age_now", ["now", "ahora", "maintenant", "agora"]),
    (
        "age_minutes",
        ["{}m ago", "hace {} min", "il y a {} min", "há {} min"],
    ),
    (
        "age_hours",
        ["{}h ago", "hace {} h", "il y a {} h", "há {} h"],
    ),
    (
        "age_days",
        ["{}d ago", "hace {} d", "il y a {} j", "há {} d"],
    ),
    (
        "nc_title",
        [
            "Notifications",
            "Notificaciones",
            "Notifications",
            "Notificações",
        ],
    ),
    (
        "nc_one",
        [
            "1 notification",
            "1 notificación",
            "1 notification",
            "1 notificação",
        ],
    ),
    (
        "nc_many",
        [
            "{} notifications",
            "{} notificaciones",
            "{} notifications",
            "{} notificações",
        ],
    ),
    (
        "nc_ask",
        [
            "Allow Norbanner to read Windows notifications to see them here.",
            "Permite que Norbanner lea las notificaciones de Windows para verlas aquí.",
            "Autorisez Norbanner à lire les notifications de Windows.",
            "Permita que o Norbanner leia as notificações do Windows.",
        ],
    ),
    (
        "nc_allow",
        [
            "Allow access",
            "Permitir acceso",
            "Autoriser",
            "Permitir acesso",
        ],
    ),
    (
        "nc_waiting",
        [
            "Waiting for your answer in Windows…",
            "Esperando tu respuesta en Windows…",
            "En attente de votre réponse…",
            "Aguardando sua resposta no Windows…",
        ],
    ),
    (
        "nc_denied",
        [
            "Notification access is turned off in Windows privacy settings.",
            "El acceso está desactivado en la privacidad de Windows.",
            "L’accès est désactivé dans la confidentialité de Windows.",
            "O acesso está desativado na privacidade do Windows.",
        ],
    ),
    (
        "nc_open_settings",
        [
            "Open Windows settings",
            "Abrir configuración",
            "Ouvrir les paramètres",
            "Abrir configurações",
        ],
    ),
    (
        "nc_check",
        [
            "Check again",
            "Comprobar de nuevo",
            "Vérifier à nouveau",
            "Verificar de novo",
        ],
    ),
    (
        "nc_unavailable",
        [
            "Windows notification access is unavailable.",
            "Las notificaciones de Windows no están disponibles.",
            "Les notifications de Windows sont indisponibles.",
            "As notificações do Windows não estão disponíveis.",
        ],
    ),
    (
        "nc_retry",
        ["Try again", "Reintentar", "Réessayer", "Tentar de novo"],
    ),
    (
        "nc_loading",
        [
            "Loading notifications…",
            "Cargando notificaciones…",
            "Chargement…",
            "Carregando notificações…",
        ],
    ),
    (
        "nc_unread",
        [
            "Notifications could not be read.",
            "No se pudieron leer las notificaciones.",
            "Impossible de lire les notifications.",
            "Não foi possível ler as notificações.",
        ],
    ),
    (
        "nc_none",
        [
            "All up to date!",
            "¡Todo al día!",
            "Tout est à jour !",
            "Tudo em dia!",
        ],
    ),
    (
        "workspaces_empty",
        [
            "No windows are open on any desktop",
            "No hay ventanas abiertas en ningún escritorio",
            "Aucune fenêtre ouverte sur les bureaux",
            "Nenhuma janela aberta em nenhuma área de trabalho",
        ],
    ),
    ("perf_network", ["Network", "Red", "Réseau", "Rede"]),
    (
        "perf_battery",
        ["Battery", "Batería", "Batterie", "Bateria"],
    ),
    (
        "perf_none",
        [
            "Turn on a card in Settings",
            "Activa una tarjeta en Ajustes",
            "Activez une carte dans les réglages",
            "Ative um cartão nas Configurações",
        ],
    ),
    (
        "spread_out",
        [
            "Spread over the screens now",
            "Repartir ahora entre las pantallas",
            "Répartir maintenant entre les écrans",
            "Distribuir agora entre as telas",
        ],
    ),
    (
        "spread_auto",
        [
            "When one is half full, use the next",
            "Al llenarse la mitad de una, usar la siguiente",
            "Quand un écran est à moitié plein, utiliser le suivant",
            "Quando uma tela estiver meio cheia, usar a próxima",
        ],
    ),
    (
        "move_to_screen",
        [
            "Move to screen",
            "Mover a la pantalla",
            "Déplacer vers l’écran",
            "Mover para a tela",
        ],
    ),
    (
        "screen_n",
        ["Screen {}", "Pantalla {}", "Écran {}", "Tela {}"],
    ),
    (
        "screen_wall",
        [
            "Wallpaper only for this screen…",
            "Fondo solo para esta pantalla…",
            "Fond d’écran pour cet écran seulement…",
            "Papel de parede só para esta tela…",
        ],
    ),
    (
        "screen_wall_off",
        [
            "Use the same wallpaper as the others",
            "Usar el mismo fondo que las demás",
            "Utiliser le même fond que les autres",
            "Usar o mesmo papel de parede das outras",
        ],
    ),
    (
        "wall_choose_folder",
        [
            "Choose folder…",
            "Elegir carpeta…",
            "Choisir un dossier…",
            "Escolher pasta…",
        ],
    ),
    (
        "wall_folder_is",
        [
            "Your folder: {}",
            "Tu carpeta: {}",
            "Votre dossier : {}",
            "Sua pasta: {}",
        ],
    ),
    (
        "wall_folder_unset",
        [
            "No wallpapers folder chosen: these are your Pictures",
            "Sin carpeta de fondos elegida: se ven tus Imágenes",
            "Aucun dossier de fonds choisi : voici vos Images",
            "Nenhuma pasta escolhida: estas são suas Imagens",
        ],
    ),
    (
        "wall_folder_missing",
        [
            "The folder is not there any more: {}",
            "La carpeta ya no está: {}",
            "Le dossier n'existe plus : {}",
            "A pasta não existe mais: {}",
        ],
    ),
    (
        "wall_folder_empty",
        [
            "No pictures, GIFs or videos in {}",
            "No hay imágenes, GIF ni vídeos en {}",
            "Aucune image, GIF ou vidéo dans {}",
            "Nenhuma imagem, GIF ou vídeo em {}",
        ],
    ),
    (
        "wall_folder_set",
        [
            "Wallpapers folder chosen",
            "Carpeta de fondos elegida",
            "Dossier de fonds choisi",
            "Pasta de papéis de parede escolhida",
        ],
    ),
    (
        "wall_plays",
        [
            "Plays as an animated wallpaper",
            "Se reproduce como fondo animado",
            "Joué comme fond animé",
            "Reproduzido como fundo animado",
        ],
    ),
    (
        "wall_takes_live_off",
        [
            "Applying it takes the animated wallpaper off",
            "Al aplicarlo se quita el fondo animado",
            "L'appliquer retire le fond animé",
            "Aplicar remove o fundo animado",
        ],
    ),
    (
        "wall_took_live_off",
        [
            "The animated wallpaper was taken off.",
            "Se quitó el fondo animado.",
            "Le fond animé a été retiré.",
            "O fundo animado foi removido.",
        ],
    ),
    (
        "wall_live_on",
        [
            "Animated wallpaper on",
            "Fondo animado activado",
            "Fond animé activé",
            "Fundo animado ativado",
        ],
    ),
    (
        "wall_live_on_body",
        [
            "It replaces your still wallpaper until you take it off (right-click the desktop).",
            "Sustituye a tu fondo fijo hasta que lo quites (clic derecho en el escritorio).",
            "Il remplace votre fond fixe jusqu'à ce que vous le retiriez (clic droit sur le bureau).",
            "Substitui seu fundo fixo até você removê-lo (clique direito na área de trabalho).",
        ],
    ),
    (
        "wall_live_off",
        [
            "Animated wallpaper removed",
            "Fondo animado quitado",
            "Fond animé retiré",
            "Fundo animado removido",
        ],
    ),
    (
        "wall_live_off_body",
        [
            "Your usual wallpaper is back.",
            "Vuelve tu fondo de siempre.",
            "Votre fond habituel est de retour.",
            "Seu fundo de sempre voltou.",
        ],
    ),
    (
        "wall_live_failed",
        [
            "The animated wallpaper can't be played",
            "No se puede reproducir el fondo animado",
            "Impossible de lire le fond animé",
            "Não é possível reproduzir o fundo animado",
        ],
    ),
    (
        "wall_live_failed_body",
        [
            "Windows can't decode that file. Install its codec from the Microsoft Store (HEVC, VP9, AV1) or use an H.264 MP4. Your usual wallpaper is back.",
            "Windows no puede leer ese archivo. Instala su códec desde Microsoft Store (HEVC, VP9, AV1) o usa un MP4 H.264. Vuelve tu fondo de siempre.",
            "Windows ne peut pas lire ce fichier. Installez son codec depuis le Microsoft Store (HEVC, VP9, AV1) ou utilisez un MP4 H.264. Votre fond habituel est de retour.",
            "O Windows não consegue ler esse arquivo. Instale o codec na Microsoft Store (HEVC, VP9, AV1) ou use um MP4 H.264. Seu fundo de sempre voltou.",
        ],
    ),
    (
        "wall_live_gone_body",
        [
            "Its file is not there any more. Your usual wallpaper is back.",
            "Su archivo ya no está. Vuelve tu fondo de siempre.",
            "Son fichier n'existe plus. Votre fond habituel est de retour.",
            "O arquivo não existe mais. Seu fundo de sempre voltou.",
        ],
    ),
    (
        "wall_needs_desktop",
        [
            "Videos need Norbanner's desktop on",
            "Los vídeos necesitan el escritorio de Norbanner activado",
            "Les vidéos demandent le bureau de Norbanner",
            "Vídeos precisam da área de trabalho do Norbanner",
        ],
    ),
    (
        "wall_engine_body",
        [
            "Take its wallpaper off, or close it, to use one from here.",
            "Quita su fondo o ciérralo para usar uno de aquí.",
            "Retirez son fond ou fermez-le pour en utiliser un d'ici.",
            "Remova o fundo dele ou feche-o para usar um daqui.",
        ],
    ),
    (
        "wall_engine_took_over",
        [
            "Wallpaper Engine's wallpaper shows now",
            "Ahora se ve el fondo de Wallpaper Engine",
            "Le fond de Wallpaper Engine s'affiche",
            "Agora aparece o fundo do Wallpaper Engine",
        ],
    ),
    (
        "wall_engine_took_over_body",
        [
            "Your animated wallpaper waits, and comes back when it closes.",
            "Tu fondo animado queda en pausa y vuelve al cerrarlo.",
            "Votre fond animé attend et revient à sa fermeture.",
            "Seu fundo animado espera e volta quando ele fechar.",
        ],
    ),
    (
        "wall_unsupported_body",
        [
            "That kind of file can't be a wallpaper.",
            "Ese tipo de archivo no puede ser un fondo.",
            "Ce type de fichier ne peut pas être un fond.",
            "Esse tipo de arquivo não pode ser um fundo.",
        ],
    ),
    (
        "wall_missing_body",
        [
            "The file is not there any more.",
            "El archivo ya no está.",
            "Le fichier n'existe plus.",
            "O arquivo não existe mais.",
        ],
    ),
    (
        "cmd_next_wallpaper",
        [
            "Next wallpaper",
            "Siguiente fondo",
            "Fond suivant",
            "Próximo fundo",
        ],
    ),
    (
        "cmd_random_wallpaper",
        [
            "Random wallpaper",
            "Fondo al azar",
            "Fond au hasard",
            "Papel de parede aleatório",
        ],
    ),
    (
        "cmd_random_wallpaper_desc",
        [
            "Any one from your folder",
            "Uno cualquiera de tu carpeta",
            "N’importe lequel de votre dossier",
            "Qualquer um da sua pasta",
        ],
    ),
    (
        "cmd_next_wallpaper_desc",
        [
            "The next one in your folder",
            "El siguiente de tu carpeta",
            "Le suivant de votre dossier",
            "O próximo da sua pasta",
        ],
    ),
    (
        "cmd_live",
        [
            "Video or GIF as wallpaper…",
            "Vídeo o GIF de fondo…",
            "Vidéo ou GIF en fond…",
            "Vídeo ou GIF de fundo…",
        ],
    ),
    (
        "cmd_live_desc",
        [
            "Choose a file from anywhere",
            "Elige un archivo de donde quieras",
            "Choisissez un fichier n'importe où",
            "Escolha um arquivo de qualquer lugar",
        ],
    ),
    (
        "cmd_still_desc",
        [
            "Back to your still wallpaper",
            "Vuelve a tu fondo fijo",
            "Retour à votre fond fixe",
            "Volta ao seu fundo fixo",
        ],
    ),
    (
        "cmd_walls_desc",
        [
            "Where >wallpaper takes them from",
            "De dónde los saca >wallpaper",
            "D'où >wallpaper les prend",
            "De onde >wallpaper os tira",
        ],
    ),
    (
        "cmd_icons",
        [
            "Desktop icons",
            "Iconos del escritorio",
            "Icônes du bureau",
            "Ícones da área de trabalho",
        ],
    ),
    (
        "cmd_icons_hide",
        ["Hide them", "Ocultarlos", "Les masquer", "Ocultá-los"],
    ),
    (
        "cmd_icons_show",
        ["Show them", "Mostrarlos", "Les afficher", "Mostrá-los"],
    ),
    (
        "cmd_keyboard_desc",
        [
            "Type in another language",
            "Escribe en otro idioma",
            "Écrire dans une autre langue",
            "Escreva em outro idioma",
        ],
    ),
    (
        "cmd_screenshot",
        [
            "Screenshot",
            "Captura de pantalla",
            "Capture d'écran",
            "Captura de tela",
        ],
    ),
    (
        "cmd_screenshot_desc",
        [
            "Pick the part of the screen",
            "Elige la parte de la pantalla",
            "Choisissez la partie de l'écran",
            "Escolha a parte da tela",
        ],
    ),
    (
        "cmd_dashboard",
        ["Dashboard", "Panel", "Tableau de bord", "Painel"],
    ),
    (
        "cmd_dashboard_desc",
        [
            "Music, weather and performance",
            "Música, tiempo y rendimiento",
            "Musique, météo et performances",
            "Música, clima e desempenho",
        ],
    ),
    (
        "cmd_tasks_desc",
        [
            "Windows' running programs",
            "Los programas abiertos en Windows",
            "Les programmes ouverts dans Windows",
            "Os programas abertos no Windows",
        ],
    ),
    (
        "shortcut_taken",
        [
            "Shortcut not available",
            "Atajo no disponible",
            "Raccourci indisponible",
            "Atalho indisponível",
        ],
    ),
    (
        "shortcut_taken_body",
        [
            "{}: another program or Windows uses it. Choose another in Settings.",
            "{}: lo usa otro programa o Windows. Elige otro en Ajustes.",
            "{} : un autre programme ou Windows l'utilise. Choisissez-en un autre dans Réglages.",
            "{}: outro programa ou o Windows o usa. Escolha outro em Ajustes.",
        ],
    ),
    (
        "end_task",
        [
            "End task",
            "Finalizar tarea",
            "Fin de tâche",
            "Finalizar tarefa",
        ],
    ),
    (
        "end_task_body",
        [
            "All its windows close at once, and what was not saved is lost.",
            "Se cierran al instante todas sus ventanas y se pierde lo que no se haya guardado.",
            "Toutes ses fenêtres se ferment aussitôt et ce qui n'était pas enregistré est perdu.",
            "Todas as suas janelas fecham na hora e o que não foi salvo é perdido.",
        ],
    ),
    (
        "end_task_failed",
        [
            "Couldn't end the task",
            "No se pudo finalizar la tarea",
            "Impossible de terminer la tâche",
            "Não foi possível finalizar a tarefa",
        ],
    ),
    (
        "end_task_failed_body",
        [
            "Windows protects it, or it runs as administrator.",
            "Windows la protege o se ejecuta como administrador.",
            "Windows la protège ou elle s'exécute en administrateur.",
            "O Windows a protege ou ela roda como administrador.",
        ],
    ),
    (
        "app_menu",
        [
            "App's menu",
            "Menú de la app",
            "Menu de l'app",
            "Menu do app",
        ],
    ),
    (
        "reset_size",
        [
            "Original size",
            "Tamaño original",
            "Taille d'origine",
            "Tamanho original",
        ],
    ),
    (
        "liquid",
        [
            "Liquid glass",
            "Vidrio líquido",
            "Verre liquide",
            "Vidro líquido",
        ],
    ),
    (
        "beautiful",
        ["Beautiful", "Beautiful", "Beautiful", "Beautiful"],
    ),
    ("karaoke", ["Karaoke", "Karaoke", "Karaoké", "Karaokê"]),
    ("pop", ["Pop", "Pop", "Pop", "Pop"]),
    ("neon", ["Neon", "Neón", "Néon", "Neon"]),
    (
        "typewriter",
        [
            "Typewriter",
            "Máquina de escribir",
            "Machine à écrire",
            "Máquina de escrever",
        ],
    ),
    ("menu_font", ["Font", "Fuente", "Police", "Fonte"]),
    (
        "font_theme",
        [
            "Theme's (Rubik)",
            "La del tema (Rubik)",
            "Celle du thème (Rubik)",
            "A do tema (Rubik)",
        ],
    ),
    ("columns", ["Columns", "Columnas", "Colonnes", "Colunas"]),
    ("lock", ["Lock", "Bloquear", "Verrouiller", "Bloquear"]),
    (
        "unlock",
        ["Unlock", "Desbloquear", "Déverrouiller", "Desbloquear"],
    ),
    (
        "auto_hide",
        [
            "Auto-hide",
            "Autoocultar",
            "Masquer auto",
            "Ocultar automático",
        ],
    ),
    (
        "auto_hide_off",
        [
            "Always show",
            "Mostrar siempre",
            "Toujours afficher",
            "Mostrar sempre",
        ],
    ),
    (
        "columns_auto",
        ["Automatic", "Automáticas", "Automatiques", "Automáticas"],
    ),
    ("collapse", ["Collapse", "Contraer", "Replier", "Recolher"]),
    ("expand", ["Expand", "Expandir", "Déplier", "Expandir"]),
    (
        "place_automatically",
        [
            "Place automatically",
            "Colocar automáticamente",
            "Placer automatiquement",
            "Posicionar automaticamente",
        ],
    ),
    (
        "group_folders",
        ["Folders", "Carpetas", "Dossiers", "Pastas"],
    ),
    ("group_files", ["Files", "Archivos", "Fichiers", "Arquivos"]),
    ("group_system", ["System", "Sistema", "Système", "Sistema"]),
    (
        "organize",
        ["Organize", "Organizar", "Organiser", "Organizar"],
    ),
    (
        "arrange_free",
        [
            "Free (as I place them)",
            "Libre (como los pongo)",
            "Libre (comme je les place)",
            "Livre (como eu coloco)",
        ],
    ),
    (
        "arrange_categories",
        [
            "Group by category",
            "Agrupar por categorías",
            "Grouper par catégorie",
            "Agrupar por categoria",
        ],
    ),
    (
        "sort_name",
        [
            "Sort by name",
            "Ordenar por nombre",
            "Trier par nom",
            "Ordenar por nome",
        ],
    ),
    (
        "sort_type",
        [
            "Sort by type",
            "Ordenar por tipo",
            "Trier par type",
            "Ordenar por tipo",
        ],
    ),
    (
        "move_to_category",
        [
            "Move to category",
            "Mover a categoría",
            "Déplacer vers la catégorie",
            "Mover para categoria",
        ],
    ),
    (
        "guess_category",
        [
            "Automatic category",
            "Categoría automática",
            "Catégorie automatique",
            "Categoria automática",
        ],
    ),
    ("crystal", ["Glass", "Cristal", "Verre", "Vidro"]),
    ("wave", ["Wave", "Onda", "Onde", "Onda"]),
    ("vinyl", ["Vinyl", "Vinilo", "Vinyle", "Vinil"]),
    ("poster", ["Poster", "Póster", "Affiche", "Pôster"]),
    ("pill", ["Pill", "Cápsula", "Pilule", "Cápsula"]),
    ("audio_output", ["Output", "Salida", "Sortie", "Saída"]),
    (
        "session_logout",
        ["Sign out", "Cerrar sesión", "Déconnexion", "Sair"],
    ),
    (
        "shutting_down",
        [
            "Shutting down…",
            "Apagando…",
            "Arrêt en cours…",
            "Desligando…",
        ],
    ),
    (
        "restarting",
        [
            "Restarting…",
            "Reiniciando…",
            "Redémarrage…",
            "Reiniciando…",
        ],
    ),
    (
        "signing_out",
        [
            "Signing out…",
            "Cerrando sesión…",
            "Déconnexion…",
            "Saindo…",
        ],
    ),
    (
        "return_windows",
        [
            "Back to Windows",
            "Volver a Windows",
            "Revenir à Windows",
            "Voltar ao Windows",
        ],
    ),
    (
        "return_windows_desc",
        [
            "Close Norbanner and bring Windows' taskbar back",
            "Cierra Norbanner y devuelve la barra de tareas de Windows",
            "Ferme Norbanner et rend la barre des tâches de Windows",
            "Fecha o Norbanner e devolve a barra de tarefas do Windows",
        ],
    ),
    (
        "return_windows_title",
        [
            "Back to Windows",
            "Volver a Windows",
            "Revenir à Windows",
            "Voltar ao Windows",
        ],
    ),
    (
        "return_windows_body",
        [
            "Norbanner will close, Windows' taskbar will come back and File Explorer will restart.\n\nYou can open Norbanner again from the Start menu whenever you like. Continue?",
            "Norbanner se cerrará, volverá la barra de tareas de Windows y se reiniciará el Explorador de archivos.\n\nPuedes volver a abrir Norbanner desde el menú Inicio cuando quieras. ¿Continuar?",
            "Norbanner va se fermer, la barre des tâches de Windows va revenir et l'Explorateur de fichiers va redémarrer.\n\nVous pourrez rouvrir Norbanner depuis le menu Démarrer quand vous voudrez. Continuer ?",
            "O Norbanner vai fechar, a barra de tarefas do Windows vai voltar e o Explorador de Arquivos vai reiniciar.\n\nVocê pode abrir o Norbanner de novo pelo menu Iniciar quando quiser. Continuar?",
        ],
    ),
    (
        "swap_apps_name",
        [
            "Swap app icons and name",
            "Intercambiar iconos y nombre de la app",
            "Échanger les icônes et le nom de l’app",
            "Trocar ícones e nome do app",
        ],
    ),
    (
        "pin_shortcut",
        [
            "Pin a shortcut…",
            "Anclar un acceso directo…",
            "Épingler un raccourci…",
            "Fixar um atalho…",
        ],
    ),
    (
        "pin_shortcut_title",
        [
            "Choose a program or shortcut to pin to the bar",
            "Elige un programa o acceso directo para anclar a la barra",
            "Choisissez un programme ou un raccourci à épingler",
            "Escolha um programa ou atalho para fixar na barra",
        ],
    ),
    (
        "star_continue",
        ["CONTINUE?", "CONTINUAR?", "CONTINUER ?", "CONTINUAR?"],
    ),
    ("star_yes", ["YES", "SI", "OUI", "SIM"]),
    (
        "live_wallpaper",
        [
            "Animated wallpaper (GIF or video)…",
            "Fondo animado (GIF o vídeo)…",
            "Fond animé (GIF ou vidéo)…",
            "Fundo animado (GIF ou vídeo)…",
        ],
    ),
    (
        "music_wall",
        [
            "Musical wallpaper",
            "Fondo musical",
            "Fond musical",
            "Fundo musical",
        ],
    ),
    (
        "music_wall_switch",
        ["Show it", "Activado", "Activé", "Ativado"],
    ),
    (
        "music_wall_song",
        [
            "The song's colour",
            "Color de la canción",
            "Couleur de la chanson",
            "Cor da música",
        ],
    ),
    (
        "music_wall_theme",
        [
            "The theme's colour",
            "Color del tema",
            "Couleur du thème",
            "Cor do tema",
        ],
    ),
    (
        "music_wall_own",
        [
            "Choose the colours…",
            "Elegir los colores…",
            "Choisir les couleurs…",
            "Escolher as cores…",
        ],
    ),
    (
        "music_wall_desc",
        [
            "The word being sung, huge, moving with the beats",
            "La palabra que se canta, enorme y al ritmo de los golpes",
            "Le mot chanté, en grand, au rythme des temps",
            "A palavra cantada, enorme, no ritmo das batidas",
        ],
    ),
    (
        "music_wall_take_off",
        [
            "Remove the musical wallpaper",
            "Quitar el fondo musical",
            "Retirer le fond musical",
            "Remover o fundo musical",
        ],
    ),
    (
        "music_wall_on",
        [
            "Musical wallpaper on",
            "Fondo musical activado",
            "Fond musical activé",
            "Fundo musical ativado",
        ],
    ),
    (
        "music_wall_on_body",
        [
            "Your wallpaper, the widgets in depth and the lyrics widget come back when you turn it off.",
            "Tu fondo, los widgets en profundidad y el de letras vuelven al quitarlo.",
            "Votre fond, les widgets en profondeur et celui des paroles reviennent quand vous le retirez.",
            "Seu fundo, os widgets em profundidade e o de letras voltam quando você o remover.",
        ],
    ),
    (
        "music_wall_off",
        [
            "Musical wallpaper removed",
            "Fondo musical quitado",
            "Fond musical retiré",
            "Fundo musical removido",
        ],
    ),
    (
        "music_wall_failed",
        [
            "The musical wallpaper can't be turned on",
            "No se puede activar el fondo musical",
            "Impossible d'activer le fond musical",
            "Não é possível ativar o fundo musical",
        ],
    ),
    (
        "music_wall_engine_body",
        [
            "Wallpaper Engine is running. Take its wallpaper off, or close it, and try again.",
            "Wallpaper Engine está activo. Quita su fondo o ciérralo y vuelve a intentarlo.",
            "Wallpaper Engine est actif. Retirez son fond ou fermez-le, puis réessayez.",
            "O Wallpaper Engine está ativo. Remova o fundo dele ou feche-o e tente de novo.",
        ],
    ),
    (
        "music_wall_waits_body",
        [
            "Your musical wallpaper waits, and comes back when it closes.",
            "Tu fondo musical queda en pausa y vuelve al cerrarlo.",
            "Votre fond musical attend et revient à sa fermeture.",
            "Seu fundo musical espera e volta quando ele fechar.",
        ],
    ),
    (
        "music_wall_needs_desktop",
        [
            "Turn on Norbanner's desktop in Settings first.",
            "Activa antes el escritorio de Norbanner en Configuración.",
            "Activez d'abord le bureau de Norbanner dans les réglages.",
            "Ative antes a área de trabalho do Norbanner nas configurações.",
        ],
    ),
    (
        "wall_colours",
        [
            "Musical wallpaper colours",
            "Colores del fondo musical",
            "Couleurs du fond musical",
            "Cores do fundo musical",
        ],
    ),
    ("wall_song", ["Song", "Canción", "Chanson", "Música"]),
    ("wall_theme", ["Theme", "Tema", "Thème", "Tema"]),
    ("wall_own", ["Own", "Propios", "Perso", "Próprias"]),
    ("wall_left", ["Left", "Izquierda", "Gauche", "Esquerda"]),
    ("wall_right", ["Right", "Derecha", "Droite", "Direita"]),
    (
        "wall_letters",
        [
            "The letters take the colour that reads best.",
            "Las letras toman el color que mejor se lee.",
            "Les lettres prennent la couleur la plus lisible.",
            "As letras usam a cor mais legível.",
        ],
    ),
    (
        "live_wallpaper_off",
        [
            "Remove the animated wallpaper",
            "Quitar el fondo animado",
            "Retirer le fond animé",
            "Remover o fundo animado",
        ],
    ),
    (
        "shelf_empty",
        [
            "Drop files, pictures or text here, or click to paste what you copied",
            "Suelta archivos, imágenes o texto, o haz clic para pegar lo copiado",
            "Déposez fichiers, images ou texte, ou cliquez pour coller",
            "Solte arquivos, imagens ou texto, ou clique para colar",
        ],
    ),
    ("shelf_picture", ["Image", "Imagen", "Image", "Imagem"]),
    (
        "shelf_drop",
        [
            "Let go to keep it here",
            "Suéltalo para guardarlo aquí",
            "Relâchez pour le garder ici",
            "Solte para guardar aqui",
        ],
    ),
    (
        "move_to_monitor",
        [
            "Move to monitor {}",
            "Mover al monitor {}",
            "Déplacer vers l’écran {}",
            "Mover para o monitor {}",
        ],
    ),
    (
        "bring_here",
        [
            "Bring to this monitor",
            "Traer a este monitor",
            "Amener sur cet écran",
            "Trazer para este monitor",
        ],
    ),
    (
        "folder_empty",
        [
            "Drag apps here from the menu, or right-click an app",
            "Arrastra apps aquí desde el menú, o clic derecho en una app",
            "Glissez des apps ici depuis le menu, ou clic droit sur une app",
            "Arraste apps para cá do menu, ou clique com o botão direito numa app",
        ],
    ),
    (
        "new_folder",
        [
            "New app folder",
            "Nueva carpeta de apps",
            "Nouveau dossier d'apps",
            "Nova pasta de apps",
        ],
    ),
    (
        "new_folder_desc",
        [
            "A folder in the bar for your apps (Games, Office…)",
            "Una carpeta en la barra para tus apps (Juegos, Office…)",
            "Un dossier dans la barre pour vos apps (Jeux, Office…)",
            "Uma pasta na barra para as suas apps (Jogos, Office…)",
        ],
    ),
    (
        "folder_type_name",
        [
            "Type the folder's name",
            "Escribe el nombre de la carpeta",
            "Tapez le nom du dossier",
            "Escreva o nome da pasta",
        ],
    ),
    (
        "folder_create",
        [
            "Create the folder",
            "Crear la carpeta",
            "Créer le dossier",
            "Criar a pasta",
        ],
    ),
    (
        "folder_add",
        ["Add to {}", "Añadir a {}", "Ajouter à {}", "Adicionar a {}"],
    ),
    (
        "folder_remove",
        [
            "Remove from {}",
            "Quitar de {}",
            "Retirer de {}",
            "Remover de {}",
        ],
    ),
    (
        "folder_rename",
        ["Rename", "Renombrar", "Renommer", "Renomear"],
    ),
    (
        "rename_type_name",
        [
            "Type the new name",
            "Escribe el nombre nuevo",
            "Tapez le nouveau nom",
            "Escreva o novo nome",
        ],
    ),
    (
        "rename_from",
        [
            "Rename “{}”",
            "Renombrar «{}»",
            "Renommer « {} »",
            "Renomear “{}”",
        ],
    ),
    (
        "rename_invalid",
        [
            "A name can't have any of these: \\ / : * ? \" < > |",
            "Un nombre no puede llevar nada de esto: \\ / : * ? \" < > |",
            "Un nom ne peut contenir aucun de ces signes : \\ / : * ? \" < > |",
            "Um nome não pode ter nenhum destes: \\ / : * ? \" < > |",
        ],
    ),
    (
        "rename_taken",
        [
            "There is already something with that name",
            "Ya hay algo con ese nombre",
            "Ce nom est déjà pris",
            "Já existe algo com esse nome",
        ],
    ),
    (
        "folder_delete",
        [
            "Delete the folder",
            "Eliminar la carpeta",
            "Supprimer le dossier",
            "Excluir a pasta",
        ],
    ),
    ("star_no", ["NO", "NO", "NON", "NAO"]),
    (
        "star_auto",
        ["STARTING IN", "EMPIEZA EN", "DEBUT DANS", "COMECA EM"],
    ),
    (
        "going_to_sleep",
        [
            "Going to sleep…",
            "Entrando en suspensión…",
            "Mise en veille…",
            "Entrando em suspensão…",
        ],
    ),
    (
        "session_lock",
        ["Lock", "Bloquear", "Verrouiller", "Bloquear"],
    ),
    ("cc_capture", ["Capture", "Capturar", "Capture", "Capturar"]),
    ("cc_mute", ["Mute", "Silenciar", "Muet", "Silenciar"]),
    ("cc_unmute", ["Muted", "Silenciado", "Muet", "Silenciado"]),
    (
        "cc_settings",
        ["Settings", "Ajustes", "Réglages", "Ajustes"],
    ),
    ("cc_off", ["Off", "Apagado", "Désactivé", "Desligado"]),
    (
        "cc_unavailable",
        [
            "Not available",
            "No disponible",
            "Indisponible",
            "Indisponível",
        ],
    ),
    (
        "cc_not_connected",
        [
            "Not connected",
            "Sin conexión",
            "Non connecté",
            "Sem conexão",
        ],
    ),
    (
        "cc_no_internet",
        [
            "No internet",
            "Sin internet",
            "Sans internet",
            "Sem internet",
        ],
    ),
    (
        "timer_title",
        ["Timer", "Temporizador", "Minuteur", "Temporizador"],
    ),
    (
        "timer_pick",
        [
            "Choose how many minutes",
            "Elige los minutos",
            "Choisissez la durée (minutes)",
            "Escolha os minutos",
        ],
    ),
    (
        "timer_cancel",
        ["Cancel", "Cancelar", "Annuler", "Cancelar"],
    ),
    (
        "timer_done",
        [
            "Time is up",
            "Se acabó el tiempo",
            "Temps écoulé",
            "O tempo acabou",
        ],
    ),
    (
        "session_shutdown",
        ["Shut down", "Apagar", "Éteindre", "Desligar"],
    ),
    (
        "session_sleep",
        ["Sleep", "Suspender", "Veille", "Suspender"],
    ),
    (
        "session_restart",
        ["Restart", "Reiniciar", "Redémarrer", "Reiniciar"],
    ),
    ("audio_input", ["Input", "Entrada", "Entrée", "Entrada"]),
    (
        "spatial_sound",
        [
            "Spatial sound",
            "Sonido espacial",
            "Son spatial",
            "Som espacial",
        ],
    ),
    (
        "mic_test",
        [
            "Test microphone",
            "Probar micrófono",
            "Tester le micro",
            "Testar microfone",
        ],
    ),
    (
        "mic_testing",
        [
            "Speak to test",
            "Habla para probar",
            "Parlez pour tester",
            "Fale para testar",
        ],
    ),
    (
        "volume_mixer",
        [
            "Volume mixer",
            "Mezclador de volumen",
            "Mélangeur de volume",
            "Mixer de volume",
        ],
    ),
    (
        "sync_layouts",
        [
            "Copy this layout to the other screen setups",
            "Copiar este diseño a las otras pantallas",
            "Copier cette disposition aux autres écrans",
            "Copiar este layout para as outras telas",
        ],
    ),
    (
        "bt_looking",
        ["Looking…", "Buscando…", "Recherche…", "Procurando…"],
    ),
    (
        "bt_no_adapter",
        [
            "No Bluetooth on this computer",
            "Este equipo no tiene Bluetooth",
            "Pas de Bluetooth sur cet ordinateur",
            "Este computador não tem Bluetooth",
        ],
    ),
    (
        "bt_off",
        [
            "Bluetooth is off",
            "El Bluetooth está apagado",
            "Le Bluetooth est désactivé",
            "O Bluetooth está desligado",
        ],
    ),
    (
        "bt_none",
        [
            "No devices. Search to find some nearby.",
            "No hay dispositivos. Busca para encontrar los de cerca.",
            "Aucun appareil. Lancez une recherche à proximité.",
            "Nenhum dispositivo. Pesquise para encontrar os próximos.",
        ],
    ),
    (
        "bt_my_devices",
        [
            "My devices",
            "Mis dispositivos",
            "Mes appareils",
            "Meus dispositivos",
        ],
    ),
    ("bt_nearby", ["Nearby", "Cerca", "À proximité", "Por perto"]),
    (
        "bt_searching",
        [
            "Searching for devices…",
            "Buscando dispositivos…",
            "Recherche d'appareils…",
            "Procurando dispositivos…",
        ],
    ),
    (
        "bt_settings",
        [
            "Bluetooth settings",
            "Configuración de Bluetooth",
            "Paramètres Bluetooth",
            "Configurações de Bluetooth",
        ],
    ),
    ("bt_audio", ["Audio", "Audio", "Audio", "Áudio"]),
    ("bt_keyboard", ["Keyboard", "Teclado", "Clavier", "Teclado"]),
    ("bt_mouse", ["Mouse", "Ratón", "Souris", "Mouse"]),
    ("bt_gamepad", ["Controller", "Mando", "Manette", "Controle"]),
    ("bt_phone", ["Phone", "Teléfono", "Téléphone", "Telefone"]),
    (
        "bt_computer",
        ["Computer", "Ordenador", "Ordinateur", "Computador"],
    ),
    ("bt_watch", ["Watch", "Reloj", "Montre", "Relógio"]),
    (
        "bt_device",
        ["Device", "Dispositivo", "Appareil", "Dispositivo"],
    ),
    (
        "bt_connected",
        ["Connected", "Conectado", "Connecté", "Conectado"],
    ),
    ("bt_paired", ["Paired", "Vinculado", "Associé", "Pareado"]),
    (
        "bt_working",
        ["One moment…", "Un momento…", "Un instant…", "Um momento…"],
    ),
    ("bt_pair", ["Pair", "Vincular", "Associer", "Parear"]),
    (
        "bt_unpair",
        ["Remove", "Desvincular", "Dissocier", "Remover"],
    ),
    (
        "bt_wakes",
        [
            "It connects by itself when it is on and nearby.",
            "Se conecta solo cuando está encendido y cerca.",
            "Il se connecte seul quand il est allumé et à proximité.",
            "Conecta-se sozinho quando está ligado e por perto.",
        ],
    ),
    (
        "bt_pair_failed",
        [
            "Could not pair",
            "No se pudo vincular",
            "Association impossible",
            "Não foi possível parear",
        ],
    ),
    (
        "bt_unpair_failed",
        [
            "Could not remove it",
            "No se pudo desvincular",
            "Dissociation impossible",
            "Não foi possível remover",
        ],
    ),
    (
        "bt_switch_failed",
        [
            "It did not answer: is it on and nearby?",
            "No respondió: ¿está encendido y cerca?",
            "Pas de réponse : est-il allumé et à proximité ?",
            "Não respondeu: está ligado e por perto?",
        ],
    ),
    (
        "wifi_scanning",
        [
            "Looking for networks…",
            "Buscando redes…",
            "Recherche de réseaux…",
            "Procurando redes…",
        ],
    ),
    (
        "wifi_no_adapter",
        [
            "No Wi-Fi adapter",
            "No hay adaptador Wi-Fi",
            "Aucun adaptateur Wi-Fi",
            "Nenhum adaptador Wi-Fi",
        ],
    ),
    (
        "wifi_off",
        [
            "Wi-Fi is off",
            "El Wi-Fi está apagado",
            "Le Wi-Fi est désactivé",
            "O Wi-Fi está desligado",
        ],
    ),
    (
        "wifi_none",
        [
            "No networks nearby",
            "No hay redes cerca",
            "Aucun réseau à proximité",
            "Nenhuma rede por perto",
        ],
    ),
    (
        "wifi_location",
        [
            "Windows hides the networks from desktop apps while location is off for them.",
            "Windows oculta las redes a las apps de escritorio mientras la ubicación esté apagada para ellas.",
            "Windows masque les réseaux aux applications de bureau tant que la localisation leur est désactivée.",
            "O Windows oculta as redes dos apps da área de trabalho enquanto a localização estiver desligada para eles.",
        ],
    ),
    (
        "wifi_open_location",
        [
            "Location settings",
            "Ajustes de ubicación",
            "Paramètres de localisation",
            "Configurações de localização",
        ],
    ),
    (
        "wifi_connected",
        ["Connected", "Conectado", "Connecté", "Conectado"],
    ),
    ("wifi_saved", ["Saved", "Guardada", "Enregistré", "Salva"]),
    (
        "wifi_secured",
        ["Secured", "Protegida", "Sécurisé", "Protegida"],
    ),
    ("wifi_open_network", ["Open", "Abierta", "Ouvert", "Aberta"]),
    (
        "wifi_connect",
        ["Connect", "Conectar", "Se connecter", "Conectar"],
    ),
    (
        "wifi_disconnect",
        ["Disconnect", "Desconectar", "Se déconnecter", "Desconectar"],
    ),
    ("wifi_forget", ["Forget", "Olvidar", "Oublier", "Esquecer"]),
    (
        "wifi_password",
        ["Password", "Contraseña", "Mot de passe", "Senha"],
    ),
    (
        "wifi_joining",
        ["Connecting…", "Conectando…", "Connexion…", "Conectando…"],
    ),
    (
        "wifi_wrong",
        [
            "Wrong password",
            "Contraseña incorrecta",
            "Mot de passe incorrect",
            "Senha incorreta",
        ],
    ),
    (
        "wifi_failed",
        [
            "Could not connect",
            "No se pudo conectar",
            "Connexion impossible",
            "Não foi possível conectar",
        ],
    ),
    (
        "wifi_unavailable",
        [
            "The network is out of range",
            "La red ya no está al alcance",
            "Le réseau est hors de portée",
            "A rede está fora de alcance",
        ],
    ),
    (
        "wifi_settings",
        [
            "Network settings",
            "Configuración de red",
            "Paramètres réseau",
            "Configurações de rede",
        ],
    ),
    (
        "keyboard_title",
        [
            "Keyboard language",
            "Idioma del teclado",
            "Langue du clavier",
            "Idioma do teclado",
        ],
    ),
    (
        "keyboard_settings",
        [
            "Add or remove languages",
            "Añadir o quitar idiomas",
            "Ajouter ou retirer des langues",
            "Adicionar ou remover idiomas",
        ],
    ),
    (
        "battery_title",
        ["Battery", "Batería", "Batterie", "Bateria"],
    ),
    (
        "battery_charging",
        ["Charging", "Cargando", "En charge", "Carregando"],
    ),
    (
        "battery_on_battery",
        ["On battery", "Con batería", "Sur batterie", "Na bateria"],
    ),
    (
        "battery_saver",
        [
            "Energy saver",
            "Ahorro de energía",
            "Économiseur d’énergie",
            "Economia de energia",
        ],
    ),
    ("power_saver_mode", ["Saver", "Ahorro", "Éco", "Economia"]),
    (
        "power_balanced",
        ["Balanced", "Equilibrado", "Équilibré", "Equilibrado"],
    ),
    (
        "power_performance",
        ["Performance", "Rendimiento", "Perf.", "Desempenho"],
    ),
    (
        "inbox_title",
        [
            "Notifications",
            "Notificaciones",
            "Notifications",
            "Notificações",
        ],
    ),
    (
        "inbox_clear",
        ["Clear all", "Borrar todo", "Tout effacer", "Limpar tudo"],
    ),
    (
        "inbox_empty",
        [
            "Nothing new",
            "No hay avisos",
            "Rien de nouveau",
            "Nenhum aviso",
        ],
    ),
    (
        "inbox_windows",
        [
            "Windows notifications",
            "Notificaciones de Windows",
            "Notifications de Windows",
            "Notificações do Windows",
        ],
    ),
    ("inbox_now", ["now", "ahora", "maintenant", "agora"]),
    (
        "inbox_update",
        [
            "A new version is ready to install",
            "Hay una versión nueva para instalar",
            "Une nouvelle version est prête à installer",
            "Há uma nova versão para instalar",
        ],
    ),
    (
        "inbox_updated",
        [
            "Norbanner was updated",
            "Norbanner se actualizó",
            "Norbanner a été mis à jour",
            "O Norbanner foi atualizado",
        ],
    ),
    (
        "battery_low",
        [
            "Low battery",
            "Batería baja",
            "Batterie faible",
            "Bateria fraca",
        ],
    ),
    (
        "battery_low_body",
        [
            "Plug in the charger soon.",
            "Conecta pronto el cargador.",
            "Branchez bientôt le chargeur.",
            "Conecte o carregador em breve.",
        ],
    ),
    (
        "battery_saver_off",
        [
            "Energy saver off",
            "Ahorro de energía desactivado",
            "Économiseur d’énergie désactivé",
            "Economia de energia desativada",
        ],
    ),
    (
        "battery_settings",
        [
            "Power settings",
            "Configuración de energía",
            "Paramètres d’alimentation",
            "Configurações de energia",
        ],
    ),
    (
        "weather_clear",
        ["Clear sky", "Despejado", "Ciel dégagé", "Céu limpo"],
    ),
    (
        "weather_partly_cloudy",
        [
            "Partly cloudy",
            "Parcialmente nublado",
            "Partiellement nuageux",
            "Parcialmente nublado",
        ],
    ),
    (
        "weather_cloudy",
        ["Cloudy", "Nublado", "Nuageux", "Nublado"],
    ),
    ("weather_fog", ["Foggy", "Niebla", "Brouillard", "Neblina"]),
    ("weather_rain", ["Rain", "Lluvia", "Pluie", "Chuva"]),
    ("weather_snow", ["Snow", "Nieve", "Neige", "Neve"]),
    (
        "weather_thunder",
        ["Thunderstorm", "Tormenta", "Orage", "Tempestade"],
    ),
    (
        "weather_feels_like",
        ["Feels like", "Sensación", "Ressenti", "Sensação"],
    ),
    (
        "weather_humidity",
        ["Humidity", "Humedad", "Humidité", "Umidade"],
    ),
    (
        "weather_high_low",
        ["High / Low", "Máx. / Mín.", "Max. / Min.", "Máx. / Mín."],
    ),
    ("weather_wind", ["Wind", "Viento", "Vent", "Vento"]),
    (
        "weather_rain_chance",
        [
            "Chance of rain",
            "Prob. de lluvia",
            "Risque de pluie",
            "Chance de chuva",
        ],
    ),
    (
        "weather_sunrise",
        ["Sunrise", "Amanecer", "Lever du soleil", "Nascer do sol"],
    ),
    (
        "weather_sunset",
        ["Sunset", "Atardecer", "Coucher du soleil", "Pôr do sol"],
    ),
    (
        "weather_next_hours",
        [
            "Next hours",
            "Próximas horas",
            "Prochaines heures",
            "Próximas horas",
        ],
    ),
    (
        "weather_forecast",
        [
            "7-day forecast",
            "Pronóstico de 7 días",
            "Prévisions à 7 jours",
            "Previsão de 7 dias",
        ],
    ),
    (
        "weather_retry",
        ["Try again", "Reintentar", "Réessayer", "Tentar de novo"],
    ),
    ("tab_dashboard", ["Home", "Inicio", "Accueil", "Início"]),
    ("tab_media", ["Media", "Medios", "Média", "Mídia"]),
    ("tab_performance", ["Perf.", "Rend.", "Perf.", "Desemp."]),
    (
        "performance_title",
        ["Performance", "Rendimiento", "Performances", "Desempenho"],
    ),
    (
        "network_activity",
        [
            "Network activity",
            "Actividad de red",
            "Activité réseau",
            "Atividade de rede",
        ],
    ),
    (
        "network_rx",
        ["Download", "Descarga", "Téléchargement", "Download"],
    ),
    ("network_tx", ["Upload", "Subida", "Envoi", "Upload"]),
    (
        "network_traffic_history",
        [
            "Recent traffic",
            "Tráfico reciente",
            "Trafic récent",
            "Tráfego recente",
        ],
    ),
    (
        "logical_threads",
        ["Threads", "Procesos", "Threads", "Threads"],
    ),
    ("system_uptime", ["Uptime", "Activo", "Durée", "Ligado"]),
    ("tab_weather", ["Weather", "Tiempo", "Météo", "Tempo"]),
    (
        "tab_workspaces",
        ["Spaces", "Espacios", "Espaces", "Espaços"],
    ),
    (
        "tab_terminal",
        ["Terminal", "Terminal", "Terminal", "Terminal"],
    ),
    ("tab_terminal_short", ["Term.", "Term.", "Term.", "Term."]),
    (
        "terminal_hint",
        [
            "Choose a shell to open",
            "Elige una terminal para abrir",
            "Choisissez un terminal à ouvrir",
            "Escolha um terminal para abrir",
        ],
    ),
    (
        "terminal_windows",
        [
            "Windows Terminal",
            "Windows Terminal",
            "Windows Terminal",
            "Windows Terminal",
        ],
    ),
    (
        "terminal_powershell",
        ["PowerShell", "PowerShell", "PowerShell", "PowerShell"],
    ),
    (
        "terminal_cmd",
        [
            "Command Prompt",
            "Símbolo del sistema",
            "Invite de commandes",
            "Prompt de Comando",
        ],
    ),
    ("workspace", ["Workspace", "Espacio", "Espace", "Espaço"]),
    (
        "ws_one",
        ["1 app", "1 aplicación", "1 application", "1 aplicativo"],
    ),
    (
        "ws_many",
        [
            "{} apps",
            "{} aplicaciones",
            "{} applications",
            "{} aplicativos",
        ],
    ),
    ("ws_here", ["Current", "Actual", "Actuel", "Atual"]),
    (
        "weather_loading",
        [
            "Finding the weather…",
            "Buscando el tiempo…",
            "Recherche de la météo…",
            "Buscando o tempo…",
        ],
    ),
    (
        "mixer_empty",
        [
            "No app is playing sound",
            "Ninguna app tiene sonido",
            "Aucune application ne joue de son",
            "Nenhum app está com som",
        ],
    ),
    (
        "mixer_apps",
        ["apps", "aplicaciones", "applications", "aplicativos"],
    ),
    (
        "mixer_one_app",
        ["app", "aplicación", "application", "aplicativo"],
    ),
    (
        "sound_settings",
        [
            "Sound settings",
            "Configuración de sonido",
            "Paramètres du son",
            "Configurações de som",
        ],
    ),
    ("spectrum", ["Spectrum", "Espectro", "Spectre", "Espectro"]),
    (
        "flip",
        ["Flip", "Flip (tarjetas)", "Flip (cartes)", "Flip (cartões)"],
    ),
    ("words", ["Words", "Palabras", "Mots", "Palavras"]),
    (
        "dots",
        ["LED dots", "Puntos LED", "Points LED", "Pontos LED"],
    ),
    ("orbit", ["Orbit", "Órbita", "Orbite", "Órbita"]),
    (
        "gradient",
        [
            "Big gradient",
            "Degradado grande",
            "Grand dégradé",
            "Degradê grande",
        ],
    ),
    ("lcd", ["Retro LCD", "LCD retro", "LCD rétro", "LCD retrô"]),
    ("outline", ["Outline", "Contorno", "Contour", "Contorno"]),
    (
        "depth",
        ["Depth", "Profundidad", "Profondeur", "Profundidade"],
    ),
    (
        "plug_charging",
        ["Charging", "Cargando", "En charge", "Carregando"],
    ),
    (
        "plug_connected",
        ["Connected", "Conectado", "Branché", "Conectado"],
    ),
    (
        "plug_unplugged",
        ["Unplugged", "Desconectado", "Débranché", "Desconectado"],
    ),
    (
        "menu_tilt_x",
        [
            "Horizontal tilt",
            "Inclinación horizontal",
            "Inclinaison horizontale",
            "Inclinação horizontal",
        ],
    ),
    (
        "menu_tilt_y",
        [
            "Vertical tilt",
            "Inclinación vertical",
            "Inclinaison verticale",
            "Inclinação vertical",
        ],
    ),
    (
        "tilt_top",
        ["Top closer", "Arriba cerca", "Haut proche", "Topo perto"],
    ),
    (
        "tilt_top_strong",
        [
            "Top closer (strong)",
            "Arriba cerca (fuerte)",
            "Haut proche (fort)",
            "Topo perto (forte)",
        ],
    ),
    (
        "tilt_bottom",
        ["Bottom closer", "Abajo cerca", "Bas proche", "Base perto"],
    ),
    (
        "tilt_bottom_strong",
        [
            "Bottom closer (strong)",
            "Abajo cerca (fuerte)",
            "Bas proche (fort)",
            "Base perto (forte)",
        ],
    ),
    (
        "color_theme",
        ["From the theme", "Del tema", "Du thème", "Do tema"],
    ),
    (
        "color_light",
        ["Brightness", "Brillo", "Luminosité", "Brilho"],
    ),
    (
        "tilt_x",
        ["Horizontal", "Horizontal", "Horizontale", "Horizontal"],
    ),
    ("tilt_y", ["Vertical", "Vertical", "Verticale", "Vertical"]),
    (
        "clock_split",
        [
            "Hours and minutes apart",
            "Separar horas y minutos",
            "Heures et minutes séparées",
            "Horas e minutos separados",
        ],
    ),
    ("w_date", ["Date", "Fecha", "Date", "Data"]),
    ("w_text", ["Text", "Texto", "Texte", "Texto"]),
    ("w_mascot", ["Mascot", "Mascota", "Mascotte", "Mascote"]),
    ("shirt", ["Uniform", "Uniforme", "Uniforme", "Uniforme"]),
    ("jacket", ["Jacket", "Chaqueta", "Veste", "Jaqueta"]),
    (
        "border",
        [
            "Sticker edge",
            "Borde de pegatina",
            "Bord d’autocollant",
            "Borda de adesivo",
        ],
    ),
    ("hair", ["Hair", "Pelo", "Cheveux", "Cabelo"]),
    ("hair_clips", ["Clips", "Ganchos", "Barrettes", "Presilhas"]),
    ("hair_brooch", ["Brooch", "Broche", "Broche", "Broche"]),
    ("hair_band", ["Headband", "Diadema", "Serre-tête", "Tiara"]),
    ("hair_bow", ["Bow", "Moño", "Nœud", "Laço"]),
    ("hair_fin", ["Fin", "Aleta", "Aileron", "Barbatana"]),
    ("hair_bare", ["Nothing", "Nada", "Rien", "Nada"]),
    (
        "mascot_ask",
        [
            "Ask her to…",
            "Pedirle que…",
            "Lui demander de…",
            "Pedir para ela…",
        ],
    ),
    ("ask_wave", ["Wave", "Salude", "Saluer", "Acenar"]),
    ("ask_dance", ["Dance", "Baile", "Danser", "Dançar"]),
    ("ask_sing", ["Sing", "Cante", "Chanter", "Cantar"]),
    (
        "ask_spin",
        ["Spin around", "Dé una vuelta", "Tourner", "Dar uma volta"],
    ),
    ("ask_jump", ["Jump", "Salte", "Sauter", "Pular"]),
    (
        "ask_stretch",
        ["Stretch", "Se estire", "S’étirer", "Se espreguiçar"],
    ),
    (
        "ask_walk",
        ["Take a walk", "Dé un paseo", "Se promener", "Passear"],
    ),
    (
        "ask_love",
        [
            "Send some love",
            "Mande cariño",
            "Envoyer de l’amour",
            "Mandar carinho",
        ],
    ),
    (
        "ask_sit",
        ["Sit down", "Se siente", "S’asseoir", "Se sentar"],
    ),
    (
        "ask_sleep",
        ["Go to sleep", "Se duerma", "Dormir", "Dormir"],
    ),
    (
        "mascot_kept",
        [
            "Kept on the shelf",
            "Guardado en la estantería",
            "Gardé sur l’étagère",
            "Guardado na estante",
        ],
    ),
    (
        "text_write",
        [
            "Write the text",
            "Escribir el texto",
            "Écrire le texte",
            "Escrever o texto",
        ],
    ),
    (
        "text_hint",
        ["Your text", "Tu texto", "Votre texte", "Seu texto"],
    ),
    ("plain", ["Plain", "Liso", "Uni", "Liso"]),
    (
        "duotone",
        [
            "Two-colour gradient",
            "Degradado de 2 colores",
            "Dégradé 2 couleurs",
            "Degradê de 2 cores",
        ],
    ),
    (
        "color_from",
        [
            "First colour",
            "Primer color",
            "Première couleur",
            "Primeira cor",
        ],
    ),
    (
        "color_to",
        [
            "Second colour",
            "Segundo color",
            "Deuxième couleur",
            "Segunda cor",
        ],
    ),
    (
        "depth_auto",
        ["Automatic", "Automática", "Automatique", "Automática"],
    ),
    (
        "depth_custom",
        ["Custom", "Personalizada", "Personnalisée", "Personalizada"],
    ),
    (
        "depth_edit",
        [
            "Edit the wallpaper's depth",
            "Editar profundidad del fondo",
            "Modifier la profondeur du fond",
            "Editar profundidade do fundo",
        ],
    ),
    (
        "depth_choose",
        [
            "Choose what goes in front…",
            "Elegir lo que va delante…",
            "Choisir ce qui passe devant…",
            "Escolher o que fica na frente…",
        ],
    ),
    ("brush_front", ["Front", "Frente", "Devant", "Frente"]),
    ("brush_back", ["Back", "Fondo", "Fond", "Fundo"]),
    (
        "brush_fit",
        [
            "Follow the edges",
            "Ajustar a los bordes",
            "Suivre les contours",
            "Ajustar às bordas",
        ],
    ),
    ("brush_undo", ["Undo", "Deshacer", "Annuler", "Desfazer"]),
    (
        "brush_clear",
        ["Clear all", "Vaciar", "Tout effacer", "Limpar tudo"],
    ),
    (
        "brush_size_less",
        [
            "Smaller brush",
            "Pincel más pequeño",
            "Pinceau plus petit",
            "Pincel menor",
        ],
    ),
    (
        "brush_size_more",
        [
            "Larger brush",
            "Pincel más grande",
            "Pinceau plus grand",
            "Pincel maior",
        ],
    ),
    (
        "tools_expand",
        [
            "Show the names",
            "Mostrar los nombres",
            "Afficher les noms",
            "Mostrar os nomes",
        ],
    ),
    (
        "brush_hint",
        [
            "Paint what goes in front of the widgets. The wheel changes the brush’s size.",
            "Pinta lo que irá delante de los widgets. La rueda cambia el tamaño del pincel.",
            "Peignez ce qui passera devant les widgets. La molette change la taille du pinceau.",
            "Pinte o que ficará na frente dos widgets. A roda muda o tamanho do pincel.",
        ],
    ),
    (
        "depth_moving",
        [
            "Needs a still wallpaper: yours moves.",
            "Necesita un fondo fijo: el tuyo se mueve.",
            "Il faut un fond d'écran fixe : le vôtre bouge.",
            "Precisa de um fundo parado: o seu se move.",
        ],
    ),
    (
        "depth_missing",
        [
            "There is no wallpaper picture to look at.",
            "No hay una imagen de fondo que mirar.",
            "Il n'y a pas d'image de fond à regarder.",
            "Não há uma imagem de fundo para olhar.",
        ],
    ),
    (
        "depth_wait",
        [
            "Looking for the figure in your wallpaper…",
            "Buscando la figura de tu fondo…",
            "Recherche du sujet de votre fond…",
            "Procurando a figura do seu fundo…",
        ],
    ),
    (
        "depth_none",
        [
            "No clear figure in this wallpaper. Paint yours in “Custom”.",
            "Este fondo no tiene una figura clara. Píntala en «Personalizada».",
            "Pas de sujet net dans ce fond. Peignez-le dans « Personnalisée ».",
            "Este fundo não tem uma figura clara. Pinte a sua em “Personalizada”.",
        ],
    ),
    (
        "depth_apart",
        [
            "Drag the widget over the figure to see it.",
            "Arrastra el widget sobre la figura para notarlo.",
            "Faites glisser le widget sur le sujet pour le voir.",
            "Arraste o widget sobre a figura para notar.",
        ],
    ),
    ("huge", ["Huge", "Enorme", "Énorme", "Enorme"]),
    (
        "update_now",
        [
            "Update now",
            "Actualizar ahora",
            "Mettre à jour",
            "Atualizar agora",
        ],
    ),
    (
        "update_later",
        ["Later", "Más tarde", "Plus tard", "Mais tarde"],
    ),
    (
        "update_downloading",
        [
            "Downloading…",
            "Descargando…",
            "Téléchargement…",
            "Baixando…",
        ],
    ),
    (
        "update_installing",
        ["Installing…", "Instalando…", "Installation…", "Instalando…"],
    ),
    (
        "update_failed",
        [
            "Could not update",
            "No se pudo actualizar",
            "Échec de la mise à jour",
            "Não foi possível atualizar",
        ],
    ),
    (
        "update_retry",
        ["Try again", "Reintentar", "Réessayer", "Tentar de novo"],
    ),
    (
        "update_done",
        [
            "Updated to",
            "Actualizado a",
            "Mis à jour vers",
            "Atualizado para",
        ],
    ),
    ("update_ok", ["OK", "Aceptar", "OK", "OK"]),
    (
        "notes_folder",
        [
            "Open notes folder",
            "Abrir carpeta de notas",
            "Ouvrir le dossier des notes",
            "Abrir pasta de notas",
        ],
    ),
    (
        "notes_none",
        [
            "No other notes yet",
            "Aún no hay otras notas",
            "Pas encore d'autres notes",
            "Ainda não há outras notas",
        ],
    ),
    ("drip", ["Drip", "Goteo", "Gouttes", "Gotejamento"]),
    (
        "drip_rate",
        [
            "Drip rhythm",
            "Ritmo de goteo",
            "Rythme des gouttes",
            "Ritmo do gotejamento",
        ],
    ),
    ("drip_slow", ["Slow", "Lento", "Lent", "Lento"]),
    ("drip_normal", ["Normal", "Normal", "Normal", "Normal"]),
    ("drip_fast", ["Fast", "Rápido", "Rapide", "Rápido"]),
    ("record", ["Record", "Disco", "Disque", "Disco"]),
    ("front", ["Front", "Portada", "Couverture", "Capa"]),
    ("list", ["List", "Lista", "Liste", "Lista"]),
    ("sticky", ["Sticky", "Pósit", "Post-it", "Post-it"]),
    ("terminal", ["Terminal", "Terminal", "Terminal", "Terminal"]),
    ("summary", ["Summary", "Resumen", "Résumé", "Resumo"]),
    ("chart", ["Chart", "Gráfico", "Graphique", "Gráfico"]),
    (
        "tokens_today",
        [
            "tokens today",
            "tokens hoy",
            "tokens aujourd'hui",
            "tokens hoje",
        ],
    ),
    ("last_5h", ["5 h", "5 h", "5 h", "5 h"]),
    ("week", ["7 days", "7 días", "7 jours", "7 dias"]),
    (
        "resets_in",
        [
            "resets in {}",
            "se reinicia en {}",
            "se réinitialise dans {}",
            "reinicia em {}",
        ],
    ),
    ("reading", ["Reading…", "Leyendo…", "Lecture…", "Lendo…"]),
    (
        "no_claude",
        [
            "No Claude Code logs on this computer",
            "No hay registros de Claude Code en este equipo",
            "Aucun journal Claude Code sur cet ordinateur",
            "Nenhum registro do Claude Code neste computador",
        ],
    ),
    ("digital", ["Digital", "Digital", "Numérique", "Digital"]),
    ("analog", ["Analog", "Analógico", "Analogique", "Analógico"]),
    ("stacked", ["Stacked", "Apilado", "Empilé", "Empilhado"]),
    ("card", ["Card", "Tarjeta", "Carte", "Cartão"]),
    ("cover", ["Cover", "Carátula", "Pochette", "Capa"]),
    ("minimal", ["Minimal", "Mínimo", "Minimal", "Mínimo"]),
    ("lines", ["Lines", "Líneas", "Lignes", "Linhas"]),
    (
        "single",
        ["One line", "Una línea", "Une ligne", "Uma linha"],
    ),
    ("month", ["Month", "Mes", "Mois", "Mês"]),
    ("paper", ["Paper", "Papel", "Papier", "Papel"]),
    ("rings", ["Rings", "Anillos", "Anneaux", "Anéis"]),
    ("bars", ["Bars", "Barras", "Barres", "Barras"]),
    ("circle", ["Circle", "Círculo", "Cercle", "Círculo"]),
    (
        "liquid_glass",
        [
            "Liquid glass",
            "Cristal líquido",
            "Verre liquide",
            "Vidro líquido",
        ],
    ),
    (
        "liquid_glass_desc",
        [
            "The whole shell as clear glass, in the light or dark mode",
            "Todo Norbanner como un cristal transparente, en modo claro u oscuro",
            "Tout Norbanner en verre transparent, en mode clair ou sombre",
            "Todo o Norbanner como vidro transparente, no modo claro ou escuro",
        ],
    ),
    (
        "neon_frame",
        ["Neon frame", "Marco neón", "Cadre néon", "Moldura neon"],
    ),
    (
        "neon_turn_off",
        [
            "Turn off the neon light around the windows",
            "Apagar la luz neón alrededor de las ventanas",
            "Éteindre la lumière néon autour des fenêtres",
            "Desligar a luz neon em volta das janelas",
        ],
    ),
    (
        "neon_turn_on",
        [
            "Turn on the neon light around the windows",
            "Encender la luz neón alrededor de las ventanas",
            "Allumer la lumière néon autour des fenêtres",
            "Ligar a luz neon em volta das janelas",
        ],
    ),
    (
        "neon_on",
        [
            "Neon frame on",
            "Marco neón activado",
            "Cadre néon activé",
            "Moldura neon ativada",
        ],
    ),
    (
        "neon_off",
        [
            "Neon frame off",
            "Marco neón desactivado",
            "Cadre néon désactivé",
            "Moldura neon desativada",
        ],
    ),
    ("wall_current", ["Current", "Actual", "Actuel", "Atual"]),
    (
        "wall_applying",
        [
            "Applying wallpaper…",
            "Aplicando fondo…",
            "Application du fond…",
            "Aplicando papel de parede…",
        ],
    ),
    (
        "wall_applied",
        [
            "Wallpaper applied",
            "Fondo aplicado",
            "Fond appliqué",
            "Papel de parede aplicado",
        ],
    ),
    (
        "wall_failed",
        [
            "Couldn't set the wallpaper",
            "No se pudo aplicar el fondo",
            "Impossible d'appliquer le fond",
            "Não foi possível aplicar o papel de parede",
        ],
    ),
    (
        "wall_engine",
        [
            "Wallpaper Engine controls the wallpaper",
            "Wallpaper Engine controla el fondo",
            "Wallpaper Engine gère le fond",
            "O Wallpaper Engine controla o papel de parede",
        ],
    ),
    ("cmd_done", ["Done", "Listo", "Terminé", "Pronto"]),
    ("eye", ["Eye", "Ojo", "Œil", "Olho"]),
    ("mouth", ["Mouth", "Boca", "Bouche", "Boca"]),
    ("peaks", ["Peaks", "Picos", "Crêtes", "Picos"]),
    ("vis_bars", ["Bars", "Barras", "Barres", "Barras"]),
    (
        "vis_flow",
        ["Direction", "Dirección", "Direction", "Direção"],
    ),
    (
        "vis_grow",
        ["Grows from", "Crece desde", "Part de", "Cresce de"],
    ),
    (
        "vis_sense",
        ["Movement", "Movimiento", "Mouvement", "Movimento"],
    ),
    (
        "vis_tone",
        ["Equaliser", "Ecualizador", "Égaliseur", "Equalizador"],
    ),
    (
        "vis_0",
        ["Automatic", "Automático", "Automatique", "Automático"],
    ),
    (
        "vis_right",
        [
            "Left to right",
            "De izquierda a derecha",
            "De gauche à droite",
            "Da esquerda à direita",
        ],
    ),
    (
        "vis_left",
        [
            "Right to left",
            "De derecha a izquierda",
            "De droite à gauche",
            "Da direita à esquerda",
        ],
    ),
    (
        "vis_center",
        [
            "From the centre",
            "Del centro a los lados",
            "Du centre aux côtés",
            "Do centro aos lados",
        ],
    ),
    (
        "vis_edges",
        [
            "Towards the centre",
            "De los lados al centro",
            "Des côtés au centre",
            "Dos lados ao centro",
        ],
    ),
    ("vis_look", ["Look", "Aspecto", "Aspect", "Aspecto"]),
    (
        "vis_color",
        ["In colour", "A color", "En couleur", "Em cores"],
    ),
    (
        "vis_blend",
        [
            "Blend with wallpaper",
            "Mezclar con el fondo",
            "Fondre dans l'image",
            "Misturar com o fundo",
        ],
    ),
    ("vis_none", ["No", "No", "Non", "Não"]),
    ("vis_soft", ["Soft", "Suave", "Léger", "Suave"]),
    ("vis_strong", ["Strong", "Fuerte", "Fort", "Forte"]),
    ("vis_neon", ["Neon", "Neón", "Néon", "Neon"]),
    ("vis_line", ["Line art", "Trazo", "Au trait", "Traço"]),
    ("vis_bottom", ["Bottom", "Abajo", "Bas", "Baixo"]),
    ("vis_middle", ["Middle", "El medio", "Milieu", "Meio"]),
    ("vis_top", ["Top", "Arriba", "Haut", "Topo"]),
    ("vis_low", ["Soft", "Suave", "Doux", "Suave"]),
    ("vis_normal", ["Normal", "Normal", "Normal", "Normal"]),
    ("vis_high", ["Strong", "Intenso", "Fort", "Intenso"]),
    (
        "vis_even",
        ["Balanced", "Equilibrado", "Équilibré", "Equilibrado"],
    ),
    ("vis_bass", ["Bass", "Graves", "Graves", "Graves"]),
    ("vis_voice", ["Voice", "Voz", "Voix", "Voz"]),
    ("vis_treble", ["Treble", "Agudos", "Aigus", "Agudos"]),
    ("fluid", ["Fluid", "Fluido", "Fluide", "Fluido"]),
    ("pulse", ["Pulse", "Pulso", "Pulsation", "Pulso"]),
    (
        "visualizer",
        ["Visualizer", "Visualizador", "Visualiseur", "Visualizador"],
    ),
    ("seconds", ["Seconds", "Segundos", "Secondes", "Segundos"]),
    ("title", ["Title", "Título", "Titre", "Título"]),
    ("artist", ["Artist", "Artista", "Artiste", "Artista"]),
    (
        "progress",
        [
            "Progress bar",
            "Barra de progreso",
            "Barre de progression",
            "Barra de progresso",
        ],
    ),
    ("time", ["Time", "Tiempo", "Durée", "Tempo"]),
    (
        "controls",
        ["Controls", "Controles", "Commandes", "Controles"],
    ),
    ("lyrics", ["Lyrics", "Letra", "Paroles", "Letra"]),
    ("primary", ["Primary", "Primario", "Primaire", "Primária"]),
    (
        "secondary",
        ["Secondary", "Secundario", "Secondaire", "Secundária"],
    ),
    (
        "tertiary",
        ["Tertiary", "Terciario", "Tertiaire", "Terciária"],
    ),
    ("glass", ["Glass", "Vidrio", "Verre", "Vidro"]),
    ("frosted", ["Frosted", "Escarchado", "Givré", "Gelado"]),
    ("dark", ["Dark", "Oscuro", "Sombre", "Escuro"]),
    ("background", ["Background", "Fondo", "Fond", "Fundo"]),
    ("solid", ["Solid", "Sólido", "Plein", "Sólido"]),
    ("none", ["None", "Ninguno", "Aucun", "Nenhum"]),
    ("menu_style", ["Style", "Estilo", "Style", "Estilo"]),
    ("menu_show", ["Show", "Mostrar", "Afficher", "Mostrar"]),
    ("menu_color", ["Colour", "Color", "Couleur", "Cor"]),
    (
        "menu_background",
        ["Background", "Fondo", "Arrière-plan", "Fundo"],
    ),
    (
        "menu_tilt",
        [
            "3D tilt",
            "Inclinación 3D",
            "Inclinaison 3D",
            "Inclinação 3D",
        ],
    ),
    ("tilt_none", ["Flat", "Plano", "Plat", "Plano"]),
    (
        "tilt_left",
        [
            "Left side closer",
            "Lado izquierdo cerca",
            "Côté gauche proche",
            "Lado esquerdo perto",
        ],
    ),
    (
        "tilt_left_strong",
        [
            "Left side closer (strong)",
            "Lado izquierdo cerca (fuerte)",
            "Côté gauche proche (fort)",
            "Lado esquerdo perto (forte)",
        ],
    ),
    (
        "tilt_right",
        [
            "Right side closer",
            "Lado derecho cerca",
            "Côté droit proche",
            "Lado direito perto",
        ],
    ),
    (
        "tilt_right_strong",
        [
            "Right side closer (strong)",
            "Lado derecho cerca (fuerte)",
            "Côté droit proche (fort)",
            "Lado direito perto (forte)",
        ],
    ),
    (
        "add_widget",
        [
            "Add widget",
            "Añadir widget",
            "Ajouter un widget",
            "Adicionar widget",
        ],
    ),
    ("open", ["Open", "Abrir", "Ouvrir", "Abrir"]),
    (
        "reveal",
        [
            "Show in folder",
            "Mostrar en la carpeta",
            "Afficher dans le dossier",
            "Mostrar na pasta",
        ],
    ),
    ("delete", ["Delete", "Eliminar", "Supprimer", "Excluir"]),
    (
        "refresh",
        ["Refresh", "Actualizar", "Actualiser", "Atualizar"],
    ),
    (
        "open_desktop_folder",
        [
            "Open Desktop folder",
            "Abrir la carpeta Escritorio",
            "Ouvrir le dossier Bureau",
            "Abrir a pasta Área de Trabalho",
        ],
    ),
    (
        "wallpapers",
        [
            "Change wallpaper",
            "Cambiar fondo de pantalla",
            "Changer le fond d'écran",
            "Mudar papel de parede",
        ],
    ),
    (
        "norbanner_settings",
        [
            "Norbanner settings",
            "Ajustes de Norbanner",
            "Paramètres de Norbanner",
            "Configurações do Norbanner",
        ],
    ),
    (
        "widgets_overlap",
        [
            "Let widgets overlap",
            "Permitir superponer widgets",
            "Superposer les widgets",
            "Permitir sobrepor widgets",
        ],
    ),
    (
        "widget_front",
        [
            "Bring to front",
            "Traer al frente",
            "Mettre au premier plan",
            "Trazer para a frente",
        ],
    ),
    (
        "widget_back",
        [
            "Send to back",
            "Enviar atrás",
            "Mettre en arrière-plan",
            "Enviar para trás",
        ],
    ),
    (
        "show_icons",
        [
            "Show desktop icons",
            "Mostrar iconos del escritorio",
            "Afficher les icônes du bureau",
            "Mostrar ícones da área de trabalho",
        ],
    ),
    (
        "lyrics_searching",
        [
            "Searching for synced lyrics…",
            "Buscando letra sincronizada…",
            "Recherche de paroles synchronisées…",
            "Procurando letras sincronizadas…",
        ],
    ),
    (
        "nothing_lyrics",
        [
            "No lyrics for this song",
            "Esta canción no tiene letra",
            "Pas de paroles pour ce titre",
            "Sem letra para esta música",
        ],
    ),
    (
        "lyrics_source",
        [
            "Lyrics source",
            "Servidor de la letra",
            "Source des paroles",
            "Fonte da letra",
        ],
    ),
    (
        "lyrics_auto",
        [
            "Automatic ({})",
            "Automática ({})",
            "Automatique ({})",
            "Automática ({})",
        ],
    ),
    (
        "lyrics_by_word",
        [
            "{} · word by word",
            "{} · palabra por palabra",
            "{} · mot à mot",
            "{} · palavra por palavra",
        ],
    ),
    (
        "lyrics_by_line",
        [
            "{} · line by line",
            "{} · línea por línea",
            "{} · ligne par ligne",
            "{} · linha por linha",
        ],
    ),
    (
        "lyrics_servers",
        [
            "Servers to search",
            "Servidores donde buscar",
            "Serveurs où chercher",
            "Servidores onde procurar",
        ],
    ),
    (
        "lyrics_all",
        [
            "All at once (automatic)",
            "Todos a la vez (automático)",
            "Tous à la fois (automatique)",
            "Todos ao mesmo tempo (automático)",
        ],
    ),
    (
        "lyrics_again",
        [
            "Look it up again",
            "Buscar otra vez",
            "Chercher à nouveau",
            "Procurar de novo",
        ],
    ),
    (
        "dashboard_empty",
        [
            "No widgets are shown. Turn some on in Settings > Dashboard.",
            "No se muestran widgets. Activa algunos en Ajustes > Panel.",
            "Aucun widget n'est affiché. Activez-en dans Paramètres > Tableau de bord.",
            "Nenhum widget é exibido. Ative alguns em Configurações > Painel.",
        ],
    ),
    (
        "bongo",
        ["Bongo cat", "Gato bongo", "Chat bongo", "Gato bongo"],
    ),
    (
        "power_confirm_cancel",
        ["Cancel", "Cancelar", "Annuler", "Cancelar"],
    ),
    (
        "power_confirm_shutdown_title",
        [
            "Shut down the computer?",
            "¿Apagar el equipo?",
            "Éteindre l'ordinateur ?",
            "Desligar o computador?",
        ],
    ),
    (
        "power_confirm_shutdown_body",
        [
            "All apps will close and the computer will turn off.",
            "Se cerrarán todas las aplicaciones y el equipo se apagará.",
            "Toutes les applications seront fermées et l'ordinateur s'éteindra.",
            "Todos os aplicativos serão fechados e o computador será desligado.",
        ],
    ),
    (
        "power_confirm_restart_title",
        [
            "Restart the computer?",
            "¿Reiniciar el equipo?",
            "Redémarrer l'ordinateur ?",
            "Reiniciar o computador?",
        ],
    ),
    (
        "power_confirm_restart_body",
        [
            "All apps will close and the computer will restart.",
            "Se cerrarán todas las aplicaciones y el equipo se reiniciará.",
            "Toutes les applications seront fermées et l'ordinateur redémarrera.",
            "Todos os aplicativos serão fechados e o computador será reiniciado.",
        ],
    ),
];

#[cfg(test)]
mod word_tests {
    use super::*;

    /// A key with no row is drawn as the key itself.
    /// Russian and Uzbek have every word, with the same `{}` to fill in.
    #[test]
    fn russian_and_uzbek_have_every_word() {
        for (key, words) in WORDS {
            let holes = words[0].matches("{}").count();
            for lang in [4, 5] {
                let found = crate::strings_more::WORDS.iter().any(|(k, _)| k == key);
                assert!(found, "no translation for {key}");
                assert_eq!(word_in(key, lang).matches("{}").count(), holes, "{key}");
            }
        }
    }

    #[test]
    fn every_word_the_shell_asks_for_is_in_the_table() {
        fn visit(folder: &std::path::Path, missing: &mut Vec<String>) {
            let Ok(entries) = std::fs::read_dir(folder) else {
                return;
            };
            for path in entries.flatten().map(|e| e.path()) {
                if path.is_dir() {
                    visit(&path, missing);
                    continue;
                }
                let Ok(source) = std::fs::read_to_string(&path) else {
                    continue;
                };
                for rest in source.split("word(\"").skip(1) {
                    if let Some((key, _)) = rest.split_once("\")")
                        && !WORDS.iter().any(|(k, _)| *k == key)
                    {
                        missing.push(key.to_string());
                    }
                }
            }
        }
        let mut missing = Vec::new();
        visit(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut missing,
        );
        assert!(missing.is_empty(), "{missing:?}");
    }
}

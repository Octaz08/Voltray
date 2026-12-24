//! The online setup in Windows' language, English when it isn't in langs.rs.
//! Texts go through `tr` or `trf`; the English is the key, as in the app.

use crate::langs::LANGS;
#[cfg(not(test))]
use std::sync::atomic::{AtomicUsize, Ordering};

type Table = &'static [(&'static str, &'static str)];

/// The texts of each language, in the order of `LANGS`. English is in the code.
const TABLES: [Table; LANGS.len()] = [&[], FR, DE, ES, PT_BR, PL, ZH_HANS];

#[cfg(not(test))]
static NOW: AtomicUsize = AtomicUsize::new(0);

// Tests run side by side on threads: each keeps its own language.
#[cfg(test)]
thread_local! {
    static NOW: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Speak the language at `i` in `LANGS`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn set(i: usize) {
    #[cfg(not(test))]
    NOW.store(i, Ordering::Relaxed);
    #[cfg(test)]
    NOW.with(|n| n.set(i));
}

fn now() -> usize {
    #[cfg(not(test))]
    return NOW.load(Ordering::Relaxed);
    #[cfg(test)]
    return NOW.with(|n| n.get());
}

pub fn tr(en: &'static str) -> &'static str {
    find(TABLES[now()], en)
}

fn find(t: Table, en: &'static str) -> &'static str {
    t.iter().find(|(k, _)| *k == en).map_or(en, |(_, v)| v)
}

/// A text with one value in it, where the `{}` is.
pub fn trf(en: &'static str, value: &str) -> String {
    tr(en).replace("{}", value)
}

const FR: Table = &[
    ("Voltray setup", "Installation de Voltray"),
    ("Close", "Fermer"),
    ("Try again", "Réessayer"),
    ("Cancel", "Annuler"),
    ("Install", "Installer"),
    ("Install again", "Réinstaller"),
    ("Open Voltray", "Ouvrir Voltray"),
    ("Install Voltray", "Installer Voltray"),
    ("Battery Tray is now Voltray", "Battery Tray devient Voltray"),
    (
        "Battery levels for your wireless gear, on the taskbar. This gets the latest version from GitHub and installs it for you only, with no admin rights.",
        "La batterie de vos appareils sans fil, dans la barre des tâches. Télécharge la dernière version sur GitHub et l'installe pour vous seul, sans droits d'administrateur.",
    ),
    (
        "Same app, new name. This puts the latest version in its place, straight from GitHub, and keeps your settings and battery history.",
        "Même appli, nouveau nom. La dernière version prend sa place, directement depuis GitHub, et garde vos réglages et votre historique de batterie.",
    ),
    (
        "GitHub is only contacted when you click Install.\nNothing about you is sent.",
        "GitHub n'est contacté que si vous installez.\nRien sur vous n'est envoyé.",
    ),
    ("Installing Voltray {}", "Installation de Voltray {}"),
    ("Installing Voltray", "Installation de Voltray"),
    ("Looking for the latest version on GitHub…", "Recherche de la dernière version sur GitHub…"),
    ("Downloading from GitHub: {}", "Téléchargement depuis GitHub\u{a0}: {}"),
    ("{0} of {1} MB", "{0} sur {1} Mo"),
    (".", ","), // 0.6 and 0,6
    ("Checking the file against GitHub's fingerprint…", "Vérification du fichier avec l'empreinte de GitHub…"),
    ("Putting it in place…", "Mise en place…"),
    (
        "The file is checked against GitHub's fingerprint\nbefore it runs.",
        "Le fichier est comparé à l'empreinte de GitHub\navant d'être lancé.",
    ),
    ("Voltray {} is ready", "Voltray {} est prêt"),
    (
        "Its icons appear on the taskbar, one per device. It's in the Start menu, and you can uninstall it from Settings › Apps.",
        "Ses icônes s'affichent dans la barre des tâches, une par appareil. Il est dans le menu Démarrer, et se désinstalle dans Paramètres › Applications.",
    ),
    ("You're up to date", "Vous êtes à jour"),
    ("Voltray {}, the latest version, is already installed.", "Voltray {}, la dernière version, est déjà installé."),
    ("Can't reach GitHub", "GitHub ne répond pas"),
    (
        "Check your internet connection, then try again. Nothing was changed on your PC.",
        "Vérifiez votre connexion internet, puis réessayez. Rien n'a changé sur votre PC.",
    ),
    ("GitHub asked to wait", "GitHub demande de patienter"),
    (
        "Too many people are asking right now. Try again in a few minutes. Nothing was changed on your PC.",
        "Trop de demandes en ce moment. Réessayez dans quelques minutes. Rien n'a changé sur votre PC.",
    ),
    ("No setup to install", "Rien à installer"),
    (
        "GitHub's latest release has no setup that can be checked, so nothing was downloaded. Try again later.",
        "La dernière version sur GitHub n'a pas d'installeur vérifiable, donc rien n'a été téléchargé. Réessayez plus tard.",
    ),
    ("The download didn't match", "Le fichier ne correspond pas"),
    (
        "It wasn't the file GitHub listed, so it wasn't run. Nothing was changed on your PC.",
        "Ce n'était pas le fichier annoncé par GitHub, donc il n'a pas été lancé. Rien n'a changé sur votre PC.",
    ),
    ("Couldn't save the download", "Téléchargement non enregistré"),
    (
        "Check that your PC has some free space, then try again. Nothing was changed.",
        "Vérifiez qu'il reste de la place sur votre PC, puis réessayez. Rien n'a changé.",
    ),
    ("The install didn't finish", "Installation inachevée"),
    (
        "Voltray may still be running. Quit it from its icon's menu, then try again.",
        "Voltray est peut-être encore ouvert. Quittez-le depuis le menu de son icône, puis réessayez.",
    ),
    ("Start with Windows", "Démarrer avec Windows"),
    ("Download", "Télécharger"),
    ("Check the file", "Vérifier le fichier"),
];

const DE: Table = &[
    ("Voltray setup", "Voltray-Setup"),
    ("Close", "Schließen"),
    ("Try again", "Erneut versuchen"),
    ("Cancel", "Abbrechen"),
    ("Install", "Installieren"),
    ("Install again", "Neu installieren"),
    ("Open Voltray", "Voltray öffnen"),
    ("Install Voltray", "Voltray installieren"),
    ("Battery Tray is now Voltray", "Battery Tray heißt jetzt Voltray"),
    ("Battery levels for your wireless gear, on the taskbar. This gets the latest version from GitHub and installs it for you only, with no admin rights.", "Die Akkustände deiner kabellosen Geräte in der Taskleiste. Lädt die neueste Version von GitHub und installiert sie nur für dich, ohne Administratorrechte."),
    ("Same app, new name. This puts the latest version in its place, straight from GitHub, and keeps your settings and battery history.", "Gleiche App, neuer Name. Die neueste Version kommt direkt von GitHub an ihre Stelle und behält deine Einstellungen und deinen Akkuverlauf."),
    ("GitHub is only contacted when you click Install.\nNothing about you is sent.", "GitHub-Kontakt erst beim Installieren.\nÜber dich wird nichts gesendet."),
    ("Installing Voltray {}", "Voltray {} wird installiert"),
    ("Installing Voltray", "Voltray wird installiert"),
    ("Looking for the latest version on GitHub…", "Die neueste Version wird auf GitHub gesucht…"),
    ("Downloading from GitHub: {}", "Download von GitHub: {}"),
    ("{0} of {1} MB", "{0} von {1} MB"),
    (".", ","),
    ("Checking the file against GitHub's fingerprint…", "Die Datei wird mit dem Fingerabdruck von GitHub verglichen…"),
    ("Putting it in place…", "Wird eingerichtet…"),
    ("The file is checked against GitHub's fingerprint\nbefore it runs.", "Die Datei wird vor dem Start mit dem\nFingerabdruck von GitHub verglichen."),
    ("Voltray {} is ready", "Voltray {} ist bereit"),
    ("Its icons appear on the taskbar, one per device. It's in the Start menu, and you can uninstall it from Settings › Apps.", "Seine Symbole erscheinen in der Taskleiste, eines pro Gerät. Du findest es im Startmenü und kannst es unter Einstellungen › Apps deinstallieren."),
    ("You're up to date", "Alles auf dem neuesten Stand"),
    ("Voltray {}, the latest version, is already installed.", "Voltray {}, die neueste Version, ist bereits installiert."),
    ("Can't reach GitHub", "GitHub ist nicht erreichbar"),
    ("Check your internet connection, then try again. Nothing was changed on your PC.", "Prüfe deine Internetverbindung und versuche es erneut. An deinem PC wurde nichts geändert."),
    ("GitHub asked to wait", "GitHub bittet um etwas Geduld"),
    ("Too many people are asking right now. Try again in a few minutes. Nothing was changed on your PC.", "Gerade gibt es zu viele Anfragen. Versuche es in ein paar Minuten erneut. An deinem PC wurde nichts geändert."),
    ("No setup to install", "Kein Setup verfügbar"),
    ("GitHub's latest release has no setup that can be checked, so nothing was downloaded. Try again later.", "Die neueste Version auf GitHub hat kein Setup, das sich prüfen lässt. Es wurde nichts heruntergeladen. Versuche es später erneut."),
    ("The download didn't match", "Der Download passt nicht"),
    ("It wasn't the file GitHub listed, so it wasn't run. Nothing was changed on your PC.", "Es war nicht die Datei, die GitHub angibt, daher wurde sie nicht gestartet. An deinem PC wurde nichts geändert."),
    ("Couldn't save the download", "Download nicht gespeichert"),
    ("Check that your PC has some free space, then try again. Nothing was changed.", "Prüfe, ob auf deinem PC noch Platz frei ist, und versuche es erneut. Es wurde nichts geändert."),
    ("The install didn't finish", "Installation nicht beendet"),
    ("Voltray may still be running. Quit it from its icon's menu, then try again.", "Vielleicht läuft Voltray noch. Beende es über das Menü seines Symbols und versuche es erneut."),
    ("Start with Windows", "Mit Windows starten"),
    ("Download", "Herunterladen"),
    ("Check the file", "Datei prüfen"),
];

const ES: Table = &[
    ("Voltray setup", "Instalación de Voltray"),
    ("Close", "Cerrar"),
    ("Try again", "Reintentar"),
    ("Cancel", "Cancelar"),
    ("Install", "Instalar"),
    ("Install again", "Reinstalar"),
    ("Open Voltray", "Abrir Voltray"),
    ("Install Voltray", "Instalar Voltray"),
    ("Battery Tray is now Voltray", "Battery Tray ahora es Voltray"),
    ("Battery levels for your wireless gear, on the taskbar. This gets the latest version from GitHub and installs it for you only, with no admin rights.", "La batería de tus dispositivos inalámbricos, en la barra de tareas. Descarga la última versión de GitHub y la instala solo para ti, sin permisos de administrador."),
    ("Same app, new name. This puts the latest version in its place, straight from GitHub, and keeps your settings and battery history.", "La misma aplicación, con otro nombre. La última versión ocupa su lugar, directamente desde GitHub, y conserva tu configuración y tu historial de batería."),
    ("GitHub is only contacted when you click Install.\nNothing about you is sent.", "Solo se contacta con GitHub si instalas.\nNo se envía nada sobre ti."),
    ("Installing Voltray {}", "Instalando Voltray {}"),
    ("Installing Voltray", "Instalando Voltray"),
    ("Looking for the latest version on GitHub…", "Buscando la última versión en GitHub…"),
    ("Downloading from GitHub: {}", "Descargando de GitHub: {}"),
    ("{0} of {1} MB", "{0} de {1} MB"),
    (".", ","),
    ("Checking the file against GitHub's fingerprint…", "Comprobando el archivo con la huella de GitHub…"),
    ("Putting it in place…", "Colocándolo en su sitio…"),
    ("The file is checked against GitHub's fingerprint\nbefore it runs.", "El archivo se comprueba con la huella\nde GitHub antes de ejecutarse."),
    ("Voltray {} is ready", "Voltray {} está listo"),
    ("Its icons appear on the taskbar, one per device. It's in the Start menu, and you can uninstall it from Settings › Apps.", "Sus iconos aparecen en la barra de tareas, uno por dispositivo. Está en el menú Inicio y se desinstala en Configuración › Aplicaciones."),
    ("You're up to date", "Ya tienes la última versión"),
    ("Voltray {}, the latest version, is already installed.", "Voltray {}, la última versión, ya está instalado."),
    ("Can't reach GitHub", "GitHub no responde"),
    ("Check your internet connection, then try again. Nothing was changed on your PC.", "Comprueba tu conexión a internet y vuelve a intentarlo. No ha cambiado nada en tu PC."),
    ("GitHub asked to wait", "GitHub pide esperar"),
    ("Too many people are asking right now. Try again in a few minutes. Nothing was changed on your PC.", "Hay demasiadas solicitudes ahora mismo. Vuelve a intentarlo en unos minutos. No ha cambiado nada en tu PC."),
    ("No setup to install", "Nada que instalar"),
    ("GitHub's latest release has no setup that can be checked, so nothing was downloaded. Try again later.", "La última versión en GitHub no tiene un instalador que se pueda comprobar, así que no se ha descargado nada. Vuelve a intentarlo más tarde."),
    ("The download didn't match", "La descarga no coincide"),
    ("It wasn't the file GitHub listed, so it wasn't run. Nothing was changed on your PC.", "No era el archivo que indica GitHub, así que no se ha ejecutado. No ha cambiado nada en tu PC."),
    ("Couldn't save the download", "Descarga no guardada"),
    ("Check that your PC has some free space, then try again. Nothing was changed.", "Comprueba que quede espacio libre en tu PC y vuelve a intentarlo. No ha cambiado nada."),
    ("The install didn't finish", "Instalación sin terminar"),
    ("Voltray may still be running. Quit it from its icon's menu, then try again.", "Puede que Voltray siga abierto. Ciérralo desde el menú de su icono y vuelve a intentarlo."),
    ("Start with Windows", "Iniciar con Windows"),
    ("Download", "Descargar"),
    ("Check the file", "Comprobar el archivo"),
];

const PT_BR: Table = &[
    ("Voltray setup", "Instalação do Voltray"),
    ("Close", "Fechar"),
    ("Try again", "Tentar de novo"),
    ("Cancel", "Cancelar"),
    ("Install", "Instalar"),
    ("Install again", "Reinstalar"),
    ("Open Voltray", "Abrir o Voltray"),
    ("Install Voltray", "Instalar o Voltray"),
    ("Battery Tray is now Voltray", "O Battery Tray agora é Voltray"),
    ("Battery levels for your wireless gear, on the taskbar. This gets the latest version from GitHub and installs it for you only, with no admin rights.", "A bateria dos seus dispositivos sem fio, na barra de tarefas. Baixa a versão mais recente do GitHub e instala só para você, sem direitos de administrador."),
    ("Same app, new name. This puts the latest version in its place, straight from GitHub, and keeps your settings and battery history.", "Mesmo aplicativo, novo nome. A versão mais recente entra no lugar dele, direto do GitHub, e mantém suas configurações e seu histórico de bateria."),
    ("GitHub is only contacted when you click Install.\nNothing about you is sent.", "GitHub só é contatado ao instalar.\nNada sobre você é enviado."),
    ("Installing Voltray {}", "Instalando o Voltray {}"),
    ("Installing Voltray", "Instalando o Voltray"),
    ("Looking for the latest version on GitHub…", "Procurando a versão mais recente no GitHub…"),
    ("Downloading from GitHub: {}", "Baixando do GitHub: {}"),
    ("{0} of {1} MB", "{0} de {1} MB"),
    (".", ","),
    ("Checking the file against GitHub's fingerprint…", "Comparando o arquivo com a impressão digital do GitHub…"),
    ("Putting it in place…", "Colocando no lugar…"),
    ("The file is checked against GitHub's fingerprint\nbefore it runs.", "O arquivo é comparado com a impressão\ndigital do GitHub antes de ser executado."),
    ("Voltray {} is ready", "O Voltray {} está pronto"),
    ("Its icons appear on the taskbar, one per device. It's in the Start menu, and you can uninstall it from Settings › Apps.", "Os ícones aparecem na barra de tarefas, um por dispositivo. Ele está no menu Iniciar e pode ser desinstalado em Configurações › Aplicativos."),
    ("You're up to date", "Você está em dia"),
    ("Voltray {}, the latest version, is already installed.", "O Voltray {}, a versão mais recente, já está instalado."),
    ("Can't reach GitHub", "O GitHub não responde"),
    ("Check your internet connection, then try again. Nothing was changed on your PC.", "Verifique sua conexão com a internet e tente de novo. Nada mudou no seu PC."),
    ("GitHub asked to wait", "O GitHub pediu para esperar"),
    ("Too many people are asking right now. Try again in a few minutes. Nothing was changed on your PC.", "Há pedidos demais neste momento. Tente de novo em alguns minutos. Nada mudou no seu PC."),
    ("No setup to install", "Nada para instalar"),
    ("GitHub's latest release has no setup that can be checked, so nothing was downloaded. Try again later.", "A versão mais recente no GitHub não tem um instalador que possa ser verificado, então nada foi baixado. Tente de novo mais tarde."),
    ("The download didn't match", "O download não confere"),
    ("It wasn't the file GitHub listed, so it wasn't run. Nothing was changed on your PC.", "Não era o arquivo indicado pelo GitHub, então ele não foi executado. Nada mudou no seu PC."),
    ("Couldn't save the download", "Download não salvo"),
    ("Check that your PC has some free space, then try again. Nothing was changed.", "Verifique se há espaço livre no seu PC e tente de novo. Nada mudou."),
    ("The install didn't finish", "Instalação não concluída"),
    ("Voltray may still be running. Quit it from its icon's menu, then try again.", "Talvez o Voltray ainda esteja aberto. Saia dele pelo menu do ícone e tente de novo."),
    ("Start with Windows", "Iniciar com o Windows"),
    ("Download", "Baixar"),
    ("Check the file", "Verificar o arquivo"),
];

const PL: Table = &[
    ("Voltray setup", "Instalator Voltray"),
    ("Close", "Zamknij"),
    ("Try again", "Spróbuj ponownie"),
    ("Cancel", "Anuluj"),
    ("Install", "Zainstaluj"),
    ("Install again", "Zainstaluj ponownie"),
    ("Open Voltray", "Otwórz Voltray"),
    ("Install Voltray", "Zainstaluj Voltray"),
    ("Battery Tray is now Voltray", "Battery Tray to teraz Voltray"),
    ("Battery levels for your wireless gear, on the taskbar. This gets the latest version from GitHub and installs it for you only, with no admin rights.", "Poziom baterii urządzeń bezprzewodowych na pasku zadań. Pobiera najnowszą wersję z GitHuba i instaluje ją tylko dla Ciebie, bez uprawnień administratora."),
    ("Same app, new name. This puts the latest version in its place, straight from GitHub, and keeps your settings and battery history.", "Ta sama aplikacja, nowa nazwa. Najnowsza wersja, prosto z GitHuba, zajmie jej miejsce i zachowa Twoje ustawienia oraz historię baterii."),
    ("GitHub is only contacted when you click Install.\nNothing about you is sent.", "Połączenie z GitHubem po kliknięciu.\nNic o Tobie nie jest wysyłane."),
    ("Installing Voltray {}", "Instalowanie Voltray {}"),
    ("Installing Voltray", "Instalowanie Voltray"),
    ("Looking for the latest version on GitHub…", "Szukam najnowszej wersji na GitHubie…"),
    ("Downloading from GitHub: {}", "Pobieranie z GitHuba: {}"),
    ("{0} of {1} MB", "{0} z {1} MB"),
    (".", ","),
    ("Checking the file against GitHub's fingerprint…", "Sprawdzam plik z sumą kontrolną z GitHuba…"),
    ("Putting it in place…", "Umieszczam na miejscu…"),
    ("The file is checked against GitHub's fingerprint\nbefore it runs.", "Plik jest porównywany z sumą kontrolną\nz GitHuba przed uruchomieniem."),
    ("Voltray {} is ready", "Voltray {} jest gotowy"),
    ("Its icons appear on the taskbar, one per device. It's in the Start menu, and you can uninstall it from Settings › Apps.", "Ikony pojawią się na pasku zadań, po jednej na urządzenie. Znajdziesz go w menu Start, a odinstalujesz w Ustawienia › Aplikacje."),
    ("You're up to date", "Masz najnowszą wersję"),
    ("Voltray {}, the latest version, is already installed.", "Voltray {}, najnowsza wersja, jest już zainstalowany."),
    ("Can't reach GitHub", "Brak połączenia z GitHubem"),
    ("Check your internet connection, then try again. Nothing was changed on your PC.", "Sprawdź połączenie z internetem i spróbuj ponownie. Na komputerze nic się nie zmieniło."),
    ("GitHub asked to wait", "GitHub prosi o chwilę cierpliwości"),
    ("Too many people are asking right now. Try again in a few minutes. Nothing was changed on your PC.", "Zbyt wiele żądań w tej chwili. Spróbuj ponownie za kilka minut. Na komputerze nic się nie zmieniło."),
    ("No setup to install", "Brak instalatora"),
    ("GitHub's latest release has no setup that can be checked, so nothing was downloaded. Try again later.", "Najnowsza wersja na GitHubie nie ma instalatora, który można sprawdzić, więc nic nie pobrano. Spróbuj ponownie później."),
    ("The download didn't match", "Pobrany plik się nie zgadza"),
    ("It wasn't the file GitHub listed, so it wasn't run. Nothing was changed on your PC.", "To nie był plik podany przez GitHuba, więc nie został uruchomiony. Na komputerze nic się nie zmieniło."),
    ("Couldn't save the download", "Nie zapisano pobranego pliku"),
    ("Check that your PC has some free space, then try again. Nothing was changed.", "Sprawdź, czy na komputerze jest wolne miejsce, i spróbuj ponownie. Nic się nie zmieniło."),
    ("The install didn't finish", "Instalacja nieukończona"),
    ("Voltray may still be running. Quit it from its icon's menu, then try again.", "Voltray może nadal działać. Zamknij go z menu jego ikony i spróbuj ponownie."),
    ("Start with Windows", "Uruchamiaj z Windows"),
    ("Download", "Pobierz"),
    ("Check the file", "Sprawdź plik"),
];

const ZH_HANS: Table = &[
    ("Voltray setup", "Voltray 安装程序"),
    ("Close", "关闭"),
    ("Try again", "重试"),
    ("Cancel", "取消"),
    ("Install", "安装"),
    ("Install again", "重新安装"),
    ("Open Voltray", "打开 Voltray"),
    ("Install Voltray", "安装 Voltray"),
    ("Battery Tray is now Voltray", "Battery Tray 现已更名为 Voltray"),
    ("Battery levels for your wireless gear, on the taskbar. This gets the latest version from GitHub and installs it for you only, with no admin rights.", "在任务栏上显示无线设备的电量。从 GitHub 获取最新版本，仅为你安装，无需管理员权限。"),
    ("Same app, new name. This puts the latest version in its place, straight from GitHub, and keeps your settings and battery history.", "同一款应用，全新名称。将直接从 GitHub 获取最新版本进行替换，并保留你的设置和电量历史。"),
    ("GitHub is only contacted when you click Install.\nNothing about you is sent.", "仅在你点击“安装”后才会连接 GitHub。\n不会发送任何关于你的信息。"),
    ("Installing Voltray {}", "正在安装 Voltray {}"),
    ("Installing Voltray", "正在安装 Voltray"),
    ("Looking for the latest version on GitHub…", "正在 GitHub 上查找最新版本…"),
    ("Downloading from GitHub: {}", "正在从 GitHub 下载：{}"),
    ("{0} of {1} MB", "{0} / {1} MB"),
    (".", "."),
    ("Checking the file against GitHub's fingerprint…", "正在根据 GitHub 的指纹核对文件…"),
    ("Putting it in place…", "正在安装到位…"),
    ("The file is checked against GitHub's fingerprint\nbefore it runs.", "文件在运行前会与\nGitHub 的指纹进行核对。"),
    ("Voltray {} is ready", "Voltray {} 已就绪"),
    ("Its icons appear on the taskbar, one per device. It's in the Start menu, and you can uninstall it from Settings › Apps.", "它的图标会显示在任务栏上，每个设备一个。你可以在“开始”菜单中找到它，也可以在“设置”›“应用”中将其卸载。"),
    ("You're up to date", "已是最新版本"),
    ("Voltray {}, the latest version, is already installed.", "最新版本 Voltray {} 已安装。"),
    ("Can't reach GitHub", "无法连接 GitHub"),
    ("Check your internet connection, then try again. Nothing was changed on your PC.", "请检查网络连接，然后重试。你的电脑未作任何更改。"),
    ("GitHub asked to wait", "GitHub 要求稍候"),
    ("Too many people are asking right now. Try again in a few minutes. Nothing was changed on your PC.", "当前请求过多。请几分钟后重试。你的电脑未作任何更改。"),
    ("No setup to install", "没有可安装的程序"),
    ("GitHub's latest release has no setup that can be checked, so nothing was downloaded. Try again later.", "GitHub 上的最新版本没有可供核对的安装程序，因此未下载任何内容。请稍后重试。"),
    ("The download didn't match", "下载的文件不符"),
    ("It wasn't the file GitHub listed, so it wasn't run. Nothing was changed on your PC.", "它不是 GitHub 列出的文件，因此未运行。你的电脑未作任何更改。"),
    ("Couldn't save the download", "无法保存下载的文件"),
    ("Check that your PC has some free space, then try again. Nothing was changed.", "请检查电脑是否有可用空间，然后重试。未作任何更改。"),
    ("The install didn't finish", "安装未完成"),
    ("Voltray may still be running. Quit it from its icon's menu, then try again.", "Voltray 可能仍在运行。请通过其图标菜单退出，然后重试。"),
    ("Start with Windows", "随 Windows 启动"),
    ("Download", "下载"),
    ("Check the file", "核对文件"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn read(path: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
    }

    /// The first string of every `tr(…)` and `trf(…)`.
    fn used() -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for file in ["src/screen.rs", "src/win.rs"] {
            let src = read(file);
            let src = src.split("#[cfg(test)]\nmod tests").next().unwrap();
            for (at, _) in src.match_indices("tr") {
                let rest = &src[at..];
                if at > 0 && src.as_bytes()[at - 1].is_ascii_alphanumeric() {
                    continue;
                }
                let Some(args) = ["trf(", "tr("].iter().find_map(|f| rest.strip_prefix(f)) else { continue };
                if let Some(s) = args.trim_start().strip_prefix('"') {
                    out.insert(s[..s.find('"').unwrap()].replace("\\n", "\n"));
                }
            }
        }
        out
    }

    #[test]
    fn every_language_has_every_text() {
        let used = used();
        assert!(used.len() > 30, "{}", used.len());
        for (l, t) in LANGS.iter().zip(TABLES).skip(1) {
            let there: BTreeSet<String> = t.iter().map(|(k, _)| k.to_string()).collect();
            assert_eq!(there.len(), t.len(), "{}: a text is there twice", l.code);
            assert!(used.is_subset(&there), "{} misses {:?}", l.code, used.difference(&there));
            assert!(there.is_subset(&used), "{} has texts nobody uses: {:?}", l.code, there.difference(&used));
            for (k, v) in t {
                assert_eq!(k.matches('{').count(), v.matches('{').count(), "{}: {v}", l.code);
            }
        }
    }

    /// `LangString NAME ${LANG_X} "text"` lines of installer/lang/<code>.nsh.
    fn nsh(code: &str) -> BTreeMap<String, String> {
        read(&format!("../installer/lang/{code}.nsh"))
            .lines()
            .filter_map(|l| l.strip_prefix("LangString "))
            .map(|l| {
                let mut w = l.splitn(3, ' ');
                (w.next().unwrap().to_string(), w.nth(1).unwrap().to_string())
            })
            .collect()
    }

    /// The other setup speaks the same languages, with every text.
    #[test]
    fn the_installer_speaks_them_too() {
        let script = read("../installer/voltray.nsi");
        let en = nsh("en");
        assert!(en.len() > 10);
        for l in &LANGS {
            assert!(script.contains(&format!("lang\\{}.nsh", l.code)), "voltray.nsi doesn't include {}", l.code);
            let t = nsh(l.code);
            assert!(t.keys().eq(en.keys()), "{}: not the same texts as English", l.code);
            for (k, v) in &t {
                assert!(v.starts_with('"') && v.ends_with('"') && v.len() > 2, "{}: {k}", l.code);
                assert!(script.contains(&format!("$({k})")), "{k} isn't used");
                assert_eq!(en[k].matches("${").count(), v.matches("${").count(), "{}: {k}", l.code);
            }
        }
    }
}

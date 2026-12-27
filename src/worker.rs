//! Tâche de fond : cherche, connecte et ajoute, une chose à la fois.
use crate::{
    feeds::{self, AUTO_STORES, Game, Store},
    vault::{self, Key},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, mpsc},
    time::{Duration, Instant},
};

pub const SCAN_EVERY: Duration = Duration::from_secs(6 * 3600);

pub enum Cmd {
    Scan,
    Login(Store),
    Logout(Store),
    /// Ajout ; `true` pour ouvrir la fenêtre et laisser la personne terminer.
    Claim(Game, bool),
    /// Télécharge la dernière version depuis GitHub, remplace l'exe et relance.
    Update,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub auto: bool,
    /// boutique -> pseudo
    pub accounts: BTreeMap<String, String>,
    /// clé du jeu -> titre
    pub owned: BTreeMap<String, String>,
    /// boutique -> cookies en JSON
    pub sessions: BTreeMap<String, String>,
    /// Plateformes masquées de la liste (leur identifiant).
    pub hidden: BTreeSet<String>,
    /// Cacher les jeux déjà dans la bibliothèque.
    pub hide_owned: bool,
    /// Index du thème choisi (0 = original).
    pub theme: usize,
}

impl Default for Saved {
    fn default() -> Self {
        // L'ajout automatique est désactivé tant que la personne n'a pas coché la case elle-même.
        Saved {
            auto: false,
            accounts: BTreeMap::new(),
            owned: BTreeMap::new(),
            sessions: BTreeMap::new(),
            hidden: BTreeSet::new(),
            hide_owned: false,
            theme: 0,
        }
    }
}

impl Saved {
    /// Un jeu s'affiche si sa plateforme n'est pas masquée et, l'option cochée, s'il n'est pas déjà possédé.
    pub fn shows(&self, g: &Game) -> bool {
        !self.hidden.contains(g.store.id()) && !(self.hide_owned && self.owned.contains_key(&g.key()))
    }
}

#[derive(Default)]
pub struct Model {
    pub games: Vec<Game>,
    pub saved: Saved,
    /// Absente tant qu'aucun coffre n'est ouvert : rien n'est alors enregistré.
    pub key: Option<Key>,
    /// Fichier du coffre ouvert, où enregistrer.
    pub vault: Option<PathBuf>,
    /// clé du jeu -> pourquoi il n'est pas encore ajouté
    pub notes: BTreeMap<String, String>,
    pub busy: String,
    pub last_scan: Option<Instant>,
    pub errors: Vec<String>,
    /// Mode essai : ni compte, ni ajout, ni coffre.
    pub dry: bool,
    /// Résultat de la recherche de mise à jour (la version disponible, s'il y en a une) ; None tant qu'elle n'a pas répondu.
    pub update: Option<Result<Option<String>, String>>,
}

impl Model {
    pub fn save(&mut self) {
        let (Some(key), Some(file)) = (&self.key, &self.vault) else { return };
        let tmp = file.with_extension("tmp");
        let result = std::fs::create_dir_all(data_dir())
            .and_then(|_| std::fs::write(&tmp, key.seal(serde_json::to_vec(&self.saved).unwrap())))
            .and_then(|_| std::fs::rename(&tmp, file));
        if let Err(e) = result {
            self.errors.push(format!("Enregistrement impossible dans le dossier de l'appli : {e}"));
        }
    }
}

/// Les coffres vivent dans AppData\Local, à côté de leurs secrets (mais dans un sous-dossier :
/// le secret anti-copie reste hors de « data »). Plus portable, mais toujours au même endroit.
pub fn data_dir() -> PathBuf {
    keys_dir().join("data")
}

/// Bascule unique : avant, « data » était à côté de l'exe. On le déplace vers AppData la première
/// fois, pour ne pas perdre les coffres déjà créés ; sinon on crée un « data » neuf.
/// shortcut: le déplacement échoue entre deux disques différents (on reconnecte alors les comptes).
pub fn migrate_data() {
    let new = data_dir();
    if new.exists() {
        return;
    }
    if let Some(parent) = new.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let old = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("data")));
    let moved = old.filter(|o| o.exists() && *o != new).is_some_and(|o| std::fs::rename(&o, &new).is_ok());
    if !moved {
        let _ = std::fs::create_dir_all(&new);
    }
}

/// Hors du dossier « data » exprès : ce qui s'y trouve ne part pas avec une copie.
/// Nom historique gardé tel quel : le renommer rendrait les coffres déjà créés illisibles.
pub fn keys_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("toujours défini par Windows")).join("Jeux gratuits")
}

/// Avant le tout premier coffre : efface les sessions en clair de la première version et les vieux essais ratés.
pub fn remove_leftovers() -> Result<(), String> {
    let files = ["etat.json", vault::OLD_TRIES].map(|f| data_dir().join(f));
    let folders = AUTO_STORES.map(|s| data_dir().join(s.id()));
    folders
        .iter()
        .filter(|d| d.exists())
        .try_for_each(std::fs::remove_dir_all)
        .and_then(|_| files.iter().filter(|f| f.exists()).try_for_each(std::fs::remove_file))
        .map_err(|e| format!("Anciennes sessions non effacées, fermez les fenêtres de boutique et réessayez : {e}"))
}

#[derive(Clone)]
pub struct Shared(Arc<Mutex<Model>>, eframe::egui::Context);

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Model> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn edit(&self, change: impl FnOnce(&mut Model)) {
        change(&mut self.lock());
        self.1.request_repaint();
    }
}

pub fn start(ctx: eframe::egui::Context, dry: bool, scan_now: bool, version: &'static str) -> (Shared, mpsc::Sender<Cmd>) {
    let shared = Shared(Arc::new(Mutex::new(Model { dry, ..Default::default() })), ctx);
    let (tx, rx) = mpsc::channel();
    // Un scan unique des mises à jour au démarrage, dans son coin : ni bloquant, ni en mode essai.
    if !dry {
        let s = shared.clone();
        std::thread::spawn(move || {
            let found = feeds::update_available(version);
            s.edit(|m| m.update = Some(found));
        });
    }
    let s = shared.clone();
    std::thread::spawn(move || {
        let mut next = Instant::now() + if scan_now { Duration::ZERO } else { SCAN_EVERY };
        loop {
            let cmd = match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(cmd) => cmd,
                Err(mpsc::RecvTimeoutError::Timeout) => Cmd::Scan,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            };
            match cmd {
                Cmd::Scan => {
                    scan(&s);
                    next = Instant::now() + SCAN_EVERY;
                    claim_all(&s);
                }
                Cmd::Login(store) => {
                    login(&s, store);
                    claim_all(&s);
                }
                Cmd::Logout(store) => logout(&s, store),
                Cmd::Claim(game, visible) => claim(&s, &game, visible),
                Cmd::Update => update(&s),
            }
            s.edit(|m| m.busy.clear());
        }
    });
    (shared, tx)
}

fn scan(s: &Shared) {
    s.edit(|m| {
        m.busy = "Recherche des jeux offerts…".into();
        m.errors.clear();
    });
    let sources: [(&str, fn() -> Result<Vec<Game>, String>); 3] =
        [("Epic Games", feeds::epic), ("Steam", feeds::steam), ("GamerPower (autres boutiques)", feeds::gamerpower)];
    // Les trois sources en même temps : l'attente devient celle de la plus lente, pas leur somme.
    let results = std::thread::scope(|scope| {
        let handles = sources.map(|(name, source)| (name, scope.spawn(source)));
        handles.map(|(name, h)| (name, h.join().unwrap_or_else(|_| Err("panne interne".into()))))
    });
    let mut found: Vec<Game> = Vec::new();
    for (name, result) in results {
        match result {
            Ok(games) => feeds::merge(&mut found, games),
            Err(e) => s.edit(|m| m.errors.push(format!("{name} ne répond pas : {e}"))),
        }
    }
    found.sort_by_key(|g| g.store as u8);
    s.edit(|m| {
        // Tout est en panne : on garde la liste précédente.
        if m.errors.len() < sources.len() {
            m.games = found;
        }
        m.last_scan = Some(Instant::now());
    });
}

/// Lance la fenêtre de boutique ; rend son résultat (vide si elle a été fermée) et sa session.
fn browser(s: &Shared, store: Store, action: &[&str]) -> (String, Option<String>) {
    let child = std::env::current_exe().and_then(|exe| {
        Command::new(exe).args(["--store", store.id()]).args(action).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()
    });
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return (format!("fail:fenêtre impossible à ouvrir ({e})"), None),
    };
    let session = s.lock().saved.sessions.get(store.id()).cloned().unwrap_or_default();
    // En cas d'échec, la fenêtre s'ouvre sans session et le signale d'elle-même.
    let _ = child.stdin.take().unwrap().write_all(session.as_bytes());
    let (mut last, mut session) = (String::new(), None);
    for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        if let Some(json) = line.strip_prefix("session:") {
            session = Some(json.to_owned());
        } else {
            last = line;
        }
    }
    let _ = child.wait();
    (last, session)
}

fn login(s: &Shared, store: Store) {
    s.edit(|m| m.busy = format!("Connectez-vous dans la fenêtre {}…", store.name()));
    let (result, session) = browser(s, store, &["--login"]);
    s.edit(|m| match result.strip_prefix("ok:").zip(session) {
        Some((name, session)) => {
            m.saved.sessions.insert(store.id().into(), session);
            m.saved.accounts.insert(store.id().into(), name.trim().chars().take(40).collect());
            m.notes.clear();
            m.errors.clear();
            m.save();
        }
        None => {
            let why = result.strip_prefix("fail:").unwrap_or("fenêtre fermée avant la fin");
            m.errors = vec![format!("Connexion à {} non terminée : {why}.", store.name())];
        }
    });
}

fn logout(s: &Shared, store: Store) {
    s.edit(|m| {
        m.saved.accounts.remove(store.id());
        m.saved.sessions.remove(store.id());
        m.saved.owned.retain(|k, _| !k.starts_with(&format!("{}:", store.id())));
        m.save();
    });
}

fn claim_all(s: &Shared) {
    let games = s.lock().games.clone();
    for game in games.iter().filter(|g| g.direct()) {
        let wanted = {
            let m = s.lock();
            m.saved.auto && m.saved.accounts.contains_key(game.store.id()) && !m.saved.owned.contains_key(&game.key())
        };
        if wanted {
            claim(s, game, false);
        }
    }
}

fn claim(s: &Shared, game: &Game, visible: bool) {
    if s.lock().dry {
        return;
    }
    s.edit(|m| m.busy = format!("Ajout de « {} » sur {}…", game.title, game.store.name()));
    let (result, session) = browser(s, game.store, &[if visible { "--finish" } else { "--claim" }, &game.url]);
    s.edit(|m| {
        if let Some(session) = session {
            m.saved.sessions.insert(game.store.id().into(), session);
        }
        m.notes.remove(&game.key());
        match result.as_str() {
            "ok" | "owned" => {
                m.saved.owned.insert(game.key(), game.title.clone());
            }
            "login" => {
                m.saved.accounts.remove(game.store.id());
                m.saved.sessions.remove(game.store.id());
                m.errors = vec![format!("La session {} a expiré : reconnectez-vous.", game.store.name())];
            }
            other => {
                let why = other.strip_prefix("fail:").unwrap_or("captcha ou âge à confirmer");
                m.notes.insert(game.key(), why.to_owned());
            }
        }
        m.save();
    });
}

/// Adresse et empreinte (« sha256:… ») du premier fichier .exe de la release GitHub.
fn exe_asset(release: &serde_json::Value) -> Option<(String, String)> {
    let asset = release["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"].as_str().is_some_and(|n| n.to_lowercase().ends_with(".exe")))?;
    Some((asset["browser_download_url"].as_str()?.to_owned(), asset["digest"].as_str()?.to_owned()))
}

/// Un fichier tronqué ou abîmé ne doit jamais remplacer l'appli.
fn matches_digest(bytes: &[u8], digest: &str) -> bool {
    let hash = ring::digest::digest(&ring::digest::SHA256, bytes);
    let hex: String = hash.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    digest.strip_prefix("sha256:").is_some_and(|d| d.eq_ignore_ascii_case(&hex))
}

/// Met le nouvel exe (déjà téléchargé dans `tmp`) à la place de `exe`, en gardant l'ancien en « .old ».
/// Sous Windows, un exe en cours peut être renommé mais pas écrasé : on décale donc puis on restaure en cas d'échec.
fn install(exe: &Path, tmp: &Path) -> std::io::Result<()> {
    let old = exe.with_extension("exe.old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old)?;
    std::fs::rename(tmp, exe).inspect_err(|_| {
        let _ = std::fs::rename(&old, exe);
    })
}

/// Nettoie l'ancien exe laissé par une mise à jour précédente (appelé au démarrage).
pub fn clear_old_exe() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("exe.old"));
    }
}

fn update(s: &Shared) {
    s.edit(|m| m.busy = "Mise à jour en cours…".into());
    let done = (|| -> Result<PathBuf, String> {
        let release = feeds::get("https://api.github.com/repos/TikGaming/potato-claimer/releases/latest")
            .map_err(|_| "dernière version introuvable sur GitHub".to_string())?;
        let (url, digest) = exe_asset(&release).ok_or("aucun fichier .exe dans la dernière version")?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let tmp = exe.with_extension("new");
        feeds::download_to(&url, &tmp)?;
        if !matches_digest(&std::fs::read(&tmp).map_err(|e| e.to_string())?, &digest) {
            let _ = std::fs::remove_file(&tmp);
            return Err("fichier téléchargé incomplet ou modifié".into());
        }
        install(&exe, &tmp).map_err(|e| format!("remplacement du fichier impossible : {e}"))?;
        Ok(exe)
    })();
    match done {
        // Nouvel exe en place : on le lance et on quitte pour qu'il prenne le relais.
        Ok(exe) => {
            let _ = Command::new(&exe).spawn();
            std::process::exit(0);
        }
        Err(e) => s.edit(|m| {
            m.errors.push(format!("Mise à jour échouée : {e}."));
            m.busy.clear();
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game(store: Store, title: &str) -> Game {
        Game { store, shop: String::new(), title: title.into(), url: String::new(), worth: String::new(), until: String::new(), image: String::new() }
    }
    #[test]
    fn settings_hide_platform_and_owned_games() {
        let (epic, steam) = (game(Store::Epic, "A"), game(Store::Steam, "B"));
        let mut s = Saved::default();
        assert!(s.shows(&epic) && s.shows(&steam));
        s.hidden.insert(Store::Steam.id().into());
        assert!(s.shows(&epic) && !s.shows(&steam), "plateforme masquée");
        s.hide_owned = true;
        s.owned.insert(epic.key(), epic.title.clone());
        assert!(!s.shows(&epic), "jeu déjà possédé masqué");
    }

    #[test]
    fn update_picks_the_exe_asset() {
        let r = serde_json::json!({"assets": [
            {"name": "notes.txt", "browser_download_url": "u1"},
            {"name": "App.EXE", "browser_download_url": "u2", "digest": "sha256:aa"},
        ]});
        assert_eq!(exe_asset(&r), Some(("u2".into(), "sha256:aa".into())));
        assert_eq!(exe_asset(&serde_json::json!({"assets": []})), None);
    }

    #[test]
    fn digest_rejects_damaged_or_unverified_files() {
        let abc = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(matches_digest(b"abc", abc));
        assert!(!matches_digest(b"ab", abc) && !matches_digest(b"abc", ""));
    }

    #[test]
    fn install_swaps_exe_and_keeps_backup() {
        let dir = std::env::temp_dir().join(format!("pfgc-upd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, tmp) = (dir.join("app.exe"), dir.join("app.new"));
        std::fs::write(&exe, b"ancien").unwrap();
        std::fs::write(&tmp, b"nouveau").unwrap();
        install(&exe, &tmp).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"nouveau");
        assert_eq!(std::fs::read(exe.with_extension("exe.old")).unwrap(), b"ancien");
        assert!(!tmp.exists(), "le fichier temporaire a été déplacé");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#![windows_subsystem = "windows"]
mod browser;
mod feeds;
mod vault;
mod video;
mod worker;

use eframe::egui::{self, Color32, RichText};
use feeds::{AUTO_STORES, Game, Store};
use serde_json::json;
use std::{path::PathBuf, sync::mpsc::Sender, time::Instant};
use worker::{Cmd, Shared};

#[derive(Clone, Copy)]
struct Palette {
    bg: Color32, panel: Color32, card: Color32, line: Color32, text: Color32,
    dim: Color32, accent: Color32, warn: Color32, cta: Color32, btn: Color32, btn_hi: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Thèmes. Le premier est l'original ; les autres ne changent que les couleurs.
/// `cta` est le bouton principal (son texte prend la couleur `bg`, donc toujours contrastée).
const THEMES: &[(&str, Palette)] = &[
    ("Patate (sombre)", Palette { bg: rgb(21, 22, 25), panel: rgb(26, 27, 31), card: rgb(33, 35, 40), line: rgb(48, 50, 56), text: rgb(228, 230, 234), dim: rgb(146, 150, 158), accent: rgb(132, 190, 160), warn: rgb(222, 176, 112), cta: rgb(234, 236, 239), btn: rgb(44, 46, 52), btn_hi: rgb(55, 58, 65) }),
    ("Clair", Palette { bg: rgb(245, 246, 248), panel: rgb(237, 239, 242), card: rgb(255, 255, 255), line: rgb(214, 217, 222), text: rgb(28, 30, 34), dim: rgb(104, 110, 120), accent: rgb(44, 130, 92), warn: rgb(150, 104, 24), cta: rgb(38, 40, 46), btn: rgb(232, 234, 238), btn_hi: rgb(222, 225, 230) }),
    ("Océan", Palette { bg: rgb(16, 22, 31), panel: rgb(21, 29, 41), card: rgb(27, 37, 51), line: rgb(44, 58, 76), text: rgb(221, 231, 240), dim: rgb(134, 150, 168), accent: rgb(92, 170, 212), warn: rgb(222, 176, 112), cta: rgb(224, 235, 244), btn: rgb(34, 46, 62), btn_hi: rgb(44, 58, 78) }),
    ("Ambre", Palette { bg: rgb(27, 23, 19), panel: rgb(34, 29, 23), card: rgb(42, 36, 29), line: rgb(60, 52, 42), text: rgb(236, 227, 214), dim: rgb(170, 156, 138), accent: rgb(214, 160, 88), warn: rgb(224, 150, 86), cta: rgb(238, 229, 216), btn: rgb(52, 45, 36), btn_hi: rgb(64, 55, 44) }),
];

thread_local! {
    static PALETTE: std::cell::Cell<Palette> = const { std::cell::Cell::new(THEMES[0].1) };
}

/// Couleurs du thème courant (lues à chaque dessin).
fn pal() -> Palette {
    PALETTE.with(|p| p.get())
}

/// Applique au style egui les couleurs dépendantes du thème (à rappeler quand le thème change).
fn apply_palette(ctx: &egui::Context, p: &Palette) {
    ctx.all_styles_mut(|s| {
        // Coches, sélection et bulles d'aide suivent aussi : sinon elles restent en mode sombre sur fond clair.
        s.visuals = if p.bg.r() > 127 { egui::Visuals::light() } else { egui::Visuals::dark() };
        s.visuals.panel_fill = p.bg;
        s.visuals.override_text_color = Some(p.text);
        s.visuals.hyperlink_color = p.text;
        s.visuals.widgets.inactive.weak_bg_fill = p.btn;
        s.visuals.widgets.inactive.bg_fill = p.btn;
        s.visuals.widgets.hovered.weak_bg_fill = p.btn_hi;
        let w = &mut s.visuals.widgets;
        for state in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            state.corner_radius = 4.into();
        }
        for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            state.bg_stroke = egui::Stroke::new(1.0, p.line);
        }
        s.visuals.text_edit_bg_color = Some(p.bg);
    });
}

enum Mode {
    Normal,
    Screenshot(PathBuf),
    SelfTest(PathBuf),
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Games,
    Settings,
}

const REPO_URL: &str = "https://github.com/TikGaming/potato-claimer";

/// Notes de version (version, date de création, notes), de la plus récente à la plus ancienne.
const CHANGELOG: &[(&str, &str, &[&str])] = &[
    ("1.6.2", "28/12/2026", &["Moins de mémoire utilisée : les images des jeux Epic sont téléchargées en petit format."]),
    ("1.6.1", "27/12/2026", &["Le numéro de version est affiché en haut, à côté du nom de l'application."]),
    ("1.6", "27/12/2026", &[
        "Mise à jour automatique : « Mettre à jour » télécharge la nouvelle version depuis GitHub, remplace l'application et la relance toute seule.",
        "Logo GitHub cliquable, en bas à gauche, vers le code source du projet.",
    ]),
    ("1.5", "27/12/2026", &["Quatre thèmes de couleurs au choix dans les Paramètres : Patate (sombre), Clair, Océan et Ambre."]),
    ("1.4", "27/12/2026", &[
        "Recherche de mises à jour au démarrage, avec un lien vers la dernière version sur GitHub.",
        "Si la vérification échoue, l'appli le dit au lieu d'annoncer que tout est à jour.",
    ]),
    ("1.3", "27/12/2026", &[
        "Nouvel onglet Paramètres.",
        "Activer ou masquer l'affichage de chaque plateforme.",
        "Option pour cacher les jeux déjà dans votre bibliothèque.",
        "Date de création affichée à côté de chaque version.",
    ]),
    ("1.2", "27/12/2026", &["Une miniature (image) s'affiche pour chaque jeu."]),
    ("1.1", "26/12/2026", &[
        "Adresses de boutique vérifiées plus strictement : une fausse adresse déguisée (avec ?, #, \\ ou un @) ne peut plus se faire passer pour Steam, GOG, itch.io, etc.",
        "L'ajout automatique est désormais éteint par défaut : il ne s'active que si vous cochez la case vous-même.",
        "Application compilée plus durcie : Control Flow Guard activé, DLL système chargées depuis Windows, et votre nom d'utilisateur n'apparaît plus dans les fichiers du programme.",
        "Message des 3 essais précisé : il protège contre quelqu'un qui tape des mots de passe ici, pas contre un logiciel malveillant déjà présent sur votre session Windows.",
    ]),
    ("1.0", "26/12/2026", &[
        "Plusieurs coffres nommés, chacun derrière son propre mot de passe.",
        "Interface sobre, en liste à plat.",
        "Protection : 3 mots de passe faux de suite effacent le coffre pour toujours.",
    ]),
];

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mode = match args[..] {
        ["--store", id, ref action @ ..] => {
            if let Some(store) = Store::from_id(id) {
                match action {
                    ["--claim", url] => browser::run(store, Some(url), true),
                    ["--finish", url] => browser::run(store, Some(url), false),
                    _ => browser::run(store, None, false),
                }
            }
            return Ok(());
        }
        ["--screenshot", file] => Mode::Screenshot(file.into()),
        ["--self-test", file] => Mode::SelfTest(file.into()),
        _ => Mode::Normal,
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("Potatoe Free Game Claimer  v{}", CHANGELOG[0].0))
        .with_inner_size([1040.0, 700.0])
        .with_min_inner_size([840.0, 480.0])
        .with_icon(potato_icon());
    if !matches!(mode, Mode::Normal) {
        viewport = viewport.with_active(false).with_window_level(egui::WindowLevel::AlwaysOnBottom);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("Potatoe Free Game Claimer", options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx, mode)))))
}

struct App {
    shared: Shared,
    tx: Sender<Cmd>,
    mode: Mode,
    frames: u32,
    start: Instant,
    scan_button: egui::Rect,
    /// Comptes et jeux réellement dessinés dans la dernière image, pour l'auto-test.
    drawn: (usize, usize),
    /// Coffres présents (fichier, nom), pour l'écran d'accueil.
    vaults: Vec<(PathBuf, String)>,
    /// Coffre dont on tape le mot de passe ; None = on montre la liste.
    chosen: Option<PathBuf>,
    /// Coffre en cours de renommage dans la liste ; le nouveau nom est dans `new_name`.
    renaming: Option<PathBuf>,
    /// Création en cours, avec le fichier visé (neuf, ou un étranger à remplacer).
    creating: Option<PathBuf>,
    new_name: String,
    passwords: [String; 2],
    gate_error: String,
    /// Le champ du mot de passe doit reprendre le curseur.
    focus: bool,
    /// Demande de changer de coffre, traitée hors du verrou du modèle.
    relock: bool,
    /// Le coffre vient d'être effacé : lancer la vidéo à la prochaine image.
    erased: bool,
    video: Option<video::Video>,
    hovered: bool,
    clicked: bool,
    tab: Tab,
    /// Dernier thème appliqué au style egui, pour ne le refaire qu'au changement.
    applied_theme: usize,
}

impl App {
    fn new(ctx: &egui::Context, mode: Mode) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        ctx.set_fonts(fonts());
        ctx.all_styles_mut(|s| {
            // Tailles et espacements seulement ; le reste vient de apply_palette.
            s.spacing.item_spacing = egui::vec2(8.0, 9.0);
            s.spacing.button_padding = egui::vec2(13.0, 7.0);
            for font in s.text_styles.values_mut() {
                font.size *= 1.12;
            }
        });
        apply_palette(ctx, &THEMES[0].1);
        egui_extras::install_image_loaders(ctx);
        let normal = matches!(mode, Mode::Normal);
        if normal {
            worker::clear_old_exe();
            worker::migrate_data();
        }
        let (shared, tx) = worker::start(ctx.clone(), !normal, matches!(mode, Mode::Screenshot(_)), CHANGELOG[0].0);
        App {
            vaults: if normal { vault::list(&worker::data_dir()) } else { Vec::new() },
            chosen: None,
            renaming: None,
            creating: None,
            new_name: String::new(),
            passwords: Default::default(),
            gate_error: String::new(),
            focus: true,
            relock: false,
            erased: false,
            video: None,
            shared,
            tx,
            mode,
            frames: 0,
            start: Instant::now(),
            scan_button: egui::Rect::NOTHING,
            drawn: (0, 0),
            hovered: false,
            clicked: false,
            tab: Tab::Games,
            applied_theme: 0,
        }
    }

    fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    /// Écran d'accueil tant qu'aucun coffre n'est ouvert : liste, ouverture ou création.
    fn gate(&mut self, ui: &mut egui::Ui) {
        let (data, keys) = (worker::data_dir(), worker::keys_dir());
        // Aucun coffre encore : on va droit à la création.
        if self.vaults.is_empty() && self.chosen.is_none() && self.creating.is_none() {
            self.creating = Some(vault::new_file(&data));
            self.focus = true;
        }
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.12);
            card().inner_margin(28).show(ui, |ui| {
                ui.set_width(430.0);
                if let Some(file) = self.creating.clone() {
                    self.create_form(ui, &file, &keys);
                } else if let Some(file) = self.chosen.clone() {
                    self.open_form(ui, &file, &keys);
                } else {
                    self.chooser(ui, &data);
                }
            });
        });
    }

    fn chooser(&mut self, ui: &mut egui::Ui, data: &std::path::Path) {
        ui.label(bold("Vos coffres").size(26.0));
        ui.label(RichText::new("Chaque coffre garde ses propres comptes connectés, derrière son mot de passe.").color(pal().dim));
        if !self.gate_error.is_empty() {
            ui.label(RichText::new(&self.gate_error).color(pal().warn));
        }
        ui.add_space(12.0);
        // Copie : on peut alors modifier `self` (nom, renommage) dans la boucle.
        let vaults = self.vaults.clone();
        let mut open = None;
        let mut start = None;
        let (mut commit, mut cancel) = (false, false);
        for (file, name) in &vaults {
            let editing = self.renaming.as_deref() == Some(file.as_path());
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if editing {
                        let field = egui::TextEdit::singleline(&mut self.new_name).hint_text("Nouveau nom").desired_width(230.0);
                        let field = ui.add(field.margin(egui::Margin::same(8)));
                        if std::mem::take(&mut self.focus) {
                            field.request_focus();
                        }
                        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.add(primary("OK")).clicked() || enter {
                            commit = true;
                        }
                        if ui.button("Annuler").clicked() {
                            cancel = true;
                        }
                    } else {
                        ui.label(bold(name));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Ouvrir").clicked() {
                                open = Some(file.clone());
                            }
                            if ui.button(RichText::new("Renommer").small()).clicked() {
                                start = Some((file.clone(), name.clone()));
                            }
                        });
                    }
                });
            });
        }
        if let Some((file, name)) = start {
            self.renaming = Some(file);
            (self.new_name, self.gate_error, self.focus) = (name, String::new(), true);
        }
        if cancel {
            self.renaming = None;
            self.gate_error.clear();
        }
        if commit && let Some(file) = self.renaming.take() {
            let name = self.new_name.trim().to_owned();
            if name.is_empty() {
                (self.gate_error, self.renaming, self.focus) = ("Donnez un nom au coffre.".into(), Some(file), true);
            } else if let Err(e) = vault::set_name(&file, &name) {
                (self.gate_error, self.renaming) = (e, Some(file));
            } else {
                self.rescan();
            }
        }
        ui.add_space(10.0);
        if ui.add(primary("+  Nouveau coffre").min_size(egui::vec2(430.0, 38.0))).clicked() {
            self.creating = Some(vault::new_file(data));
            self.new_name = String::new();
            self.passwords = Default::default();
            self.gate_error.clear();
            self.focus = true;
        }
        if let Some(file) = open {
            self.chosen = Some(file);
            self.passwords = Default::default();
            self.gate_error.clear();
            self.focus = true;
        }
    }

    fn open_form(&mut self, ui: &mut egui::Ui, file: &std::path::Path, keys: &std::path::Path) {
        let max = vault::MAX_TRIES;
        let name = vault::name(file);
        ui.horizontal(|ui| {
            if ui.button("‹ Retour").clicked() {
                self.back_to_list();
            }
            ui.label(bold(&name).size(24.0));
        });
        match vault::state(file, keys) {
            Ok(vault::State::Locked(left)) => {
                ui.label(RichText::new("Tapez le mot de passe de ce coffre.").color(pal().dim));
                ui.add_space(10.0);
                let field = egui::TextEdit::singleline(&mut self.passwords[0]).password(true).hint_text("Mot de passe").desired_width(f32::INFINITY);
                let field = ui.add(field.margin(egui::Margin::same(10)));
                if std::mem::take(&mut self.focus) {
                    field.request_focus();
                }
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.add(primary("Ouvrir").min_size(egui::vec2(430.0, 38.0))).clicked() || enter {
                    self.unlock_chosen(file, keys);
                    ui.ctx().request_repaint();
                }
                if !self.gate_error.is_empty() {
                    ui.label(RichText::new(&self.gate_error).color(pal().warn));
                }
                ui.add_space(6.0);
                ui.label(bold(format!("Essais restants : {left} sur {max}")).color(if left == max { pal().text } else { pal().warn }));
                ui.label(RichText::new(format!("Après {max} erreurs de suite, ce coffre et ses comptes connectés sont effacés pour toujours. Un mot de passe oublié ne se récupère pas. Cette limite protège contre quelqu'un qui tente des mots de passe ici, pas contre un logiciel malveillant déjà présent sur votre session Windows.")).color(pal().dim).small());
            }
            Ok(vault::State::Foreign) => {
                ui.label(RichText::new("Ce coffre ne s'ouvre pas ici : c'est une copie, ou il vient d'un autre PC ou d'une autre session Windows. Vous pouvez le remplacer par un coffre neuf, pour toujours.").color(pal().dim));
                ui.add_space(10.0);
                if ui.add(primary("Remplacer par un coffre neuf").min_size(egui::vec2(430.0, 38.0))).clicked() {
                    self.creating = Some(file.to_path_buf());
                    self.new_name = name;
                    self.passwords = Default::default();
                    self.gate_error.clear();
                    self.focus = true;
                }
            }
            // Effacé ou disparu entre-temps : retour à la liste.
            Ok(vault::State::New) => self.back_to_list(),
            Err(e) => {
                ui.label(RichText::new(e).color(pal().warn));
            }
        }
    }

    fn create_form(&mut self, ui: &mut egui::Ui, file: &std::path::Path, keys: &std::path::Path) {
        ui.horizontal(|ui| {
            // Pas de retour tant qu'aucun coffre n'existe encore.
            if !self.vaults.is_empty() && ui.button("‹ Retour").clicked() {
                self.back_to_list();
            }
            ui.label(bold("Nouveau coffre").size(24.0));
        });
        ui.label(RichText::new("Donnez-lui un nom et un mot de passe. Il chiffre ses comptes et son mot de passe sera demandé pour l'ouvrir.").color(pal().dim));
        ui.add_space(10.0);
        let nom = egui::TextEdit::singleline(&mut self.new_name).hint_text("Nom du coffre (ex. Perso)").desired_width(f32::INFINITY);
        let nom = ui.add(nom.margin(egui::Margin::same(10)));
        if std::mem::take(&mut self.focus) {
            nom.request_focus();
        }
        let mut enter = false;
        for (i, hint) in ["Mot de passe", "Le même, une seconde fois"].into_iter().enumerate() {
            let field = egui::TextEdit::singleline(&mut self.passwords[i]).password(true).hint_text(hint).desired_width(f32::INFINITY);
            let field = ui.add(field.margin(egui::Margin::same(10)));
            enter |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        }
        if ui.add(primary("Créer le coffre").min_size(egui::vec2(430.0, 38.0))).clicked() || enter {
            self.create_vault(file, keys);
            ui.ctx().request_repaint();
        }
        if !self.gate_error.is_empty() {
            ui.label(RichText::new(&self.gate_error).color(pal().warn));
        }
        ui.add_space(6.0);
        ui.label(RichText::new(format!("Après {} erreurs de mot de passe de suite, le coffre est effacé pour toujours.", vault::MAX_TRIES)).color(pal().dim).small());
    }

    fn unlock_chosen(&mut self, file: &std::path::Path, keys: &std::path::Path) {
        if self.passwords[0].is_empty() {
            return;
        }
        let before = vault::state(file, keys);
        let opened = vault::unlock(file, keys, &self.passwords[0])
            .and_then(|(key, plain)| Ok((key, serde_json::from_slice(&plain).map_err(|e| format!("Coffre illisible : {e}"))?)));
        // Champ vidé : appuyer deux fois sur Entrée ne coûte pas deux essais.
        self.passwords = Default::default();
        // La vidéo vient après l'effacement : la fermer ne sauve rien.
        self.erased = matches!(before, Ok(vault::State::Locked(_))) && matches!(vault::state(file, keys), Ok(vault::State::New));
        match opened {
            Ok((key, saved)) => {
                let mut m = self.shared.lock();
                (m.key, m.vault, m.saved) = (Some(key), Some(file.to_path_buf()), saved);
                drop(m);
                self.chosen = None;
                self.send(Cmd::Scan);
            }
            Err(e) => {
                (self.gate_error, self.focus) = (e, true);
                if self.erased {
                    self.back_to_list();
                }
            }
        }
    }

    fn create_vault(&mut self, file: &std::path::Path, keys: &std::path::Path) {
        let [password, again] = &self.passwords;
        let name = self.new_name.trim().to_owned();
        let first = self.vaults.is_empty();
        let made = if name.is_empty() {
            Err("Donnez un nom à ce coffre.".to_owned())
        } else if password.chars().count() < vault::MIN_PASSWORD {
            Err(format!("Il faut un mot de passe d'au moins {} caractères.", vault::MIN_PASSWORD))
        } else if password != again {
            Err("Les deux mots de passe sont différents.".to_owned())
        } else {
            // Nettoyage des restes de la toute première version, une seule fois.
            (if first { worker::remove_leftovers() } else { Ok(()) })
                .and_then(|_| vault::create(keys, password))
                .and_then(|key| vault::set_name(file, &name).map(|_| key))
        };
        self.passwords = Default::default();
        match made {
            Ok(key) => {
                let mut m = self.shared.lock();
                (m.key, m.vault, m.saved) = (Some(key), Some(file.to_path_buf()), worker::Saved::default());
                m.save();
                drop(m);
                self.creating = None;
                self.new_name.clear();
                self.send(Cmd::Scan);
            }
            Err(e) => (self.gate_error, self.focus) = (e, true),
        }
    }

    fn back_to_list(&mut self) {
        self.chosen = None;
        self.renaming = None;
        self.creating = None;
        self.gate_error.clear();
        self.passwords = Default::default();
        self.new_name.clear();
        self.focus = true;
        self.rescan();
    }

    fn rescan(&mut self) {
        self.vaults = vault::list(&worker::data_dir());
    }

    fn accounts(&mut self, ui: &mut egui::Ui) {
        let shared = self.shared.clone();
        let mut m = shared.lock();
        let idle = m.busy.is_empty();
        let vault_name = m.vault.as_deref().map(vault::name).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(bold("Mes comptes").size(20.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = egui::Button::new(RichText::new("Changer de coffre").color(pal().dim).small()).fill(pal().card);
                if ui.add_enabled(idle, button).on_hover_text("Verrouille et revient à la liste des coffres").clicked() {
                    self.relock = true;
                }
            });
        });
        if !vault_name.is_empty() {
            ui.label(RichText::new(format!("Coffre : {vault_name}")).color(pal().accent).small());
        }
        ui.add_space(4.0);
        card().show(ui, |ui| {
            for (i, store) in AUTO_STORES.into_iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                let account = m.saved.accounts.get(store.id());
                ui.horizontal(|ui| {
                    dot(ui, store);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (button, action) = match account {
                            Some(_) => (egui::Button::new(RichText::new("Déconnecter").color(pal().dim).small()).fill(pal().card), Cmd::Logout(store)),
                            None => (egui::Button::new("Connecter"), Cmd::Login(store)),
                        };
                        if ui.add_enabled(idle, button).clicked() {
                            self.send(action);
                        }
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(bold(store.name()));
                            let (status, color) = match account {
                                Some(name) => (format!("Connecté {name}"), pal().accent),
                                None => ("Non connecté".into(), pal().dim),
                            };
                            ui.add(egui::Label::new(RichText::new(status).color(color).small()).truncate());
                        });
                    });
                });
                self.drawn.0 += 1;
            }
        });
        ui.add_space(4.0);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if ui.checkbox(&mut m.saved.auto, bold("Ajouter automatiquement")).changed() {
                m.save();
            }
            ui.label(RichText::new("L'appli valide les ajouts gratuits à votre place : vous certifiez avoir plus de 18 ans et acceptez les contrats de licence des jeux.").color(pal().dim).small());
        });
        ui.add_space(4.0);
        egui::CollapsingHeader::new(RichText::new("Bon à savoir").color(pal().dim)).show_unindented(ui, |ui| {
            for help in [
                format!("Nouvelle recherche toutes les {} h tant que l'appli reste ouverte.", worker::SCAN_EVERY.as_secs() / 3600),
                "Le mot de passe d'une boutique se tape sur son site, l'appli ne le lit pas.".into(),
                format!("Vos sessions sont chiffrées dans le dossier « data », et une copie de ce dossier ne s'ouvre pas sur un autre PC. Après {} erreurs du mot de passe de l'appli, elles sont effacées pour toujours.", vault::MAX_TRIES),
            ] {
                ui.label(RichText::new(help).color(pal().dim).small());
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let logo = ui
                .add(
                    egui::Image::new(egui::include_image!("github.png"))
                        .fit_to_exact_size(egui::vec2(22.0, 22.0))
                        .tint(pal().dim)
                        .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Code source sur GitHub");
            if logo.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(REPO_URL));
            }
            self.update_status(ui, &m, true);
        });
    }

    /// Notification discrète de mise à jour. `compact` : version courte à côté du logo GitHub.
    fn update_status(&self, ui: &mut egui::Ui, m: &worker::Model, compact: bool) {
        match &m.update {
            Some(Ok(Some(v))) => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Mise à jour {v}")).color(pal().warn).small());
                    // Le clic vaut confirmation : télécharge et remplace l'exe, puis relance.
                    if ui.link(RichText::new("Mettre à jour").color(pal().accent).small()).clicked() {
                        self.send(Cmd::Update);
                    }
                });
            }
            // Au repos (pas de release plus récente), on ne montre rien à côté du logo.
            _ if compact => {}
            Some(Ok(None)) => {
                ui.label(RichText::new("Vous avez la dernière version.").color(pal().dim).small());
            }
            Some(Err(_)) => {
                ui.label(RichText::new("Vérification impossible pour le moment.").color(pal().warn).small());
            }
            None => {
                ui.label(RichText::new("Recherche de mises à jour…").color(pal().dim).small());
            }
        }
    }

    /// Barre d'onglets puis la page choisie.
    fn center(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (tab, label) in [(Tab::Games, "Jeux offerts"), (Tab::Settings, "Paramètres")] {
                if ui.selectable_label(self.tab == tab, bold(label).size(17.0)).clicked() {
                    self.tab = tab;
                }
            }
        });
        ui.separator();
        ui.add_space(4.0);
        match self.tab {
            Tab::Games => self.list(ui),
            Tab::Settings => self.settings(ui),
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        let shared = self.shared.clone();
        let mut m = shared.lock();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(bold("Thème").size(18.0));
            ui.add_space(6.0);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    for (i, (name, _)) in THEMES.iter().enumerate() {
                        if ui.selectable_label(m.saved.theme == i, bold(*name)).clicked() {
                            m.saved.theme = i;
                            m.save();
                        }
                    }
                });
            });
            ui.add_space(14.0);
            let stores = [Store::Epic, Store::Steam, Store::Gog, Store::Itch, Store::IndieGala, Store::Other];
            ui.label(bold("Plateformes affichées").size(18.0));
            ui.label(RichText::new("Décochez une plateforme pour masquer ses jeux de la liste.").color(pal().dim).small());
            ui.add_space(6.0);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (i, store) in stores.into_iter().enumerate() {
                    if i > 0 {
                        ui.separator();
                    }
                    let name = if store == Store::Other { "Autres boutiques" } else { store.name() };
                    let mut shown = !m.saved.hidden.contains(store.id());
                    ui.horizontal(|ui| {
                        dot(ui, store);
                        if ui.checkbox(&mut shown, bold(name)).changed() {
                            if shown {
                                m.saved.hidden.remove(store.id());
                            } else {
                                m.saved.hidden.insert(store.id().into());
                            }
                            m.save();
                        }
                    });
                }
            });
            ui.add_space(14.0);
            ui.label(bold("Bibliothèque").size(18.0));
            ui.add_space(6.0);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                if ui.checkbox(&mut m.saved.hide_owned, bold("Cacher les jeux déjà dans ma bibliothèque")).changed() {
                    m.save();
                }
                ui.label(RichText::new("Les jeux déjà ajoutés n'apparaissent plus dans la liste.").color(pal().dim).small());
            });
            ui.add_space(14.0);
            ui.label(bold("Mises à jour").size(18.0));
            ui.add_space(6.0);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.update_status(ui, &m, false);
            });
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(bold("Notes de version").size(18.0));
                ui.label(RichText::new(format!("version {}", CHANGELOG[0].0)).color(pal().accent).small());
            });
            ui.add_space(6.0);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (i, (ver, date, notes)) in CHANGELOG.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(8.0);
                        ui.separator();
                    }
                    ui.horizontal(|ui| {
                        ui.label(bold(format!("Version {ver}")));
                        ui.label(RichText::new(*date).color(pal().dim).small());
                    });
                    for note in *notes {
                        ui.label(RichText::new(format!("•  {note}")).color(pal().dim).small());
                    }
                }
            });
        });
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        let shared = self.shared.clone();
        let m = shared.lock();
        let idle = m.busy.is_empty();
        ui.horizontal(|ui| {
            ui.label(bold("Jeux offerts en ce moment").size(26.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.add_enabled(idle, primary("Rechercher maintenant"));
                self.scan_button = r.rect;
                self.hovered |= r.hovered();
                if r.clicked() {
                    self.clicked = true;
                    self.send(Cmd::Scan);
                }
            });
        });
        ui.horizontal(|ui| {
            if !idle {
                ui.spinner();
                ui.label(&m.busy);
            } else if let Some(t) = m.last_scan {
                let owned = m.games.iter().filter(|g| m.saved.owned.contains_key(&g.key())).count();
                let ago = match t.elapsed().as_secs() / 60 {
                    0 => "à l'instant".to_owned(),
                    min @ 1..60 => format!("il y a {min} min"),
                    min => format!("il y a {} h", min / 60),
                };
                let sum = format!("{} jeux trouvés, {owned} dans vos bibliothèques. Dernière recherche {ago}.", m.games.len());
                ui.label(RichText::new(sum).color(pal().dim));
            }
        });
        for e in &m.errors {
            ui.label(RichText::new(e).color(pal().warn));
        }
        ui.add_space(4.0);
        // Filtre des Paramètres : plateformes masquées et, au choix, jeux déjà possédés.
        let visible: Vec<&Game> = m.games.iter().filter(|g| m.saved.shows(g)).collect();
        if visible.is_empty() && m.last_scan.is_some() && idle {
            let msg = if m.games.is_empty() { "Aucun jeu offert trouvé pour le moment." } else { "Tout est masqué par vos filtres (voir Paramètres)." };
            ui.label(msg);
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for games in visible.chunk_by(|a, b| a.store == b.store) {
                let store = games[0].store;
                let name = if store == Store::Other { "Autres boutiques, à récupérer en un clic" } else { store.name() };
                let title = bold(format!("{name}  ·  {}", games.len())).size(16.0).color(pal().dim);
                egui::CollapsingHeader::new(title).id_salt(store.id()).default_open(true).show_unindented(ui, |ui| {
                    for g in games {
                        self.row(ui, &m, g, idle);
                        self.drawn.1 += 1;
                    }
                });
                ui.add_space(6.0);
            }
            let credit = RichText::new("Autres boutiques qu'Epic et Steam : données GamerPower.com").color(pal().dim).small();
            ui.hyperlink_to(credit, "https://www.gamerpower.com");
        });
    }

    fn row(&self, ui: &mut egui::Ui, m: &worker::Model, g: &Game, idle: bool) {
        flat().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if !g.image.is_empty() {
                    ui.add(
                        egui::Image::from_uri(&g.image)
                            .fit_to_exact_size(egui::vec2(72.0, 40.0))
                            .corner_radius(4),
                    );
                    ui.add_space(4.0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !g.direct() {
                        if ui.button("Ouvrir la page").clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(&g.url));
                        }
                    } else if m.saved.owned.contains_key(&g.key()) {
                        ui.label(bold("Dans la bibliothèque").color(pal().accent));
                    } else if !m.saved.accounts.contains_key(g.store.id()) {
                        ui.label(RichText::new(format!("Connectez {}", g.store.name())).color(pal().dim));
                    } else {
                        let note = m.notes.get(&g.key());
                        let label = if note.is_some() { "Terminer" } else { "Ajouter" };
                        if ui.add_enabled(idle, egui::Button::new(label)).clicked() {
                            self.send(Cmd::Claim(g.clone(), note.is_some()));
                        }
                        if let Some(note) = note {
                            ui.label(RichText::new(note).color(pal().warn));
                        }
                    }
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        let title = egui::Label::new(bold(&g.title)).truncate().sense(egui::Sense::click());
                        let title = ui.add(title).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Voir la page du jeu");
                        if title.clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(&g.url));
                        }
                        let mut info = Vec::new();
                        if g.store == Store::Other {
                            info.push(g.shop.clone());
                        } else if !g.direct() {
                            let site = g.url.split('/').nth(2).unwrap_or_default();
                            info.push(format!("Clé à retirer sur {site}, pas d'ajout automatique"));
                        }
                        if g.worth.is_empty() {
                            info.push("Prix habituel inconnu".into());
                        } else {
                            info.push(format!("Au lieu de {}", g.worth));
                        }
                        if let [y, mo, d] = g.until.split('-').collect::<Vec<_>>()[..] {
                            info.push(format!("Jusqu'au {d}/{mo}/{y}"));
                        }
                        ui.add(egui::Label::new(RichText::new(info.join("  ·  ")).color(pal().dim).small()).truncate());
                    });
                });
            });
        });
        ui.separator();
    }

    fn checks(&mut self, ctx: &egui::Context) {
        let file = match &self.mode {
            Mode::Normal => return,
            Mode::Screenshot(f) | Mode::SelfTest(f) => f.clone(),
        };
        // Dessine même caché derrière d'autres fenêtres.
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint();
        let waited = self.start.elapsed().as_secs();
        let m = self.shared.lock();
        let scanned = m.last_scan.is_some() && m.busy.is_empty();
        if let Mode::Screenshot(_) = self.mode {
            if self.frames >= 120 && (scanned || waited >= 25) {
                drop(m);
                self.mode = Mode::Normal;
                ctx.request_screenshot(move |image| {
                    let saved = save_png(&file, &image);
                    std::process::exit(if saved.is_ok() { 0 } else { 1 });
                });
            }
        } else if self.frames > 60 && (scanned || waited >= 60) {
            let auto = m.games.iter().filter(|g| g.direct()).count();
            let (accounts, rows) = self.drawn;
            let report = json!({"version": 1, "steps": [
                {"step": "move", "passed": self.hovered, "detail": "le pointeur va jusqu'au bouton de recherche"},
                {"step": "act", "passed": self.clicked && scanned && !m.games.is_empty(),
                 "detail": format!("un clic lance la recherche : {} jeux offerts, dont {auto} ajoutables automatiquement ; erreurs : {:?}", m.games.len(), m.errors)},
                {"step": "hud", "passed": accounts == AUTO_STORES.len() && rows == m.games.len() && rows > 0,
                 "detail": format!("{accounts} comptes et {rows} jeux dessinés")},
            ]});
            let ok = std::fs::write(&file, report.to_string()).is_ok();
            std::process::exit(if ok { 0 } else { 1 });
        }
    }
}

impl eframe::App for App {
    /// Auto-test : une souris simulée vise puis clique le bouton de recherche.
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        if !matches!(self.mode, Mode::SelfTest(_)) || !self.scan_button.is_positive() {
            return;
        }
        let pos = self.scan_button.center();
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        match self.frames {
            10..=19 => input.events.push(egui::Event::PointerMoved(pos)),
            20 => input.events.push(press(true)),
            22 => input.events.push(press(false)),
            _ => {}
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.frames += 1;
        self.drawn = (0, 0);
        // Thème courant (0 par défaut, p.ex. sur l'écran de coffre) ; appliqué au style s'il a changé.
        let theme = self.shared.lock().saved.theme.min(THEMES.len() - 1);
        PALETTE.with(|p| p.set(THEMES[theme].1));
        if self.applied_theme != theme {
            apply_palette(ui.ctx(), &THEMES[theme].1);
            self.applied_theme = theme;
        }
        if std::mem::take(&mut self.relock) {
            let mut m = self.shared.lock();
            if m.busy.is_empty() {
                // Rien n'est perdu : tout est déjà chiffré sur le disque, on vide juste la mémoire.
                m.key = None;
                m.vault = None;
                m.saved = worker::Saved::default();
                m.games.clear();
                m.notes.clear();
                m.errors.clear();
                m.last_scan = None;
                drop(m);
                self.back_to_list();
            }
        }
        let locked = {
            let m = self.shared.lock();
            !m.dry && m.key.is_none()
        };
        if std::mem::take(&mut self.erased) {
            // Sans lecteur vidéo, on passe directement au message d'effacement.
            self.video = video::Video::play(frame, ui.ctx()).ok();
        }
        if self.video.as_ref().is_some_and(|v| v.playing(ui.ctx())) {
            // Pendant la vidéo, la croix et Alt+F4 sont ignorées (l'OS peut toujours forcer l'arrêt).
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            // Repeint en continu : le lecteur suit la taille de la fenêtre et la fermeture est vue tout de suite.
            ui.ctx().request_repaint();
            return;
        }
        self.video = None;
        if locked {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(pal().bg).inner_margin(18)).show(ui, |ui| self.gate(ui));
            return;
        }
        egui::Panel::left("comptes")
            .exact_size(280.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(pal().panel).inner_margin(14))
            .show(ui, |ui| egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.accounts(ui)));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal().bg).inner_margin(18))
            .show(ui, |ui| self.center(ui));
        self.checks(ui.ctx());
        // Tient « il y a N min » à jour.
        ui.ctx().request_repaint_after_secs(30.0);
    }
}

fn card() -> egui::Frame {
    egui::Frame::new().fill(pal().card).corner_radius(6).stroke(egui::Stroke::new(1.0, pal().line)).inner_margin(13)
}

/// Ligne de liste à plat : pas de boîte, juste de l'air ; un filet la sépare de la suivante.
fn flat() -> egui::Frame {
    egui::Frame::new().inner_margin(egui::Margin { left: 2, right: 2, top: 8, bottom: 8 })
}

fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(bold(label).color(pal().bg)).fill(pal().cta).stroke(egui::Stroke::NONE)
}

fn bold(text: impl Into<String>) -> RichText {
    RichText::new(text).family(egui::FontFamily::Name("gras".into()))
}

/// Polices de Windows si elles sont là, sinon celles de l'appli.
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let base = fonts.families[&egui::FontFamily::Proportional].clone();
    let folder = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
    for (family, file) in [(egui::FontFamily::Proportional, "segoeui.ttf"), (egui::FontFamily::Name("gras".into()), "seguisb.ttf")] {
        let mut names = base.clone();
        if let Ok(bytes) = std::fs::read(folder.join(file)) {
            fonts.font_data.insert(file.into(), egui::FontData::from_owned(bytes).into());
            names.insert(0, file.into());
        }
        fonts.families.insert(family, names);
    }
    fonts
}

/// Teintes de boutique adoucies : juste un repère, pas un arc-en-ciel.
fn color(store: Store) -> Color32 {
    match store {
        Store::Epic => Color32::from_rgb(206, 208, 214),
        Store::Steam => Color32::from_rgb(122, 158, 198),
        Store::Gog => Color32::from_rgb(166, 138, 198),
        Store::Itch => Color32::from_rgb(204, 122, 140),
        Store::IndieGala => Color32::from_rgb(200, 176, 120),
        Store::Other => Color32::from_rgb(198, 142, 128),
    }
}

fn dot(ui: &mut egui::Ui, store: Store) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color(store));
}

/// Icône de la fenêtre : une patate, dessinée pixel par pixel (clin d'œil au nom de l'appli).
fn potato_icon() -> egui::IconData {
    let (w, h) = (64usize, 64usize);
    let mut rgba = vec![0u8; w * h * 4];
    let (cx, cy) = (32.0, 34.0);
    // Yeux de la patate : quelques petits creux sombres.
    let eyes = [(-10.0, -6.0), (6.0, -10.0), (13.0, 3.0), (-3.0, 9.0), (-15.0, 7.0)];
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            // Ellipse un peu bosselée pour la forme irrégulière d'une patate.
            let wobble = 1.0 + 0.10 * (dy * 0.5).sin() + 0.06 * (dx * 0.4).cos();
            if (dx / (26.0 * wobble)).powi(2) + (dy / 20.0).powi(2) > 1.0 {
                continue;
            }
            let shade = 1.0 - 0.22 * (dy / 20.0); // plus clair en haut
            let mut c = [(196.0 * shade) as u8, (156.0 * shade) as u8, (112.0 * shade) as u8, 255];
            if eyes.iter().any(|(ex, ey)| (dx - ex).powi(2) + (dy - ey).powi(2) < 4.5) {
                c = [120, 84, 52, 255];
            }
            let i = (y * w + x) * 4;
            rgba[i..i + 4].copy_from_slice(&c);
        }
    }
    egui::IconData { rgba, width: w as u32, height: h as u32 }
}

#[cfg(test)]
mod tests {
    use super::{THEMES, potato_icon};

    #[test]
    fn themes_offer_distinct_choices() {
        assert!(THEMES.len() >= 2, "plusieurs thèmes");
        // Chaque thème a un fond différent du thème d'origine.
        assert!(THEMES[1..].iter().all(|(_, p)| p.bg != THEMES[0].1.bg));
    }

    #[test]
    fn icon_is_a_filled_potato_with_eyes() {
        let icon = potato_icon();
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        let body = icon.rgba.chunks(4).filter(|p| p[3] == 255).count();
        let eyes = icon.rgba.chunks(4).filter(|p| p[3] == 255 && p[0] == 120).count();
        // Un corps bien présent, et quelques creux sombres dedans.
        assert!((900..2600).contains(&body), "corps: {body}");
        assert!((20..400).contains(&eyes), "yeux: {eyes}");
    }
}

fn save_png(file: &std::path::Path, image: &egui::ColorImage) -> Result<(), Box<dyn std::error::Error>> {
    let [w, h] = image.resolution().map(|n| n as u32);
    let mut png = png::Encoder::new(std::fs::File::create(file)?, w, h);
    png.set_color(png::ColorType::Rgba);
    png.write_header()?.write_image_data(image.as_raw())?;
    Ok(())
}

//! Vidéo jouée dans la fenêtre de l'appli quand le coffre vient d'être effacé.
//! Pendant qu'elle joue : plein cadre, impossible à mettre en pause, et la fermeture
//! par la croix ou Alt+F4 est ignorée. L'OS garde le droit de forcer l'arrêt (Gestionnaire
//! des tâches) : un programme qu'on ne peut pas tuer serait un logiciel malveillant.
use crate::worker::data_dir;
use eframe::egui;
use std::{
    borrow::Cow,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use wry::{Rect, WebContext, WebView, WebViewBuilder, dpi, http::Response};

/// Garde-fou : si la vidéo se bloque, on ne verrouille jamais la fenêtre plus longtemps.
const MAX: Duration = Duration::from_secs(20);

const PAGE: &str = r#"<!doctype html><html lang="fr"><meta charset="utf-8"><title>Données effacées</title>
<style>
html, body { margin: 0; height: 100%; background: #000; overflow: hidden }
video { width: 100vw; height: 100vh; object-fit: cover }
</style>
<video src="/video.mp4#t=2" autoplay></video>
<script>
const end = () => window.ipc.postMessage('fin'), video = document.querySelector('video');
video.onended = video.onerror = end;
// La lecture reprend aussitôt : ni les touches média ni l'incrustation de Windows ne la mettent en pause.
video.onpause = () => { if (!video.ended) video.play(); };
</script>"#;

pub struct Video {
    view: WebView,
    done: Arc<AtomicBool>,
    started: Instant,
}

/// Toute la fenêtre, en pixels réels, avec 2 px de rab : la vidéo (en « cover ») couvre
/// jusqu'au bord sans laisser de liseré, le débord étant masqué par la fenêtre.
fn bounds(ctx: &egui::Context) -> Rect {
    let size = ctx.content_rect().size() * ctx.pixels_per_point();
    Rect { position: dpi::PhysicalPosition::new(0, 0).into(), size: dpi::PhysicalSize::new(size.x.ceil() as u32 + 2, size.y.ceil() as u32 + 2).into() }
}

impl Video {
    pub fn play(frame: &eframe::Frame, ctx: &egui::Context) -> wry::Result<Video> {
        let done = Arc::new(AtomicBool::new(false));
        let (ended, repaint) = (done.clone(), ctx.clone());
        let view = WebViewBuilder::new_with_web_context(&mut WebContext::new(Some(data_dir().join("web"))))
            .with_incognito(true)
            .with_focused(false)
            .with_background_color((0, 0, 0, 255))
            .with_bounds(bounds(ctx))
            .with_custom_protocol("effacement".into(), |_, request| {
                let (kind, body): (_, &[u8]) = match request.uri().path() {
                    "/video.mp4" => ("video/mp4", include_bytes!("effacement.mp4")),
                    _ => ("text/html", PAGE.as_bytes()),
                };
                Response::builder().header("Content-Type", kind).body(Cow::Borrowed(body)).unwrap()
            })
            .with_ipc_handler(move |_| {
                ended.store(true, Relaxed);
                repaint.request_repaint();
            })
            .with_url("effacement://localhost/")
            .build_as_child(frame)?;
        Ok(Video { view, done, started: Instant::now() })
    }

    /// Suit la taille de la fenêtre ; `false` quand la vidéo est finie (ou bloquée trop longtemps).
    pub fn playing(&self, ctx: &egui::Context) -> bool {
        if self.done.load(Relaxed) || self.started.elapsed() > MAX {
            // Rend le clavier au champ du mot de passe.
            let _ = self.view.focus_parent();
            return false;
        }
        let _ = self.view.set_bounds(bounds(ctx));
        true
    }
}

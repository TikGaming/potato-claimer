//! Fenêtre de boutique (processus séparé) : connexion par la personne, ou ajout d'un jeu.
//! Le résultat est écrit sur la sortie standard, une ligne par message.
use crate::{feeds::Store, worker::data_dir};
use std::{
    io::{Read, Write},
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::run_return::EventLoopExtRunReturn,
    window::WindowBuilder,
};
use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, Microsoft::Web::WebView2::Win32::ICoreWebView2};
use windows_core::HSTRING;
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

/// En arrière-plan, sans résultat après ce délai (captcha, âge…), le jeu est laissé à la personne.
const HUMAN_AFTER: Duration = Duration::from_secs(90);
const GIVE_UP_AFTER: Duration = Duration::from_secs(600);

enum Msg {
    /// Envoyé par le script de la page.
    Page(String),
    SessionLoaded,
    /// Cookies de la boutique, en JSON.
    Session(String),
}

/// Appelle le moteur web en direct : les cookies de wry perdent leur domaine.
fn engine(view: &ICoreWebView2, method: &str, params: &str, then: impl FnOnce(String) + 'static) -> windows_core::Result<()> {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
        then(json);
        Ok(())
    }));
    unsafe { view.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), &done) }
}

/// Sans date de fin, un cookie de session doit être rendu sans le champ `expires`.
fn cookie_params(session: &str) -> String {
    let mut cookies: Vec<serde_json::Value> = serde_json::from_str(session).unwrap_or_default();
    for c in &mut cookies {
        if c["session"] == true {
            c.as_object_mut().map(|c| c.remove("expires"));
        }
    }
    serde_json::json!({ "cookies": cookies }).to_string()
}

fn say(line: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{line}").and_then(|_| out.flush());
}

fn start_url(store: Store, claim: Option<&str>) -> String {
    match (store, claim) {
        (Store::Epic, None) => "https://www.epicgames.com/id/login?redirectUrl=https%3A%2F%2Fstore.epicgames.com%2Fen-US%2F".into(),
        (Store::Steam, None) => "https://store.steampowered.com/login/".into(),
        (Store::Itch, None) => "https://itch.io/login".into(),
        (Store::IndieGala, None) => "https://www.indiegala.com/login".into(),
        (_, None) => "https://www.gog.com/en/#openlogin".into(),
        // Le cadeau GOG se réclame sur la page d'accueil.
        (Store::Gog, Some(_)) => "https://www.gog.com/en/".into(),
        // Page en anglais : le script reconnaît les boutons par leur texte.
        (Store::Epic, Some(url)) => match url.split_once("/p/") {
            Some((_, slug)) => format!("https://store.epicgames.com/en-US/p/{slug}"),
            None => url.into(),
        },
        (_, Some(url)) => url.into(),
    }
}

pub fn run(store: Store, claim: Option<&str>, background: bool) {
    if claim.is_some_and(|url| Store::from_url(url) != store) {
        return say("fail:adresse refusée");
    }
    if let Err(e) = open(store, claim, background) {
        say(&format!("fail:fenêtre de la boutique impossible à ouvrir ({e})"));
    }
}

fn open(store: Store, claim: Option<&str>, background: bool) -> Result<(), Box<dyn std::error::Error>> {
    // La session arrive par l'entrée standard et repart par la sortie : jamais par le disque.
    let mut session = String::new();
    std::io::stdin().read_to_string(&mut session)?;
    let mut events = EventLoopBuilder::<Msg>::with_user_event().build();
    let proxy = events.create_proxy();
    let auto = claim.is_some();
    let window = WindowBuilder::new()
        .with_title(if auto { format!("Ajout du jeu – {}", store.name()) } else { format!("Connexion – {}", store.name()) })
        .with_inner_size(LogicalSize::new(1100.0, 820.0))
        .with_focused(!background)
        // Jamais affichée en arrière-plan ; le moteur web continue de dessiner la page.
        .with_visible(!background)
        .build(&events)?;
    let script = concat!(include_str!("zero.js"), include_str!("claim.js"))
        .replace("%STORE%", store.id())
        .replace("%HOST%", store.host())
        .replace("%URL%", &serde_json::json!(claim).to_string())
        .replace("%CLAIM%", if auto { "true" } else { "false" });
    let mut context = WebContext::new(Some(data_dir().join("web")));
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_incognito(true)
        .with_focused(!background)
        .with_url("about:blank")
        .with_initialization_script_for_main_only(script, false)
        // Valeurs par défaut de wry, plus : continuer à dessiner derrière d'autres fenêtres.
        .with_additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion")
        .with_ipc_handler({
            let proxy = proxy.clone();
            move |m| {
                let _ = proxy.send_event(Msg::Page(m.into_body()));
            }
        })
        .build(&window)?;
    let view = webview.webview();
    let loaded = proxy.clone();
    engine(&view, "Network.setCookies", &cookie_params(&session), move |_| {
        let _ = loaded.send_event(Msg::SessionLoaded);
    })?;

    let start = Instant::now();
    let mut closing: Option<Instant> = None;
    events.run_return(|event, _, flow| {
        if *flow == ControlFlow::Exit {
            return;
        }
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(500));
        let mut human = start.elapsed() > HUMAN_AFTER;
        let mut finish = start.elapsed() > GIVE_UP_AFTER;
        match event {
            Event::UserEvent(Msg::SessionLoaded) => {
                let _ = webview.load_url(&start_url(store, claim));
            }
            Event::UserEvent(Msg::Session(json)) => {
                say(&format!("session:{json}"));
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(Msg::Page(m)) if m == "human" => human = true,
            Event::UserEvent(Msg::Page(result)) if closing.is_none() && !result.starts_with("session:") => {
                say(&result.replace(['\r', '\n'], " "));
                finish = true;
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => finish = true,
            _ => {}
        }
        if human && background && closing.is_none() && !finish {
            say("human");
            finish = true;
        }
        // Les boutiques renouvellent leurs cookies : on les relit avant de fermer.
        if finish && closing.is_none() {
            closing = Some(Instant::now());
            window.set_visible(false);
            let proxy = proxy.clone();
            let asked = engine(&view, "Network.getAllCookies", "{}", move |json| {
                let cookies: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
                let _ = proxy.send_event(Msg::Session(cookies["cookies"].to_string()));
            });
            if asked.is_err() {
                *flow = ControlFlow::Exit;
            }
        }
        if closing.is_some_and(|t| t.elapsed() > Duration::from_secs(5)) {
            *flow = ControlFlow::Exit;
        }
    });
    Ok(())
}

//! Recherche des jeux offerts : Epic et Steam à la source, les autres boutiques via GamerPower.
use serde_json::Value;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Store {
    Epic,
    Steam,
    Gog,
    Itch,
    IndieGala,
    Other,
}

pub const AUTO_STORES: [Store; 5] = [Store::Epic, Store::Steam, Store::Gog, Store::Itch, Store::IndieGala];

impl Store {
    pub fn id(self) -> &'static str {
        match self {
            Store::Epic => "epic",
            Store::Steam => "steam",
            Store::Gog => "gog",
            Store::Itch => "itch",
            Store::IndieGala => "indiegala",
            Store::Other => "other",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Store::Epic => "Epic Games",
            Store::Steam => "Steam",
            Store::Gog => "GOG",
            Store::Itch => "itch.io",
            Store::IndieGala => "IndieGala",
            Store::Other => "Autre",
        }
    }
    pub fn host(self) -> &'static str {
        match self {
            Store::Epic => "store.epicgames.com",
            Store::Steam => "store.steampowered.com",
            Store::Gog => "www.gog.com",
            Store::Itch => "itch.io",
            Store::IndieGala => "indiegala.com",
            Store::Other => "",
        }
    }
    pub fn from_id(id: &str) -> Option<Store> {
        AUTO_STORES.into_iter().find(|s| s.id() == id)
    }
    /// Boutique d'après le nom écrit par GamerPower (« Itch.io », « itchio »…).
    fn from_name(name: &str) -> Store {
        let plain = |s: &str| s.to_lowercase().replace([' ', '.'], "");
        AUTO_STORES.into_iter().find(|s| plain(s.name()) == plain(name)).unwrap_or(Store::Other)
    }
    /// Boutique d'une adresse https : son domaine ou un sous-domaine (itch.io en donne un par auteur).
    pub fn from_url(url: &str) -> Store {
        let Some(rest) = url.strip_prefix("https://") else { return Store::Other };
        // Hôte = tout jusqu'au premier séparateur, comme le navigateur : chemin, requête, ancre, antislash.
        let host = &rest[..rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len())];
        // Un vrai hôte n'a ni identifiant avant @, ni espace, ni caractère de contrôle.
        if host.is_empty() || host.bytes().any(|b| b == b'@' || b == b' ' || b.is_ascii_control()) {
            return Store::Other;
        }
        AUTO_STORES
            .into_iter()
            .find(|s| host.strip_suffix(s.host()).is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))).unwrap_or(Store::Other)
    }
}

#[derive(Clone, Debug)]
pub struct Game {
    pub store: Store,
    /// Nom affiché de la boutique (« Itch.io », « Epic Games »…).
    pub shop: String,
    pub title: String,
    pub url: String,
    pub worth: String,
    /// Date de fin, AAAA-MM-JJ, ou vide.
    pub until: String,
    /// URL de la miniature du jeu, ou vide.
    pub image: String,
}

impl Game {
    /// Offert sur la boutique elle-même ; sinon c'est une clé à retirer sur un autre site.
    pub fn direct(&self) -> bool {
        self.store != Store::Other && Store::from_url(&self.url) == self.store
    }

    pub fn key(&self) -> String {
        let name: String = self.title.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        format!("{}:{name}", self.store.id())
    }
}

/// Ajoute les jeux nouveaux ; un doublon complète seulement le prix que la première source n'avait pas.
pub fn merge(found: &mut Vec<Game>, games: Vec<Game>) {
    for g in games {
        match found.iter_mut().find(|f| f.key() == g.key()) {
            Some(f) if f.worth.is_empty() => f.worth = g.worth,
            Some(_) => {}
            None => found.push(g),
        }
    }
}

fn agent(redirects: u32) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(redirects)
        .max_redirects_will_error(false)
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .build()
        .into()
}

pub fn get(url: &str) -> Result<Value, String> {
    agent(5).get(url).call().and_then(|mut r| r.body_mut().read_json()).map_err(|e| e.to_string())
}

/// Télécharge `url` (suivant les redirections) directement dans `path`, en flux (gros fichiers).
pub fn download_to(url: &str, path: &std::path::Path) -> Result<(), String> {
    // Les 20 s habituelles couperaient le téléchargement sur une connexion lente.
    let request = agent(5).get(url).config().timeout_global(Some(Duration::from_secs(900))).build();
    let mut resp = request.call().map_err(|e| e.to_string())?;
    let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    std::io::copy(&mut resp.body_mut().as_reader(), &mut file).map_err(|e| e.to_string())?;
    Ok(())
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_owned()
}

/// Version de la dernière release GitHub du projet si elle est plus récente que `current`, sinon None ; erreur si GitHub ne répond pas.
pub fn update_available(current: &str) -> Result<Option<String>, String> {
    let tag = text(&get("https://api.github.com/repos/TikGaming/potato-claimer/releases/latest")?["tag_name"]);
    Ok(newer(&tag, current).then(|| tag.trim_start_matches(['v', 'V']).to_owned()))
}

/// Vrai si `latest` est une version strictement plus récente que `current` (1.4 > 1.3, 1.3.1 > 1.3).
fn newer(latest: &str, current: &str) -> bool {
    let parse = |s: &str| s.trim().trim_start_matches(['v', 'V']).split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    !latest.trim().is_empty() && parse(latest) > parse(current)
}

// shortcut: prix et offres de la France, à rendre réglable si l'appli sert dans un autre pays.
pub fn epic() -> Result<Vec<Game>, String> {
    get("https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=fr&country=FR&allowCountries=FR")
        .and_then(|v| parse_epic(&v))
}

fn parse_epic(v: &Value) -> Result<Vec<Game>, String> {
    let list = v["data"]["Catalog"]["searchStore"]["elements"].as_array().ok_or("réponse inattendue")?;
    Ok(list
        .iter()
        .filter_map(|e| {
            let offer = e["promotions"]["promotionalOffers"]
                .as_array()?
                .iter()
                .flat_map(|p| p["promotionalOffers"].as_array().into_iter().flatten())
                .find(|o| o["discountSetting"]["discountPercentage"] == 0)?;
            if e["price"]["totalPrice"]["discountPrice"] != 0 {
                return None;
            }
            let slug = [
                &e["offerMappings"][0]["pageSlug"],
                &e["catalogNs"]["mappings"][0]["pageSlug"],
                &e["productSlug"],
                &e["urlSlug"],
            ]
            .into_iter()
            .filter_map(|s| s.as_str())
            .find(|s| !s.is_empty() && *s != "[]")?
            .trim_end_matches("/home");
            let kind = if e["offerType"] == "BUNDLE" { "bundles" } else { "p" };
            let worth = text(&e["price"]["totalPrice"]["fmtPrice"]["originalPrice"]);
            let imgs = e["keyImages"].as_array();
            let src = ["OfferImageWide", "DieselStoreFrontWide", "Thumbnail", "OfferImageTall"]
                .into_iter()
                .find_map(|t| imgs?.iter().find(|i| i["type"] == t).and_then(|i| i["url"].as_str()))
                .unwrap_or_default();
            // Les images Epic font 2560×1440 ; on les demande en vignette au CDN (affichées en 72×40) :
            // bien moins de RAM et de téléchargement, sans perte visible.
            let image = if src.is_empty() || src.contains('?') { src.to_owned() } else { format!("{src}?h=90&w=160&resize=1&quality=medium") };
            Some(Game {
                store: Store::Epic,
                shop: Store::Epic.name().into(),
                title: text(&e["title"]),
                url: format!("https://store.epicgames.com/en-US/{kind}/{slug}"),
                worth: if worth == "0" { String::new() } else { worth },
                until: text(&offer["endDate"]).chars().take(10).collect(),
                image,
            })
        })
        .collect())
}

pub fn steam() -> Result<Vec<Game>, String> {
    get("https://store.steampowered.com/search/results/?query&start=0&count=100&maxprice=free&specials=1&category1=998&infinite=1&cc=fr&l=french")
        .and_then(|v| Ok(parse_steam(v["results_html"].as_str().ok_or("réponse inattendue")?)))
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    s.split_once(start)?.1.split_once(end).map(|x| x.0)
}

fn parse_steam(html: &str) -> Vec<Game> {
    html.split("<a href=\"")
        .skip(1)
        .filter(|row| row.contains("data-discount=\"100\"") && row.contains("data-price-final=\"0\""))
        .filter_map(|row| {
            Some(Game {
                store: Store::Steam,
                shop: Store::Steam.name().into(),
                title: between(row, "class=\"title\">", "<")?
                    .replace("&quot;", "\"")
                    .replace("&#39;", "'")
                    .replace("&amp;", "&"),
                url: row.split(['?', '"']).next()?.to_owned(),
                worth: between(row, "discount_original_price\">", "<").unwrap_or("").to_owned(),
                until: String::new(),
                image: between(row, "src=\"", "\"").unwrap_or("").to_owned(),
            })
        })
        .collect()
}

/// GamerPower recense GOG, itch.io, IndieGala… et les cadeaux de développeurs chez Epic.
pub fn gamerpower() -> Result<Vec<Game>, String> {
    let v = get("https://www.gamerpower.com/api/giveaways?type=game&platform=pc")?;
    let mut games = parse_gamerpower(&v)?;
    // Chaque lien GamerPower redirige vers la boutique : on lit toutes les adresses en parallèle, sans y aller.
    let targets: Vec<Option<String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = games.iter().map(|g| scope.spawn(move || redirect(&g.url))).collect();
        handles.into_iter().map(|h| h.join().unwrap_or(None)).collect()
    });
    for (game, target) in games.iter_mut().zip(targets).filter_map(|(g, t)| Some((g, t?))) {
        game.url = target;
        let store = Store::from_url(&game.url);
        if store != Store::Other {
            game.store = store;
            game.shop = store.name().into();
        }
    }
    Ok(games)
}

/// Adresse de boutique visée par un lien GamerPower, lue dans l'en-tête de redirection.
fn redirect(url: &str) -> Option<String> {
    let reply = agent(0).get(url).call().ok()?;
    let target = reply.headers().get("location")?.to_str().ok()?;
    target.starts_with("https://").then(|| target.to_owned())
}

fn parse_gamerpower(v: &Value) -> Result<Vec<Game>, String> {
    Ok(v.as_array()
        .ok_or("réponse inattendue")?
        .iter()
        .filter(|g| text(&g["open_giveaway_url"]).starts_with("https://www.gamerpower.com/"))
        .map(|g| {
            // « Memoria (GOG) Giveaway » -> « Memoria », « GOG »
            let full = text(&g["title"]);
            let (title, shop) = match full.rsplit_once(" (") {
                Some((t, rest)) => (t.to_owned(), rest.split(')').next().unwrap_or("Autre").to_owned()),
                None => (full.trim_end_matches(" Giveaway").to_owned(), "Autre".to_owned()),
            };
            let until: String = text(&g["end_date"]).chars().take(10).collect();
            let worth = text(&g["worth"]);
            Game {
                store: Store::from_name(&shop),
                shop,
                title,
                url: text(&g["open_giveaway_url"]),
                worth: if worth == "N/A" { String::new() } else { worth },
                until: if until == "N/A" { String::new() } else { until },
                image: text(&g["thumbnail"]),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn epic_keeps_only_current_free_offers() {
        let offer = |pct| json!([{"promotionalOffers":[{"endDate":"2026-12-27T16:00:00.000Z","discountSetting":{"discountPercentage":pct}}]}]);
        let game = |title, now, price| {
            json!({"title":title,"productSlug":"[]","urlSlug":title,"offerMappings":[],"catalogNs":{"mappings":[]},
                "keyImages":[{"type":"OfferImageWide","url":"https://cdn1.epicgames.com/x.png"}],
                "price":{"totalPrice":{"discountPrice":price,"fmtPrice":{"originalPrice":"0"}}},
                "promotions":{"promotionalOffers":now,"upcomingPromotionalOffers":[]}})
        };
        let v = json!({"data":{"Catalog":{"searchStore":{"elements":[
            game("libre", offer(0), 0), game("solde", offer(50), 999), game("bientot", json!([]), 0),
            {"title":"sans promo","promotions":null}
        ]}}}});
        let games = parse_epic(&v).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].url, "https://store.epicgames.com/en-US/p/libre");
        assert_eq!(games[0].until, "2026-12-27");
        // L'image Epic est demandée en vignette au CDN (économie de RAM).
        assert_eq!(games[0].image, "https://cdn1.epicgames.com/x.png?h=90&w=160&resize=1&quality=medium");
        assert!(parse_epic(&json!({})).is_err());
    }

    #[test]
    fn steam_keeps_only_full_discounts() {
        let row = |t, d, p| format!("<a href=\"https://store.steampowered.com/app/1/{t}/?snr=1\"><span class=\"title\">{t} &amp; Co</span><div data-price-final=\"{p}\" data-discount=\"{d}\"></div></a>");
        let games = parse_steam(&(row("A", 80, 599) + &row("B", 100, 0)));
        assert_eq!(games.len(), 1);
        assert_eq!((games[0].title.as_str(), games[0].url.as_str()), ("B & Co", "https://store.steampowered.com/app/1/B/"));
    }

    #[test]
    fn steam_key_from_another_site_is_steam_but_not_direct() {
        let v = json!([{"title":"Dwarven Realms (Steam) Key Giveaway","worth":"$9.99","end_date":"N/A","open_giveaway_url":"https://www.gamerpower.com/open/d"}]);
        let mut g = parse_gamerpower(&v).unwrap().remove(0);
        g.url = "https://na.alienwarearena.com/x".into();
        assert_eq!((g.store, g.direct()), (Store::Steam, false));
        g.url = "https://store.steampowered.com/app/1/".into();
        assert!(g.direct());
        assert_eq!((Store::from_name("itchio"), Store::from_name("Stove")), (Store::Itch, Store::Other));
    }

    #[test]
    fn newer_version_detected() {
        assert!(newer("v1.4", "1.3"));
        assert!(newer("1.3.1", "1.3"));
        assert!(!newer("1.3", "1.3"));
        assert!(!newer("v1.2", "1.3"));
        assert!(!newer("", "1.3"));
    }

    #[test]
    fn duplicate_fills_only_a_missing_price() {
        let game = |title: &str, worth: &str| Game {
            store: Store::Epic, shop: String::new(), title: title.into(), url: String::new(), worth: worth.into(), until: String::new(), image: String::new(),
        };
        let mut found = vec![game("UNBEATABLE", ""), game("B", "5 €")];
        merge(&mut found, vec![game("Unbeatable", "$27.99"), game("B", "$6"), game("C", "$1")]);
        assert_eq!(found.iter().map(|g| g.worth.as_str()).collect::<Vec<_>>(), ["$27.99", "5 €", "$1"]);
    }

    #[test]
    fn gamerpower_titles_and_hosts() {
        let v = json!([{"title":"Memoria (GOG) Giveaway","worth":"N/A","end_date":"2026-12-28 23:59:00","platforms":"PC, GOG","open_giveaway_url":"https://www.gamerpower.com/open/m"}]);
        let g = &parse_gamerpower(&v).unwrap()[0];
        assert_eq!((g.title.as_str(), g.shop.as_str(), g.worth.as_str(), g.until.as_str()), ("Memoria", "GOG", "", "2026-12-28"));
        assert_eq!(Store::from_url("https://www.gog.com/en/game/m"), Store::Gog);
        assert_eq!(Store::from_url("https://store.epicgames.com@evil.com/p/x"), Store::Other);
        assert_eq!(Store::from_url("http://www.gog.com/"), Store::Other);
        assert_eq!(Store::from_url("https://auteur.itch.io/jeu"), Store::Itch);
        assert_eq!(Store::from_url("https://freebies.indiegala.com/last-room"), Store::IndieGala);
        assert_eq!(Store::from_url("https://fauxitch.io/jeu"), Store::Other);
        assert_eq!(Store::from_url("https://itch.io.evil.com/jeu"), Store::Other);
        // L'hôte s'arrête au premier séparateur : le vrai domaine n'est pas une boutique.
        assert_eq!(Store::from_url("https://pirate.com?.itch.io"), Store::Other);
        assert_eq!(Store::from_url("https://pirate.com#.gog.com"), Store::Other);
        assert_eq!(Store::from_url("https://pirate.com\\.itch.io"), Store::Other);
    }
}

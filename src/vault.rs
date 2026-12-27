//! Coffres : chacun est un fichier `.bin` dans « data » (son nom lisible est dans le `.nom` à côté).
//! AES-256-GCM, la clé vient du mot de passe (PBKDF2-HMAC-SHA256) et d'un secret gardé hors du
//! dossier « data », chiffré par Windows pour ce compte : une copie du dossier ne s'ouvre pas
//! ailleurs, ni après l'effacement.
//! Format d'un coffre : marque (8 octets), sel (16), nonce (12), données chiffrées et signées.
//! shortcut: un programme lancé dans la même session Windows peut lire le secret, passer au TPM si cela compte.
use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    hmac, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    num::NonZeroU32,
    path::{Path, PathBuf},
};
use windows::Win32::{
    Foundation::{HLOCAL, LocalFree},
    Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
};
use windows_core::PCWSTR;

const ROUNDS: NonZeroU32 = NonZeroU32::new(600_000).unwrap();
pub const MIN_PASSWORD: usize = 8;
pub const MAX_TRIES: u64 = 3;
/// Le coffre historique de la version à un seul coffre.
pub const FILE: &str = "coffre.bin";
/// Compteur d'erreurs de la version précédente, à côté du coffre historique.
pub const OLD_TRIES: &str = "essais";
/// Absente des coffres de la version précédente, qui n'avaient pas de secret.
const MARK: &[u8; 8] = b"JGCOFFR2";

#[derive(PartialEq)]
pub enum State {
    /// Pas (ou plus) de coffre à ce nom de fichier.
    New,
    /// Fermé, avec le nombre d'essais restants.
    Locked(u64),
    /// Copié d'un autre PC ou d'une autre session, ou déjà effacé : rien ne l'ouvrira ici.
    Foreign,
}

type Bytes32 = [u8; 32];

pub struct Key {
    salt: [u8; 16],
    key: LessSafeKey,
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    SystemRandom::new().fill(&mut bytes).expect("générateur aléatoire de Windows");
    bytes
}

fn aes(bytes: &[u8]) -> LessSafeKey {
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, bytes).unwrap())
}

fn stretch(password: &str, salt: &[u8; 16]) -> Bytes32 {
    let mut bytes = [0; 32];
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, ROUNDS, salt, password.as_bytes(), &mut bytes);
    bytes
}

/// (a un secret, sel, suite) ; `None` si le fichier est trop court.
fn parse(file: &[u8]) -> Option<(bool, &[u8; 16], &[u8])> {
    let rest = file.strip_prefix(MARK);
    let (salt, sealed) = rest.unwrap_or(file).split_first_chunk()?;
    Some((rest.is_some(), salt, sealed))
}

/// Le vieux compteur d'erreurs « data/essais » n'existe que pour le coffre historique.
fn old_tries(file: &Path) -> Option<PathBuf> {
    file.file_name().is_some_and(|n| n == FILE).then(|| file.with_file_name(OLD_TRIES))
}

impl Key {
    fn bound(salt: [u8; 16], stretched: &Bytes32, secret: &Bytes32) -> Key {
        let mixed = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, secret), stretched);
        Key { salt, key: aes(mixed.as_ref()) }
    }

    pub fn seal(&self, mut data: Vec<u8>) -> Vec<u8> {
        let nonce: [u8; 12] = random();
        self.key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut data).unwrap();
        [&MARK[..], &self.salt, &nonce, &data].concat()
    }

    /// `None` si le mot de passe est faux ou le fichier modifié. La clé rendue est toujours liée au secret.
    fn open(password: &str, file: &[u8], secret: &Bytes32) -> Option<(Key, Vec<u8>)> {
        let (bound, salt, sealed) = parse(file)?;
        let (nonce, data) = sealed.split_first_chunk::<12>()?;
        let stretched = stretch(password, salt);
        let key = Key::bound(*salt, &stretched, secret);
        let old = aes(&stretched);
        let mut data = data.to_vec();
        let opener = if bound { &key.key } else { &old };
        let plain = opener.open_in_place(Nonce::assume_unique_for_key(*nonce), Aad::empty(), &mut data).ok()?.to_vec();
        Some((key, plain))
    }
}

/// Chiffre (ou déchiffre) avec la clé de la session Windows.
fn windows_crypt(data: &[u8], decrypt: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `input` vit pendant l'appel et n'est que lu ; `out` est alloué par Windows, copié puis libéré une fois.
    unsafe {
        if decrypt {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        }
        .map_err(io::Error::other)?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        Ok(bytes)
    }
}

/// Fichiers du secret et du compteur d'erreurs de ce coffre ; la taille du second est le nombre d'erreurs de suite.
fn outside(keys: &Path, salt: &[u8; 16]) -> (PathBuf, PathBuf) {
    let id: String = salt.iter().map(|b| format!("{b:02x}")).collect();
    (keys.join(format!("{id}.cle")), keys.join(format!("{id}.essais")))
}

fn write_secret(keys: &Path, salt: &[u8; 16]) -> io::Result<Bytes32> {
    let secret = random();
    fs::create_dir_all(keys)?;
    let mut file = fs::File::create(outside(keys, salt).0)?;
    file.write_all(&windows_crypt(&secret, false)?)?;
    file.sync_all()?;
    Ok(secret)
}

/// `None` si ce compte Windows n'a pas (ou plus) le secret du coffre.
fn read_secret(keys: &Path, salt: &[u8; 16]) -> io::Result<Option<Bytes32>> {
    match fs::read(outside(keys, salt).0) {
        Ok(bytes) => Ok(windows_crypt(&bytes, true).ok().and_then(|b| b.try_into().ok())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn size(path: &Path) -> io::Result<u64> {
    match fs::metadata(path) {
        Ok(m) => Ok(m.len()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e),
    }
}

fn blocked(e: io::Error) -> String {
    format!("Les fichiers de l'appli sont inaccessibles : {e}")
}

/// Les coffres présents dans « data » : (fichier, nom), triés par nom.
pub fn list(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut vaults: Vec<(PathBuf, String)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "bin"))
        .map(|p| {
            let name = name(&p);
            (p, name)
        })
        .collect();
    vaults.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    vaults
}

/// Nom lisible d'un coffre (son `.nom`), ou un nom par défaut.
pub fn name(file: &Path) -> String {
    let written = fs::read_to_string(file.with_extension("nom")).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    written.unwrap_or_else(|| if file.file_name().is_some_and(|n| n == FILE) { "Coffre principal".into() } else { "Coffre".into() })
}

pub fn set_name(file: &Path, name: &str) -> Result<(), String> {
    fs::write(file.with_extension("nom"), name.trim()).map_err(blocked)
}

/// Un nom de fichier de coffre encore libre, tiré au hasard.
pub fn new_file(dir: &Path) -> PathBuf {
    let id: String = random::<8>().iter().map(|b| format!("{b:02x}")).collect();
    dir.join(format!("{id}.bin"))
}

pub fn state(file: &Path, keys: &Path) -> Result<State, String> {
    let bytes = match fs::read(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(State::New),
        bytes => bytes.map_err(blocked)?,
    };
    let Some((bound, salt, _)) = parse(&bytes) else { return Ok(State::Foreign) };
    if bound && read_secret(keys, salt).map_err(blocked)?.is_none() {
        return Ok(State::Foreign);
    }
    let legacy = old_tries(file).map(|p| size(&p)).transpose().map_err(blocked)?.unwrap_or(0);
    let used = size(&outside(keys, salt).1).map_err(blocked)?.max(legacy);
    Ok(State::Locked(MAX_TRIES.saturating_sub(used)))
}

/// Clé d'un coffre neuf, dont le secret est aussitôt confié à Windows.
pub fn create(keys: &Path, password: &str) -> Result<Key, String> {
    let salt = random();
    let secret = write_secret(keys, &salt).map_err(blocked)?;
    Ok(Key::bound(salt, &stretch(password, &salt), &secret))
}

/// Ouvre le coffre ; à la dernière erreur permise, l'efface pour toujours.
pub fn unlock(file: &Path, keys: &Path, password: &str) -> Result<(Key, Vec<u8>), String> {
    let State::Locked(left) = state(file, keys)? else { return Err("Ce coffre ne peut pas s'ouvrir ici.".into()) };
    let bytes = fs::read(file).map_err(blocked)?;
    let (_, salt, _) = parse(&bytes).ok_or("Coffre illisible.")?;
    // Déjà épuisés : l'effacement précédent a été interrompu, on le finit.
    if left > 0 {
        let secret = match read_secret(keys, salt).map_err(blocked)? {
            Some(secret) => secret,
            // Coffre de la version précédente : il sera lié au secret dès son prochain enregistrement.
            None => write_secret(keys, salt).map_err(blocked)?,
        };
        // Compté avant de tester : fermer l'appli ne rend pas l'essai.
        let counter = OpenOptions::new().write(true).create(true).truncate(false).open(outside(keys, salt).1).map_err(blocked)?;
        counter.set_len(MAX_TRIES - left + 1).and_then(|_| counter.sync_all()).map_err(blocked)?;
        if let Some(opened) = Key::open(password, &bytes, &secret) {
            let _ = counter.set_len(0);
            if let Some(p) = old_tries(file) {
                let _ = fs::remove_file(p);
            }
            return Ok(opened);
        }
        if left > 1 {
            return Err("Mot de passe incorrect.".into());
        }
    }
    wipe(file, keys, salt).map_err(|e| format!("{MAX_TRIES} erreurs, mais l'effacement n'est pas complet : {e}"))?;
    Err(format!("{MAX_TRIES} erreurs : ce coffre a été effacé. Créez-en un nouveau.").into())
}

/// Remplace le fichier par du hasard, puis le supprime.
fn erase(path: &Path) -> io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let mut noise = vec![0; fs::metadata(path)?.len() as usize];
    SystemRandom::new().fill(&mut noise).expect("générateur aléatoire de Windows");
    let mut file = OpenOptions::new().write(true).open(path)?;
    file.write_all(&noise)?;
    file.sync_all()?;
    drop(file);
    fs::remove_file(path)
}

/// Seuls les fichiers de ce coffre sont touchés, jamais les autres coffres ni le reste des dossiers.
fn wipe(file: &Path, keys: &Path, salt: &[u8; 16]) -> io::Result<()> {
    let (secret, counter) = outside(keys, salt);
    // Le secret d'abord : sans lui, toutes les copies du coffre sont mortes, même si la suite échoue.
    let mut targets = vec![secret, file.to_path_buf(), file.with_extension("tmp"), file.with_extension("nom"), counter];
    targets.extend(old_tries(file));
    for path in &targets {
        erase(path)?;
    }
    // Le profil de navigation est partagé et transitoire (navigation privée) ; on le vide par sécurité.
    let web = file.with_file_name("web");
    if web.exists() { fs::remove_dir_all(web) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "bon mot de passe";

    /// Dossiers « data » et « clés » vides, dans le dossier temporaire.
    fn folders(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("jeux-gratuits-test-{name}-{}", std::process::id()));
        let (dir, keys) = (root.join("data"), root.join("cles"));
        fs::create_dir_all(dir.join("web")).unwrap();
        (root, dir, keys)
    }

    fn left(file: &Path, keys: &Path) -> Result<u64, String> {
        match state(file, keys)? {
            State::Locked(n) => Ok(n),
            _ => Err("pas fermé".into()),
        }
    }

    #[test]
    fn three_errors_in_a_row_erase_only_our_files_and_kill_copies() {
        let (root, dir, keys) = folders("effacement");
        let file = dir.join(FILE);
        fs::write(dir.join("photo.txt"), "à la personne").unwrap();
        fs::write(&file, create(&keys, GOOD).unwrap().seal(b"session".to_vec())).unwrap();
        set_name(&file, "Perso").unwrap();
        let copy = fs::read(&file).unwrap();
        assert!(unlock(&file, &keys, "faux 1").is_err());
        assert!(unlock(&file, &keys, "faux 2").is_err());
        // Remettre une copie du dossier ne rend pas les essais.
        fs::write(&file, &copy).unwrap();
        assert_eq!(left(&file, &keys), Ok(1));
        // Une réussite remet le compteur à zéro.
        assert_eq!(unlock(&file, &keys, GOOD).unwrap().1, b"session");
        assert_eq!(left(&file, &keys), Ok(3));
        for wrong in ["faux 1", "faux 2", "faux 3"] {
            assert!(file.exists() && unlock(&file, &keys, wrong).is_err());
        }
        // Tout ce qui est propre au coffre est parti, le reste est intact.
        let names: Vec<_> = fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name()).collect();
        assert_eq!(names, ["photo.txt"]);
        assert_eq!(fs::read_dir(&keys).unwrap().count(), 0);
        // La copie faite avant l'effacement est morte, même avec le bon mot de passe.
        fs::write(&file, &copy).unwrap();
        assert!(state(&file, &keys) == Ok(State::Foreign) && unlock(&file, &keys, GOOD).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn copy_without_the_windows_secret_never_opens() {
        let (root, dir, keys) = folders("copie");
        let file = dir.join(FILE);
        fs::write(&file, create(&keys, GOOD).unwrap().seal(b"session".to_vec())).unwrap();
        let elsewhere = root.join("autre-pc");
        assert!(state(&file, &elsewhere) == Ok(State::Foreign) && unlock(&file, &elsewhere, GOOD).is_err());
        assert!(Key::open(GOOD, &fs::read(&file).unwrap(), &random()).is_none());
        // Le coffre copié n'est pas abîmé : il s'ouvre toujours chez lui.
        assert!(unlock(&file, &keys, GOOD).is_ok());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn old_vault_opens_then_becomes_bound() {
        let (root, dir, keys) = folders("ancien");
        let file = dir.join(FILE);
        let (salt, nonce): ([u8; 16], [u8; 12]) = (random(), random());
        let mut data = b"session".to_vec();
        aes(&stretch(GOOD, &salt)).seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut data).unwrap();
        fs::write(&file, [&salt[..], &nonce, &data].concat()).unwrap();
        fs::write(dir.join(OLD_TRIES), [0]).unwrap();
        assert_eq!(left(&file, &keys), Ok(2));
        assert!(unlock(&file, &keys, "faux").is_err());
        assert_eq!(left(&file, &keys), Ok(1));
        let (key, plain) = unlock(&file, &keys, GOOD).unwrap();
        assert_eq!((plain.as_slice(), left(&file, &keys)), (&b"session"[..], Ok(3)));
        fs::write(&file, key.seal(plain)).unwrap();
        assert!(state(&file, &root.join("autre-pc")) == Ok(State::Foreign));
        assert_eq!(unlock(&file, &keys, GOOD).unwrap().1, b"session");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn several_named_vaults_coexist() {
        let (root, dir, keys) = folders("plusieurs");
        let a = new_file(&dir);
        fs::write(&a, create(&keys, GOOD).unwrap().seal(b"perso".to_vec())).unwrap();
        set_name(&a, "Perso").unwrap();
        let b = new_file(&dir);
        fs::write(&b, create(&keys, "autre mot de passe").unwrap().seal(b"boulot".to_vec())).unwrap();
        set_name(&b, "Boulot").unwrap();
        // La liste montre les deux, triés par nom.
        assert_eq!(list(&dir).into_iter().map(|(_, n)| n).collect::<Vec<_>>(), ["Boulot", "Perso"]);
        assert_eq!(unlock(&a, &keys, GOOD).unwrap().1, b"perso");
        assert_eq!(unlock(&b, &keys, "autre mot de passe").unwrap().1, b"boulot");
        // Se tromper sur l'un ne touche pas l'autre.
        assert!(unlock(&a, &keys, "faux").is_err());
        assert_eq!(left(&b, &keys), Ok(3));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_the_right_password_opens_an_untouched_vault() {
        let (salt, secret) = (random(), random());
        let key = Key::bound(salt, &stretch(GOOD, &salt), &secret);
        let mut file = key.seal(b"session secrete".to_vec());
        assert!(!file.windows(7).any(|w| w == b"session"));
        assert_ne!(file, key.seal(b"session secrete".to_vec()));
        assert_eq!(Key::open(GOOD, &file, &secret).unwrap().1, b"session secrete");
        assert!(Key::open("mauvais", &file, &secret).is_none());
        assert!(Key::open(GOOD, &file[..28], &secret).is_none());
        *file.last_mut().unwrap() ^= 1;
        assert!(Key::open(GOOD, &file, &secret).is_none());
    }
}

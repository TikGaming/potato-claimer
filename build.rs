// Incruste l'icône patate dans l'exe pour sa vignette dans l'Explorateur Windows.
fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon.ico");
        // Si le compilateur de ressources manque, on n'échoue pas : l'exe se construit sans vignette.
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône non incrustée : {e}");
        }
    }
}

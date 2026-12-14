fn main() {
    println!("cargo:rerun-if-env-changed=PREVI_UPDATE_URL");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("FileDescription", "Previ");
        res.set("ProductName", "Previ");
        let _ = res.compile();
    }
}

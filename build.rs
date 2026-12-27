fn main() {
    #[cfg(target_os = "windows")]
    {
        if std::path::Path::new("assets/icon.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "TRACER CS2 Coach");
            res.set("FileDescription", "TRACER v2.0 — CS2 Analytics & Rule-Based Coach");
            let _ = res.compile();
        }
    }
}

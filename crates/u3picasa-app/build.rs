//! Embeds the multi-resolution U3Picasa logo (`assets/logo.ico`) and Windows executable
//! metadata into `u3picasa.exe` so File Explorer, Taskbar, and "Open with" display the icon.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/logo.ico");

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/logo.ico");
        res.set("ProductName", "U3Picasa");
        res.set(
            "FileDescription",
            "U3Picasa — Ultra-Fast Photo Organizer & Viewer",
        );
        res.set("OriginalFilename", "u3picasa.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to embed Windows icon resource: {e}");
        }
    }
}

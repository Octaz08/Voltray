// Embeds the app icon and a "Voltray" name in the .exe, which is what
// Windows shows under Settings > Personalization > Taskbar > Other system tray icons.
fn main() {
    println!("cargo:rerun-if-changed=assets/voltray.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The DLLs the exe imports come from System32 only, never from its own
    // folder. MinGW builds get the same from `_load_config_used` in main.rs.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/voltray.ico")
        .set("FileDescription", "Voltray")
        .set("ProductName", "Voltray")
        .set("CompanyName", "Voltray")
        .set("LegalCopyright", "Copyright (c) 2026 Voltray")
        .set("OriginalFilename", "voltray.exe")
        // Runs as the user, never asks for admin rights; written for Windows 10 and 11.
        .set_manifest(MANIFEST);
    if let Err(e) = res.compile() {
        // Needs rc.exe (Visual Studio Build Tools) or windres (MinGW).
        println!("cargo:warning=icon and version info not embedded ({e}); the app works without them");
    }
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>
"#;

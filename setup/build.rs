// Embeds the Voltray icon, a name and a manifest in the setup's .exe.
// The manifest keeps it from asking for admin rights: Windows otherwise treats
// any exe named "...Setup.exe" as an installer and asks for them.
fn main() {
    println!("cargo:rerun-if-changed=../app/assets/voltray.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../app/assets/voltray.ico")
        .set("FileDescription", "Voltray setup")
        .set("ProductName", "Voltray")
        .set("CompanyName", "Voltray")
        .set("LegalCopyright", "Copyright (c) 2026 Voltray")
        .set("OriginalFilename", "VoltraySetup.exe")
        .set_manifest(MANIFEST);
    if let Err(e) = res.compile() {
        println!("cargo:warning=icon and manifest not embedded ({e})");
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
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

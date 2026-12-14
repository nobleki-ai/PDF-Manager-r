//! Windows only: puts the logo and the version details on pdfmanager.exe. A program with a proper
//! icon and version information is recognised better by Explorer and by antivirus software.

fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "PDF Manager -R");
        res.set("FileDescription", "PDF Manager -R: combine, merge, extract and protect PDFs");
        res.set("InternalName", "pdfmanager");
        res.set("OriginalFilename", "pdfmanager.exe");
        res.set("LegalCopyright", "PDF Manager -R. QPDF is a separate program by Jay Berkenbilt, Apache License 2.0.");
        // Run as the normal user, never asking for administrator rights; use the modern look.
        res.set_manifest(r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
</assembly>"#);
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not add the Windows icon and version details: {e}");
        }
    }
}
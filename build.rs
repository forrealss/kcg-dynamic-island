// Ikon, keterangan versi, dan manifes DPI ditanam ke dalam .exe.
fn main() {
    println!("cargo:rerun-if-changed=aset/kcgnotch.ico");
    println!("cargo:rerun-if-changed=build.rs");
    // Hanya untuk Windows; di Linux dan macOS ikon dan keterangannya ada di kemasannya.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os != "windows") {
        return;
    }
    // Baru dimuat saat pratinjau PDF, video, atau suara dibuka: memorinya hemat, dan programnya tetap jalan di Windows N yang tidak punya Media Foundation.
    for dll in ["d3d11.dll", "mfplat.dll", "windows.data.pdf.dll"] {
        println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}");
    }
    println!("cargo:rustc-link-arg=delayimp.lib");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("aset/kcgnotch.ico").set("ProductName", "KCG Notch").set("FileDescription", "KCG Notch");
    res.set_manifest(
        r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
  </windowsSettings></application>
</assembly>"#,
    );
    res.compile().expect("rc.exe dari Windows SDK diperlukan");
}

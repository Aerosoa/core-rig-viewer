//! Puts the icon, the manifest and the version details into the exe.
//! Uses `windres` from the devkit that also provides `dlltool`. See README.md.
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=ui/dist");
    println!("cargo:rerun-if-env-changed=WINDRES");
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let (here, out) = (PathBuf::from(env("CARGO_MANIFEST_DIR")), PathBuf::from(env("OUT_DIR")));
    let version = env("CARGO_PKG_VERSION");
    let commas = version.replace('.', ",");
    let file = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let rc = format!(
        r#"1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {commas},0
PRODUCTVERSION {commas},0
FILEOS 0x40004L
FILETYPE 0x1L
{{
  BLOCK "StringFileInfo" {{
    BLOCK "040904b0" {{
      VALUE "FileDescription", "CORE Rig Viewer"
      VALUE "ProductName", "CORE"
      VALUE "InternalName", "CORE"
      VALUE "OriginalFilename", "CORE.exe"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
    }}
  }}
  BLOCK "VarFileInfo" {{ VALUE "Translation", 0x409, 1200 }}
}}
"#,
        icon = file(&here.join("assets/core.ico")),
        manifest = file(&here.join("assets/core.manifest")),
    );
    let (script, object) = (out.join("core.rc"), out.join("core.res.o"));
    std::fs::write(&script, rc).expect("OUT_DIR is writable");
    let tool = std::env::var("WINDRES").unwrap_or_else(|_| "windres".into());
    match Command::new(&tool).arg("-i").arg(&script).arg("-o").arg(&object).output() {
        Ok(r) if r.status.success() => println!("cargo:rustc-link-arg-bins={}", object.display()),
        Ok(r) => panic!("{tool} failed: {}", String::from_utf8_lossy(&r.stderr)),
        Err(e) => println!("cargo:warning={tool} was not found ({e}). CORE works, but without its icon."),
    }
}

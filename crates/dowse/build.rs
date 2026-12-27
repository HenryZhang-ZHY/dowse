//! Bundles the pages in `app/` into the program, as `nsh build` does, writes
//! the types they are checked against (`app/.nsh`), and gives the Windows
//! program dowse's icon (packaging/windows).

use std::fs;
use std::path::{Path, PathBuf};

use nsh_bundler::BundleOptions;
use nsh_core::element::description::SetDescription;

fn main() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("app");
    for source in sources(&app) {
        println!("cargo:rerun-if-changed={}", source.display());
    }
    if let Err(problem) = bundle(&app).and_then(|()| write_types(&app)) {
        eprintln!("{problem}");
        std::process::exit(1);
    }
    #[cfg(windows)]
    embed_icon();
}

/// The folder and what is in it, without what is generated there.
fn sources(folder: &Path) -> Vec<PathBuf> {
    let mut found = vec![folder.to_path_buf()];
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            found.extend(sources(&path));
        } else {
            found.push(path);
        }
    }
    found
}

/// What the pages can import besides nsh itself.
fn ui_sets() -> Vec<SetDescription> {
    vec![
        SetDescription::from(nsh_base::registry()),
        SetDescription::from(dowse_native::registry()),
    ]
}

fn bundle(app: &Path) -> Result<(), String> {
    for unknown in nsh_bundler::unknown_class_warnings(app, app).map_err(|error| error.plain)? {
        println!("cargo:warning={unknown}");
    }
    let release = std::env::var("PROFILE").is_ok_and(|profile| profile == "release");
    let sets = ui_sets();
    let bundle = nsh_bundler::bundle(&BundleOptions {
        entry: app.join("App.tsx"),
        minify: release,
        split: false,
        ui_sets: sets.clone(),
        development: !release,
        ..Default::default()
    })
    .map_err(|error| error.plain)?;
    let bytecode = nsh_js::compile_bytecode_with(&bundle.code, release, &sets)
        .map_err(|error| error.message)?;
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    write(&out.join("pages.nshc"), &bytecode)?;
    write(
        &out.join("pages.js.map"),
        bundle.source_map.as_deref().unwrap_or_default().as_bytes(),
    )
}

/// Declarations of nsh and of dowse-native, for editors and `tsc -p app`.
fn write_types(app: &Path) -> Result<(), String> {
    let generated = app.join(".nsh");
    let tokens = nsh_bundler::theme_tokens(app).map_err(|error| error.plain)?;
    let translations = nsh_i18n::Translations::default();
    let mut types = nsh_js::type_definitions(&ui_sets());
    types.extend(nsh_bundler::type_definitions());
    types.push((
        "nsh/tokens.d.ts".to_owned(),
        nsh_bundler::tokens_declaration(&tokens),
    ));
    types.push((
        "nsh/translations.d.ts".to_owned(),
        nsh_bundler::translations_declaration(&translations),
    ));
    for (path, text) in types {
        write(&generated.join("types").join(path), text.as_bytes())?;
    }
    write(
        &generated.join("tsconfig.json"),
        nsh_bundler::TSCONFIG_BASE.as_bytes(),
    )
}

/// Write the file unless it says so already.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(path, bytes))
        .map_err(|error| format!("write {}: {error}", path.display()))
}

#[cfg(windows)]
fn embed_icon() {
    let packaging = "../../packaging/windows";
    println!("cargo:rerun-if-changed={packaging}/dowse.rc");
    println!("cargo:rerun-if-changed={packaging}/dowse.ico");
    embed_resource::compile(
        format!("{packaging}/dowse.rc"),
        embed_resource::ParamsIncludeDirs([packaging]),
    )
    .manifest_optional()
    .unwrap();
}

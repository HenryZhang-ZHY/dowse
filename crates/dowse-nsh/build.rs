//! Gives the Windows program dowse's icon (packaging/windows).

fn main() {
    #[cfg(windows)]
    {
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
}

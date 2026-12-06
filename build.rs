fn main() {
    let config = slint_build::CompilerConfiguration::new()
        // Material style for the few std widgets we use (AboutSlint). Not
        // "material-dark": that would pin `Palette.color-scheme` to dark, and
        // the theme code reads it to follow the system light/dark setting.
        .with_style("material".into())
        // .po files in translations/<lang>/LC_MESSAGES/gaming-hub.po are compiled in.
        .with_bundled_translations("translations")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", config).expect("Slint build failed");
}

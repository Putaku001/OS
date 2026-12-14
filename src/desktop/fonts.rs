// Keep the approved Latin typography. Installed Windows faces only supply glyphs
// missing from the normal fonts, for every app, notification and media title.
fn system_font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    #[cfg(windows)]
    {
        let directory = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("Fonts");
        append_system_text_fallbacks(&mut fonts, &directory);
        if let Ok(bytes) = std::fs::read(directory.join("segmdl2.ttf")) {
            fonts.font_data.insert(
                "system-icons".to_owned(),
                FontData::from_owned(bytes).into(),
            );
            fonts.families.insert(
                FontFamily::Name("system-icons".into()),
                vec!["system-icons".to_owned()],
            );
        }
    }
    fonts
}

#[cfg(any(windows, test))]
fn append_system_text_fallbacks(fonts: &mut egui::FontDefinitions, directory: &std::path::Path) {
    // A single face per script group; never read all installed fonts or put an
    // icon face ahead of text. TTC collections use their regular first face.
    let groups: &[(&str, &[&str])] = &[
        ("unicode-ui", &["segoeui.ttf", "tahoma.ttf"]),
        ("unicode-symbols", &["seguisym.ttf"]),
        ("unicode-emoji", &["seguiemj.ttf"]),
        ("unicode-chinese", &["msyh.ttc", "simsun.ttc"]),
        ("unicode-japanese", &["meiryo.ttc", "msgothic.ttc"]),
        ("unicode-korean", &["malgun.ttf"]),
        ("unicode-indic", &["Nirmala.ttc"]),
        ("unicode-thai", &["LeelawUI.ttf", "LEELAWAD.TTF"]),
    ];
    for &(name, candidates) in groups {
        let Some(bytes) = candidates
            .iter()
            .find_map(|file| std::fs::read(directory.join(file)).ok())
        else {
            continue;
        };
        fonts
            .font_data
            .insert(name.to_owned(), FontData::from_owned(bytes).into());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push(name.to_owned());
        }
    }
}

#[cfg(test)]
mod unicode_font_tests {
    use super::*;

    #[test]
    fn absent_optional_fonts_keep_the_builtin_text_families() {
        let mut fonts = egui::FontDefinitions::default();
        let original = fonts.families.clone();
        append_system_text_fallbacks(
            &mut fonts,
            std::path::Path::new("missing-mbs-font-directory"),
        );
        assert_eq!(fonts.families, original);
    }

    #[cfg(windows)]
    #[test]
    fn multilingual_fallbacks_supply_missing_glyphs_without_changing_latin_text() {
        let mut builtins = egui::FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut builtins, egui_phosphor::Variant::Regular);
        let fonts = system_font_definitions();
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            assert!(fonts.families[&family].starts_with(&builtins.families[&family]));
        }
        let ctx = egui::Context::default();
        let normal_ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        normal_ctx.set_fonts(builtins);
        ctx.begin_pass(egui::RawInput::default());
        normal_ctx.begin_pass(egui::RawInput::default());
        let id = FontId::proportional(14.0);
        for ch in
            "Música canción español Français Ελληνικά 日本語 あいう 中文 汉字 한국어 กขค अआ 🙂"
                .chars()
        {
            if !ch.is_whitespace() {
                assert!(ctx.fonts(|f| f.has_glyph(&id, ch)), "missing glyph: {ch}");
            }
        }
        for ch in "MBS Ajustes Música éñÁ".chars() {
            let actual = ctx.fonts(|f| f.glyph_width(&id, ch));
            let expected = normal_ctx.fonts(|f| f.glyph_width(&id, ch));
            assert!(
                (actual - expected).abs() < 0.001,
                "Latin face changed: {ch}"
            );
        }
        let _ = ctx.end_pass();
        let _ = normal_ctx.end_pass();
    }
}

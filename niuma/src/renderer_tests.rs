#[cfg(test)]
mod recovery_tests {
    use super::*;
    use niuma::scene::{AppLook, Font, Kind, Scene};
    type Renderer = super::Renderer<AppLook>;
    type DeviceResources = super::DeviceResources<AppLook>;
    const CONFIG: super::Config = crate::adapter::RENDERER_CONFIG;
    fn numeric(c: char) -> bool {
        AppLook::face(Font::Ui).fallback.is_some_and(|(matches, _)| matches(c))
    }

    fn pixels(r: &DeviceResources, bitmap: &ID2D1Bitmap1) -> Result<Vec<u8>> {
        // SAFETY: a test-owned CPU-readable copy; rows are copied before Unmap releases the mapping.
        unsafe {
            let size = bitmap.GetPixelSize();
            let copy = r.dc.CreateBitmap(
                size,
                None,
                0,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: bitmap.GetPixelFormat(),
                    dpiX: r.scale * 96.0,
                    dpiY: r.scale * 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                },
            )?;
            copy.CopyFromBitmap(None, bitmap, None)?;
            let mapped = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::new();
            for row in 0..size.height {
                out.extend_from_slice(std::slice::from_raw_parts(
                    mapped.bits.add((row * mapped.pitch) as usize),
                    size.width as usize * 4,
                ));
            }
            copy.Unmap()?;
            Ok(out)
        }
    }

    #[test]
    fn partial_frames_match_full_frames_and_layout_cache_is_bounded() -> Result<()> {
        use niuma::salary::{DateTime, Settings};
        use niuma::widget::{Now, Pointer, Widget};
        use windows::Win32::UI::WindowsAndMessaging::*;
        // SAFETY: all window, device and bitmap resources belong to this test; no desktop is captured.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )?;
            let result = (|| -> Result<()> {
                let mut renderer = Renderer::new(hwnd, CONFIG)?;
                let r = renderer.resources.as_mut().ok_or(Error::from(E_POINTER))?;
                let size = r.target.as_ref().ok_or(Error::from(E_POINTER))?.GetPixelSize();
                let mut targets = Vec::new();
                for _ in 0..3 {
                    targets.push(r.dc.CreateBitmap(
                        size,
                        None,
                        0,
                        &D2D1_BITMAP_PROPERTIES1 {
                            pixelFormat: r.dc.GetPixelFormat(),
                            dpiX: r.scale * 96.0,
                            dpiY: r.scale * 96.0,
                            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                            ..Default::default()
                        },
                    )?);
                }
                let mut partial = 0;
                let mut empty = 0;
                for expanded in [false, true] {
                    let mut now = Now {
                        wall: DateTime::new(2026, 11, 10, 14, 0, 0.0),
                        mono: 0.0,
                    };
                    let mut widget = Widget::new(
                        Settings {
                            is_expanded: expanded,
                            goal_name: "一件冲锋衣".into(),
                            goal_amount: 2500.0,
                            goal_started_at: Some(DateTime::new(2026, 11, 10, 9, 0, 0.0)),
                            ..Default::default()
                        },
                        crate::adapter::measure(Box::new(r.fonts.clone())),
                        now,
                    );
                    r.buffers = [None, None];
                    let mut turned = 0;
                    let mut faded = 0;
                    for frame in 0..120 {
                        now.mono = frame as f64 / 30.0;
                        now.wall.secs = 14.0 * 3600.0 + now.mono;
                        widget.tick(now);
                        // Button motion: the pin is pulled out and pushed back in (it turns, shifts and scales,
                        // its plate grows), then the close button is pressed and let go outside (a scaling icon).
                        let (x, y, kinds): (f32, f32, &[Pointer]) = match frame {
                            10 | 50 => (258.0, 27.0, &[Pointer::Move, Pointer::Down, Pointer::Up]),
                            80 => (331.0, 27.0, &[Pointer::Move, Pointer::Down]),
                            84 => (180.0, 27.0, &[Pointer::Move, Pointer::Up]),
                            _ => (0.0, 0.0, &[]),
                        };
                        for &kind in kinds {
                            widget.pointer(kind, x, y, now);
                        }
                        // The easter eggs, replayed from the ox: the wish (a scaled flag and fading dots in
                        // the panel, the coin popping in the mini view), then the end of work (fading coins
                        // in a clip to the card, rounded in the panel, and the chip scaling with its text).
                        if frame == 20 || frame == 60 {
                            widget.double_click(36.0, 28.0, now);
                        }
                        faded += usize::from(scene_has_faded_coin(&widget.scene(now)));
                        let scene = widget.scene(now);
                        turned += usize::from(scene.items.iter().any(
                            |i| matches!(i.kind, Kind::Icon { rotation, rect, .. } if rotation != 0.0 && rect.w != 17.0),
                        ));
                        if let Some(regions) = r.damage(&scene) {
                            partial += 1;
                            empty += usize::from(regions.is_empty());
                        }
                        let target = targets[r.buffer].clone();
                        r.target = Some(target.clone());
                        r.dc.SetTarget(&target);
                        r.wait_frame();
                        r.render(&scene)?;
                        let actual = pixels(r, &target)?;
                        let history = (r.buffers.clone(), r.buffer);
                        r.buffers = [None, None];
                        r.target = Some(targets[2].clone());
                        r.dc.SetTarget(&targets[2]);
                        r.wait_frame();
                        r.render(&scene)?;
                        let expected = pixels(r, &targets[2])?;
                        assert_eq!(actual, expected, "expanded={expanded}, frame={frame}");
                        (r.buffers, r.buffer) = history;
                    }
                    assert!(turned > 10, "frames with a turned and scaled icon: {turned}");
                    assert!(faded > 5, "frames with a fading coin: {faded}");
                }
                // Of 240. The mini view's falling coins land on the window's bottom edge, inside the corner
                // band that is always drawn in full: about 45 frames.
                assert!(partial > 170, "partial frames: {partial}");
                assert_eq!(empty, 0, "working frames must keep updating the breathing dot");
                let scene = r.buffers[r.buffer ^ 1].clone().ok_or(Error::from(E_POINTER))?;
                let mut changed = scene.clone();
                if let Some(dot) = changed.items.iter_mut().find(|i| i.id == niuma::scene::Id::ChipDot)
                    && let Kind::Fill { color, .. } = &mut dot.kind
                {
                    color.a = 0.0;
                }
                r.buffers = [Some(scene.clone()), Some(changed)];
                assert!(!r.damage(&scene).ok_or(Error::from(E_POINTER))?.is_empty());
                r.buffers = [Some(scene.clone()), Some(scene.clone())];
                assert!(r.damage(&scene).ok_or(Error::from(E_POINTER))?.is_empty());
                let fonts = &r.fonts;
                for n in 0..200 {
                    let _ = fonts.width(&n.to_string(), AppLook::face(Font::Ui), 13.0, 400);
                }
                assert_eq!(fonts.layouts.borrow().len(), 128);
                let before = fonts.layouts.borrow().len();
                let a = fonts.width("199", AppLook::face(Font::Ui), 13.0, 400);
                assert_eq!(fonts.clone().width("199", AppLook::face(Font::Ui), 13.0, 400), a);
                assert_eq!(fonts.layouts.borrow().len(), before);
                Ok(())
            })();
            DestroyWindow(hwnd)?;
            result
        }
    }

    fn scene_has_faded_coin(scene: &Scene) -> bool {
        scene
            .items
            .iter()
            .any(|i| matches!(i.kind, Kind::Image { opacity, .. } if opacity > 0.0 && opacity < 1.0))
    }

    /// Same sources as fonts.toml and tools/subset-fonts.py: copy, all built-in names, ASCII.
    fn interface_chars() -> Result<std::collections::BTreeSet<char>> {
        use niuma::platform::{InvalidSettings, Reader};
        let mut chars: std::collections::BTreeSet<char> = (' '..='~').collect();
        for (_, values) in niuma::strings::STRINGS {
            for text in values { chars.extend(text.chars()); }
        }
        // Read every name, including names on make-up workdays that the salary parser discards.
        let mut names = |json: &str| -> std::result::Result<(), InvalidSettings> {
            let mut root = Reader(json);
            root.require('{')?;
            while !root.take('}') {
                let key = root.string()?;
                root.require(':')?;
                let value = root.value(0)?;
                if key == "days" {
                    let mut days = Reader(value);
                    days.require('[')?;
                    while !days.take(']') {
                        let mut day = Reader(days.value(0)?);
                        day.require('{')?;
                        while !day.take('}') {
                            let key = day.string()?;
                            day.require(':')?;
                            let value = day.value(0)?;
                            if key == "name" { chars.extend(Reader(value).string()?.chars()); }
                            if !day.take(',') { day.require('}')?; break; }
                        }
                        if !days.take(',') { days.require(']')?; break; }
                    }
                }
                if !root.take(',') { root.require('}')?; break; }
            }
            Ok(())
        };
        for json in [include_str!("../assets/holidays.json"), include_str!("../assets/holidays-jp.json")] {
            names(json).map_err(|_| Error::new(E_FAIL, "invalid built-in holidays"))?;
        }
        Ok(chars)
    }

    #[test]
    fn embedded_fonts_hold_every_character_of_the_interface_text() -> Result<()> {
        use niuma::salary::{DateTime, Settings};
        use niuma::widget::{Now, Pointer, Widget};
        let fonts = Fonts::new(AppLook::font_files())?;
        let (embedded, _loader) = Fonts::embedded(&fonts.dw, AppLook::font_files())?;
        // Each face must exist at its own weight, unsimulated, and say whether it has a character.
        let has = |family: PCWSTR, weight: i32, c: char| -> Result<bool> {
            // SAFETY: read-only DirectWrite queries on this test's collection, with local out-params.
            unsafe {
                let (mut index, mut exists) = (0, BOOL(0));
                embedded.FindFamilyName(family, &mut index, &mut exists)?;
                assert!(exists.as_bool(), "the family is embedded");
                let font = embedded.GetFontFamily(index)?.GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT(weight),
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )?;
                assert_eq!(font.GetWeight().0, weight, "the face of that weight is embedded");
                assert_eq!(font.GetSimulations(), DWRITE_FONT_SIMULATIONS_NONE);
                Ok(font.HasCharacter(c as u32)?.as_bool())
            }
        };
        let in_ui = |c: char| -> Result<bool> {
            let mut all = true;
            for weight in [400, 500, 600] {
                let here = has(w!("MiSans"), weight, c)?;
                // A number character in MiSans would never reach JetBrains Mono.
                assert!(!(here && numeric(c)), "MiSans {weight} must not hold {c:?}");
                all &= here || numeric(c);
            }
            Ok(all)
        };
        let in_mono = |c: char| -> Result<bool> {
            Ok(has(w!("JetBrains Mono NL"), 400, c)? && has(w!("JetBrains Mono NL"), 500, c)?)
        };
        let mut missing = String::new();

        // The fixed text in the sources: all of it in MiSans, the number characters and ASCII in JetBrains Mono.
        let chars = interface_chars()?;
        let coverage: std::collections::BTreeSet<char> = include_str!("../assets/interface-chars.txt").chars().collect();
        assert_eq!(chars, coverage, "regenerate interface-chars.txt with subset-fonts.py");
        for (column, language) in ["zh", "ja", "en"].into_iter().enumerate() {
            for (id, values) in niuma::strings::STRINGS {
                for c in values[column].chars() {
                    assert!(in_ui(c)?, "{language} {id}: missing {c:?}");
                }
            }
        }
        assert!(chars.contains(&'牛') && chars.contains(&'¥'), "the sources were read");
        for &c in &chars {
            if !in_ui(c)? || ((numeric(c) || c.is_ascii()) && !in_mono(c)?) {
                missing.push(c);
            }
        }

        // What the views actually draw, each text in the font it asks for.
        let mut now = Now {
            wall: DateTime::new(2026, 11, 10, 14, 0, 0.0),
            mono: 0.0,
        };
        for expanded in [false, true] {
            let settings = Settings {
                is_expanded: expanded,
                ..Default::default()
            };
            let mut widget = Widget::new(settings, crate::adapter::measure(Box::new(fonts.clone())), now);
            let mut scenes = vec![widget.scene(now)];
            for kind in [Pointer::Down, Pointer::Up] {
                widget.pointer(kind, 288.0, 27.0, now); // the gear: the settings page
            }
            now.mono += 1.0;
            widget.tick(now);
            scenes.push(widget.scene(now));
            for item in scenes.iter().flat_map(|s| &s.items) {
                if let Kind::Text { text, font, .. } = &item.kind {
                    for c in text.chars() {
                        let held = match font {
                            Font::Ui if numeric(c) => in_mono(c)?,
                            Font::Ui => in_ui(c)?,
                            Font::Mono => in_mono(c)?,
                            Font::Typed => true,
                        };
                        if !held {
                            missing.push_str(&format!("{c} ({:?}, {font:?}) ", item.id));
                        }
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "not in the embedded fonts, run tools/subset-fonts.py: {missing}"
        );
        Ok(())
    }

    #[test]
    fn window_size_matches_the_application() {
        assert_eq!(window_size(CONFIG, 1.0), (440, 616));
        assert_eq!(window_size(CONFIG, 1.5), (660, 924));
    }
}

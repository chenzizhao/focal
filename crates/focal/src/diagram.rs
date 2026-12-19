//! Diagrams drawn to SVG in Focal's palette (Vega and Vega-Lite).

use focal_core::blocks::DiagramLanguage;

/// The colors a diagram is drawn in, as `#rrggbb`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Palette {
    pub canvas: String,
    pub surface: String,
    pub text: String,
    pub line: String,
    /// Colors for chart series, such as pie slices.
    pub series: Vec<String>,
}

/// Draws `source`, written in `language`, as SVG in `palette`, or says why
/// it cannot.
pub fn render(
    language: DiagramLanguage,
    source: &str,
    palette: &Palette,
) -> Result<String, String> {
    let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match language {
        DiagramLanguage::Vega => crate::vega::draw(source, false),
        DiagramLanguage::VegaLite => crate::vega::draw(source, true),
    }))
    .unwrap_or_else(|_| Err(format!("{} could not draw this.", language.name())))?;
    Ok(recolor(&with_view_box(&drawn), palette))
}

/// Whether Focal can draw `language`; all supported diagram languages are built in.
pub const fn can_draw(_language: DiagramLanguage) -> bool {
    true
}

/// Whether `palette` is the dark appearance's, by its page color.
fn dark(palette: &Palette) -> bool {
    let channel = |at: usize| {
        u8::from_str_radix(palette.canvas.get(at..at + 2).unwrap_or("ff"), 16).unwrap_or(255)
    };
    u32::from(channel(1)) + u32::from(channel(3)) + u32::from(channel(5)) < 3 * 128
}

/// Gives an SVG with only a width and height a `viewBox`, so it scales.
fn with_view_box(svg: &str) -> String {
    let Some(tag) = root(svg) else {
        return svg.to_owned();
    };
    if attribute(tag, "viewBox").is_some() {
        return svg.to_owned();
    }
    let number =
        |name| attribute(tag, name).and_then(|v| v.trim_end_matches("px").parse::<f32>().ok());
    let (Some(width), Some(height)) = (number("width"), number("height")) else {
        return svg.to_owned();
    };
    let at = svg.find("<svg").map_or(0, |at| at + 4);
    format!(
        "{} viewBox=\"0 0 {width} {height}\"{}",
        &svg[..at],
        &svg[at..]
    )
}

/// A diagram drawn black on white, in `palette` instead: black becomes the
/// text color, white the page, text without a color the text color, and
/// fonts Focal's.
fn recolor(svg: &str, palette: &Palette) -> String {
    const BLACK: &[&str] = &[
        "#000000ff",
        "#000000",
        "rgb(0,0,0)",
        "rgb(0, 0, 0)",
        "black",
    ];
    const WHITE: &[&str] = &[
        "#ffffffff",
        "#ffffff",
        "rgb(255,255,255)",
        "rgb(255, 255, 255)",
        "white",
    ];
    let mut out = svg.to_owned();
    for (names, color) in [(BLACK, &palette.text), (WHITE, &palette.canvas)] {
        for name in names {
            out = replace_ignoring_case(&out, name, color);
        }
    }
    // Short hex forms, only as whole attribute or property values; on a dark
    // page, light grays (Vega's grid) become the line color too.
    let mut shorts = vec![("#000", &palette.text), ("#fff", &palette.canvas)];
    if dark(palette) {
        shorts.extend([("#ddd", &palette.line), ("#dddddd", &palette.line)]);
    }
    for (short, color) in shorts {
        for (before, after) in [("\"", "\""), (":", ";"), (":", "\""), (": ", ";")] {
            out = replace_ignoring_case(
                &out,
                &format!("{before}{short}{after}"),
                &format!("{before}{color}{after}"),
            );
        }
    }
    let monospace = out.contains("monospace") || out.contains("Mono");
    let font = if monospace {
        "iA Writer Mono S, Menlo, monospace"
    } else {
        "Helvetica Neue, Helvetica, Arial, sans-serif"
    };
    // Fonts named in class rules outrank the rule below; name ours there.
    for serif in ["Times New Roman", "Times, serif", "Times"] {
        out = out.replace(serif, font);
    }
    let style = format!(
        "<style>text{{fill:{};font-family:{font};}}</style>",
        palette.text
    );
    match out
        .find("<svg")
        .and_then(|at| out[at..].find('>').map(|end| at + end + 1))
    {
        Some(at) => format!("{}{style}{}", &out[..at], &out[at..]),
        None => out,
    }
}

fn replace_ignoring_case(text: &str, from: &str, to: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let from = from.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (found, _) in lower.match_indices(&from) {
        out.push_str(&text[at..found]);
        out.push_str(to);
        at = found + from.len();
    }
    out.push_str(&text[at..]);
    out
}

/// The root element `<svg …>` of `svg`.
fn root(svg: &str) -> Option<&str> {
    let start = svg.find("<svg")?;
    let end = start + svg[start..].find('>')?;
    Some(&svg[start..end])
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)? + key.len();
    Some(&tag[start..start + tag[start..].find('"')?])
}

/// The diagram's natural size, from its `viewBox`.
pub fn svg_size(svg: &str) -> Option<(f32, f32)> {
    let view = attribute(root(svg)?, "viewBox")?;
    let numbers: Vec<f32> = view
        .split([' ', ','])
        .filter(|n| !n.is_empty())
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    match numbers[..] {
        [_, _, width, height] if width > 0. && height > 0. => Some((width, height)),
        _ => None,
    }
}

/// `svg` with its root's size set to `width` × `height`, replacing a
/// relative size such as `width="100%"`.
pub fn with_size(svg: &str, width: f32, height: f32) -> String {
    let Some(start) = svg.find("<svg") else {
        return svg.to_owned();
    };
    let end = svg[start..].find('>').map_or(svg.len(), |end| start + end);
    let mut tag = svg[start + 4..end].to_owned();
    for name in ["width", "height"] {
        if let Some(value) = attribute(&tag, name) {
            let old = format!(" {name}=\"{value}\"");
            tag = tag.replacen(&old, "", 1);
        }
    }
    format!(
        "{}<svg width=\"{width}\" height=\"{height}\"{tag}{}",
        &svg[..start],
        &svg[end..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette() -> Palette {
        Palette {
            canvas: "#1b1b1b".into(),
            surface: "#262626".into(),
            text: "#e6e6e6".into(),
            line: "#9a9a9a".into(),
            series: vec!["#4a7fd6".into(), "#3f9a5a".into(), "#c9952e".into()],
        }
    }

    #[test]
    fn the_size_is_set_on_the_root() {
        let svg = r#"<svg id="d" width="100%" style="max-width: 120px;" viewBox="0 0 120 80" xmlns="http://www.w3.org/2000/svg"><rect width="5" height="5"/></svg>"#;
        assert_eq!(svg_size(svg), Some((120., 80.)));
        let sized = with_size(svg, 240., 160.);
        assert!(
            sized.starts_with(r#"<svg width="240" height="160" id="d""#),
            "{sized}"
        );
        assert!(
            sized.contains(r#"<rect width="5" height="5"/>"#),
            "inner sizes stay"
        );
    }

    #[test]
    fn recoloring_replaces_black_and_white_and_colors_text() {
        let svg = r##"<svg viewBox="0 0 10 10"><style>.a { stroke: black; fill: white; }</style><rect stroke="#000000ff" fill="#FFFFFF"/><path style="fill:rgb(0,0,0);stroke:#000"/><text>x</text></svg>"##;
        let out = recolor(svg, &palette()).to_lowercase();
        for gone in [
            "black",
            "white",
            "#000000",
            "#ffffff",
            "rgb(0,0,0)",
            "#000\"",
        ] {
            assert!(!out.contains(gone), "{gone} in {out}");
        }
        assert!(out.contains(&palette().text.to_lowercase()), "{out}");
        assert!(
            out.contains("text{fill:"),
            "text gets the text color: {out}"
        );
    }

    #[test]
    fn serif_fonts_become_focals() {
        let svg =
            r#"<svg viewBox="0 0 1 1"><style>.a14 { font-family: Times, serif; }</style></svg>"#;
        assert!(!recolor(svg, &palette()).contains("Times"));
    }

    #[test]
    fn light_grays_darken_on_a_dark_page() {
        let dark = Palette {
            canvas: "#1a1a1a".into(),
            surface: "#262626".into(),
            text: "#dadad7".into(),
            line: "#555555".into(),
            series: vec![],
        };
        let svg = r##"<svg viewBox="0 0 1 1"><path stroke="#ddd"/></svg>"##;
        assert!(recolor(svg, &dark).contains(r##"stroke="#555555""##));
        assert!(
            recolor(
                svg,
                &Palette {
                    canvas: "#ffffff".into(),
                    ..dark.clone()
                }
            )
            .contains(r##"stroke="#ddd""##),
            "kept in the light"
        );
    }

    #[test]
    fn vega_lite_charts_draw_in_the_palette() {
        let spec = r#"{"data":{"values":[{"a":"A","b":2},{"a":"B","b":5}]},"mark":"bar","encoding":{"x":{"field":"a","type":"nominal"},"y":{"field":"b","type":"quantitative"}}}"#;
        assert!(can_draw(DiagramLanguage::VegaLite));
        let svg = render(DiagramLanguage::VegaLite, spec, &palette()).unwrap();
        assert!(svg_size(&svg).is_some(), "{svg}");
        assert!(svg.contains("text{fill:"), "recolored");
    }
}

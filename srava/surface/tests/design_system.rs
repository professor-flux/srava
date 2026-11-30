//! `design-system.css` is `design-system.json` generated. A change to the
//! JSON fails here until the file is regenerated with
//! `UPDATE_DESIGN_SYSTEM=1 cargo test -p srava-surface --test design_system`.
//!
//! The JSON is shadcn's theme re-valued, so the file it generates is the
//! whole of how a design value reaches a page:
//!
//! - each primitive colour as `--ds-<family>-<step>`;
//! - each semantic colour as shadcn's own variable (`--background`,
//!   `--ring-error`), a `var()` of the primitive it names, once per mode;
//! - Tailwind's design namespaces, cleared and refilled from the JSON:
//!   colour, radius, shadow, the spacing unit, text sizes, weights and
//!   faces. A stock shadcn class then draws in the design system, and a
//!   value the JSON does not hold has no class.
//!
//! The desktop's appearance picks a colour's light or dark value; a subtree
//! marked `data-ds-mode="light"` or `"dark"` holds its mode whatever the
//! desktop's.

use serde_json::{Map, Value};
use std::fmt::Write;
use std::path::{Path, PathBuf};

fn design_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("app/src/design")
}

fn design_system() -> Value {
    let json = std::fs::read_to_string(design_dir().join("design-system.json"))
        .expect("design-system.json");
    serde_json::from_str(&json).expect("design-system.json is JSON")
}

fn obj<'a>(v: &'a Value, key: &str) -> &'a Map<String, Value> {
    v[key]
        .as_object()
        .unwrap_or_else(|| panic!("`{key}` is an object"))
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("{v} is a number"))
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("`{key}` is a string in {v}"))
}

/// A length in px, written without a trailing `.0`.
fn px(n: f64) -> String {
    format!("{n}px")
}

/// `color.primitive.neutral.25` → `--ds-neutral-25`. Every semantic colour
/// names a primitive; anything else is a reference the generator cannot
/// follow, and fails here rather than as a `var()` that reads nothing.
fn primitive_var(reference: &str) -> String {
    let rest = reference
        .strip_prefix("color.primitive.")
        .unwrap_or_else(|| panic!("{reference} is not a primitive colour"));
    format!("--ds-{}", rest.replace('.', "-"))
}

/// The JSON's spacing unit: each out-of-scale entry is keyed by its step
/// and valued in px (`"2.5": 10`), so every key is the value over one unit.
/// Every entry must agree on that unit.
fn spacing_unit(ds: &Value) -> f64 {
    let steps = obj(&ds["spacing"], "out-of-scale");
    let units: Vec<f64> = steps
        .iter()
        .map(|(step, value)| num(value) / step.parse::<f64>().expect("a step"))
        .collect();
    let unit = *units.first().expect("an out-of-scale step");
    assert!(
        units.iter().all(|u| (u - unit).abs() < 1e-9),
        "the out-of-scale steps disagree on the unit: {steps:?}"
    );
    unit
}

/// Tailwind's text sizes, each the JSON style that sets it.
const TEXT: [(&str, &str); 4] = [
    ("xs", "paragraph-mini/normal"),
    ("sm", "paragraph-small/normal"),
    ("base", "paragraph/normal"),
    ("lg", "paragraph-large/normal"),
];

/// Tailwind's name for a font weight.
fn weight_name(weight: u64) -> &'static str {
    match weight {
        100 => "thin",
        200 => "extralight",
        300 => "light",
        400 => "normal",
        500 => "medium",
        600 => "semibold",
        700 => "bold",
        800 => "extrabold",
        900 => "black",
        w => panic!("{w} is not a weight Tailwind names"),
    }
}

/// Tailwind's design namespaces, cleared so only the JSON's values exist.
/// Line height and letter spacing by name (`leading-snug`, `tracking-tight`)
/// are not cleared: stock shadcn writes them and the JSON holds none, so
/// G7 keeps them inside `components/ui/`. Whether the list is whole is G1's
/// to say, against the theme a page is built with.
const RESET: [&str; 12] = [
    "--color-*",
    "--spacing",
    "--spacing-*",
    "--font-*",
    "--text-*",
    "--text-shadow-*",
    "--font-weight-*",
    "--blur-*",
    "--radius-*",
    "--shadow-*",
    "--inset-shadow-*",
    "--drop-shadow-*",
];

fn generate(ds: &Value) -> String {
    let mut primitives = String::new();
    for (family, steps) in obj(&ds["color"], "primitive") {
        for (step, value) in steps.as_object().expect("a family") {
            let value = value.as_str().expect("a colour");
            let _ = writeln!(primitives, "  --ds-{family}-{step}: {value};");
        }
    }

    let (mut light, mut dark) = (String::new(), String::new());
    let semantic = obj(&ds["color"], "semantic");
    for (name, modes) in semantic {
        for (out, mode) in [(&mut light, "light"), (&mut dark, "dark")] {
            let reference = str_of(&modes[mode], "ref");
            let _ = writeln!(out, "  --{name}: var({});", primitive_var(reference));
        }
    }

    // Colour is inline: a utility carries `var(--background)`, resolved where
    // it is used, so a `data-ds-mode` subtree keeps its own.
    let mut colour = String::new();
    for name in semantic.keys() {
        let _ = writeln!(colour, "  --color-{name}: var(--{name});");
    }

    // The rest are values, not references, and stay real variables: stock
    // shadcn reads some itself (`var(--radius-md)`).
    let mut theme = String::new();
    for ns in RESET {
        let _ = writeln!(theme, "  {ns}: initial;");
    }

    theme.push_str("\n  /* radius */\n");
    for (name, value) in obj(ds, "radius") {
        // `none` and `full` are Tailwind's own words; an out-of-scale corner
        // has no Tailwind name.
        if let Some(n) = value.as_f64()
            && name != "none"
            && name != "full"
        {
            let _ = writeln!(theme, "  --radius-{name}: {};", px(n));
        }
    }

    theme.push_str("\n  /* shadow */\n");
    for (name, shadow) in obj(ds, "shadow") {
        let _ = writeln!(theme, "  --shadow-{name}: {};", str_of(shadow, "css"));
    }

    theme.push_str("\n  /* spacing: every step a multiple of the unit */\n");
    let _ = writeln!(theme, "  --spacing: {};", px(spacing_unit(ds)));

    theme.push_str("\n  /* type */\n");
    let typography = &ds["typography"];
    let faces = obj(typography, "fontFamily");
    for (tw, face, generic) in [
        ("sans", "sans", "sans-serif"),
        ("heading", "headings", "sans-serif"),
        ("mono", "monospace", "monospace"),
    ] {
        let family = faces[face].as_str().expect("a face");
        let _ = writeln!(theme, "  --font-{tw}: \"{family}\", {generic};");
    }
    let styles = obj(typography, "styles");
    for (tw, style) in TEXT {
        let s = &styles
            .get(style)
            .unwrap_or_else(|| panic!("{style} is not a text style"));
        let _ = writeln!(theme, "  --text-{tw}: {};", px(num(&s["fontSize"])));
        let _ = writeln!(
            theme,
            "  --text-{tw}--line-height: {};",
            px(num(&s["lineHeight"]))
        );
        let _ = writeln!(
            theme,
            "  --text-{tw}--letter-spacing: {};",
            px(num(&s["letterSpacing"]))
        );
    }
    for weight in obj(typography, "fontWeight").values() {
        let w = weight.as_u64().expect("a whole weight");
        let _ = writeln!(theme, "  --font-weight-{}: {w};", weight_name(w));
    }

    // shadcn's components compute some corners from `--radius`, which its
    // own theme sets as `radius-lg`.
    let radius = px(num(&ds["radius"]["lg"]));

    format!(
        "/* Generated from design-system.json.\n \
         * Do not edit: UPDATE_DESIGN_SYSTEM=1 cargo test -p srava-surface --test design_system */\n\n\
         :root {{\n{primitives}  --radius: {radius};\n}}\n\n\
         :root,\n[data-ds-mode=\"light\"] {{\n{light}}}\n\n\
         @media (prefers-color-scheme: dark) {{\n  :root {{\n{}  }}\n}}\n\n\
         [data-ds-mode=\"dark\"] {{\n{dark}}}\n\n\
         @theme {{\n{theme}}}\n\n\
         @theme inline {{\n{colour}}}\n",
        dark.replace("  --", "    --")
    )
}

#[test]
fn design_system_css_is_what_the_json_generates() {
    let fresh = generate(&design_system());
    let committed = design_dir().join("design-system.css");
    if std::env::var_os("UPDATE_DESIGN_SYSTEM").is_some() {
        std::fs::write(&committed, &fresh).expect("design-system.css written");
        return;
    }
    let have = std::fs::read_to_string(&committed).unwrap_or_default();
    assert!(
        fresh == have,
        "app/src/design/design-system.css is stale: run \
         UPDATE_DESIGN_SYSTEM=1 cargo test -p srava-surface --test design_system"
    );
}

/// Every semantic colour, in both modes, names a primitive that exists, and
/// carries that primitive's value — so the JSON's resolved value and its
/// reference cannot disagree in silence.
#[test]
fn every_semantic_colour_names_a_primitive_it_matches() {
    let ds = design_system();
    let primitive = obj(&ds["color"], "primitive");
    let mut wrong = Vec::new();
    for (name, modes) in obj(&ds["color"], "semantic") {
        for mode in ["light", "dark"] {
            let reference = str_of(&modes[mode], "ref");
            let value = str_of(&modes[mode], "value");
            let found = reference
                .strip_prefix("color.primitive.")
                .and_then(|r| r.split_once('.'))
                .and_then(|(family, step)| primitive.get(family)?.get(step)?.as_str());
            if found != Some(value) {
                wrong.push(format!(
                    "{name}.{mode}: {reference} is {found:?}, not {value}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// shadcn's components read these variables; a JSON without one would draw
/// a stock component in no colour at all.
#[test]
fn the_json_holds_every_variable_shadcn_reads() {
    let ds = design_system();
    let semantic = obj(&ds["color"], "semantic");
    let missing: Vec<&str> = [
        "background",
        "foreground",
        "card",
        "card-foreground",
        "popover",
        "popover-foreground",
        "primary",
        "primary-foreground",
        "secondary",
        "secondary-foreground",
        "muted",
        "muted-foreground",
        "accent",
        "accent-foreground",
        "destructive",
        "border",
        "input",
        "ring",
    ]
    .into_iter()
    .filter(|n| !semantic.contains_key(*n))
    .collect();
    assert!(missing.is_empty(), "the JSON lacks {missing:?}");
}

#[test]
fn the_spacing_unit_is_what_every_out_of_scale_step_agrees_on() {
    assert!((spacing_unit(&design_system()) - 4.0).abs() < f64::EPSILON);
}

/// Every named length is a whole number of half-units, so each has a
/// Tailwind step (`0.5`, `3`): no named length is off the grid.
#[test]
fn every_named_length_is_on_the_grid() {
    let ds = design_system();
    let unit = spacing_unit(&ds);
    let off: Vec<String> = obj(&ds, "spacing")
        .iter()
        .filter_map(|(name, v)| v.as_f64().map(|n| (name, n)))
        .filter(|(_, n)| (n / (unit / 2.0)).fract() != 0.0)
        .map(|(name, n)| format!("{name} = {n}"))
        .collect();
    assert!(off.is_empty(), "{off:?}");
}

/// The design namespaces hold the JSON's values and nothing else: each is
/// cleared before the generated values, so a stock Tailwind value
/// (`bg-red-500`) has no class. Motion, breakpoints and containers are not
/// design values and are left as Tailwind's.
#[test]
fn the_design_namespaces_hold_the_jsons_values_alone() {
    let css = generate(&design_system());
    for ns in RESET {
        assert!(
            css.contains(&format!("  {ns}: initial;\n")),
            "{ns} is not reset"
        );
    }
    assert!(
        !css.contains("--animate-*: initial"),
        "motion is not a design value"
    );
    for line in [
        "  --color-ring-error: var(--ring-error);\n",
        "  --background: var(--ds-neutral-25);\n",
        "  --spacing: 4px;\n",
        "  --text-sm: 14px;\n",
        "  --text-sm--line-height: 20px;\n",
        "  --radius-md: 6px;\n",
        "  --font-weight-semibold: 600;\n",
        "  --font-mono: \"Geist Mono\", monospace;\n",
    ] {
        assert!(css.contains(line), "missing {line:?}");
    }
}

/// A shared length's value, as `export_tokens` writes it: `  --name: Npx;`.
fn shared_length(css: &str, name: &str) -> f64 {
    let needle = format!("  --{name}: ");
    let line = css
        .lines()
        .find(|l| l.starts_with(&needle))
        .unwrap_or_else(|| panic!("--{name} is not shared"));
    line[needle.len()..]
        .trim_end_matches("px;")
        .parse()
        .unwrap_or_else(|_| panic!("--{name} is not a length: {line}"))
}

/// The shadow a painted panel draws (`shadow-xl`, `components/srava/panel.tsx`).
const PANEL_SHADOW: &str = "xl";

/// How far a shadow reaches past a side: its widest layer's blur and spread,
/// and its offset that way (`x` beside, `y` below).
fn reach(ds: &Value, shadow: &str, offset: &str) -> f64 {
    ds["shadow"][shadow]["layers"]
        .as_array()
        .unwrap_or_else(|| panic!("{shadow} is not a shadow"))
        .iter()
        .map(|l| num(&l["blur"]) + num(&l["spread"]) + num(&l[offset]).abs())
        .fold(0.0, f64::max)
}

/// The room a window holds beside and below a painted panel is the reach of
/// the panel's shadow. A re-export that grows it fails here — not as a
/// shadow the window cuts off.
#[test]
fn the_shadow_room_is_the_panel_shadows_reach() {
    let ds = design_system();
    let css = srava_surface::export_tokens();
    for (name, offset) in [("shadow-side", "x"), ("shadow-below", "y")] {
        let (room, reach) = (shared_length(&css, name), reach(&ds, PANEL_SHADOW, offset));
        assert!(
            (room - reach).abs() < f64::EPSILON,
            "--{name} is {room}, but the shadow reaches {reach}"
        );
    }
}

/// The panel draws the shadow the room is held for: `panel.tsx` writes
/// `shadow-xl`, so a panel given another shadow fails here rather than as
/// a shadow its window cuts off.
#[test]
fn the_panel_draws_the_shadow_its_room_is_held_for() {
    let panel = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("app/src/components/srava/panel.tsx"),
    )
    .expect("panel.tsx");
    let class = format!("shadow-{PANEL_SHADOW}");
    let shadows: Vec<&str> = panel
        .split(|c: char| c.is_whitespace() || c == '"')
        .filter(|w| w.starts_with("shadow-"))
        .collect();
    assert_eq!(
        shadows,
        [class.as_str()],
        "the panel's shadows: {shadows:?}"
    );
}

/// The JSON's body face is its sans face: `font-sans`, which the body is
/// set in, is the only face the generator gives running text.
#[test]
fn the_body_face_is_the_sans_face() {
    let ds = design_system();
    let faces = &ds["typography"]["fontFamily"];
    assert_eq!(
        faces["body"], faces["sans"],
        "the body face is not font-sans"
    );
}

/// A colour as CSS writes it in the JSON's shadows: `#0000000d` is
/// `rgb(0 0 0 / 0.05)`, its alpha to two places.
fn shadow_colour(hex: &str) -> String {
    let h = hex.trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).expect("a hex byte");
    let alpha = format!("{:.2}", f64::from(byte(6)) / 255.0);
    let alpha = alpha.trim_end_matches('0').trim_end_matches('.');
    format!("rgb({} {} {} / {alpha})", byte(0), byte(2), byte(4))
}

/// Each shadow's `css`, which the theme takes, is its `layers`, which the
/// room is measured by: the two cannot disagree in silence.
#[test]
fn every_shadows_css_is_its_layers() {
    let ds = design_system();
    let mut wrong = Vec::new();
    for (name, shadow) in obj(&ds, "shadow") {
        let layers: Vec<String> = shadow["layers"]
            .as_array()
            .expect("layers")
            .iter()
            .map(|l| {
                format!(
                    "{} {} {} {} {}",
                    px(num(&l["x"])),
                    px(num(&l["y"])),
                    px(num(&l["blur"])),
                    px(num(&l["spread"])),
                    shadow_colour(str_of(l, "color"))
                )
            })
            .collect();
        let css = str_of(shadow, "css");
        if layers.join(", ") != css {
            wrong.push(format!("{name}: {css} is not {}", layers.join(", ")));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

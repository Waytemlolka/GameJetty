//! Deterministic illustrated posters for the offline UI fixture.
//! Rebuild with cargo run --release --example demo_art.
use image::{ExtendedColorType, codecs::jpeg::JpegEncoder};
use resvg::{tiny_skia, usvg};
use std::{fmt::Write as _, fs, io, path::Path};

macro_rules! game {
    ($id:literal,$name:literal,$($rest:expr),*) => {
        ($id as u32, $name)
    };
}
const TITLES: [(u32, &str); 24] = include!("../src/fixture.rs");

// Sky, horizon, glow, midground, deep foreground.
const COLORS: [[&str; 5]; 24] = [
    ["13223b", "b9dbe0", "fff0d6", "477082", "101d30"],
    ["a02c20", "ff9e4b", "ffedb4", "b53c23", "1b161d"],
    ["1e2331", "825344", "e9a364", "594237", "100f15"],
    ["162f48", "527da7", "ffe196", "264d65", "0b192c"],
    ["211d1e", "ebb584", "ffefbd", "905645", "2d1f24"],
    ["681914", "e65a34", "ffc787", "941f21", "271317"],
    ["384152", "eeb699", "fff0cb", "946457", "1f2531"],
    ["2c485b", "b7d4cb", "ffb771", "537b87", "122131"],
    ["081527", "215878", "c7f5ff", "236187", "0a1730"],
    ["404a50", "f9986e", "ffdcbc", "ad5741", "221f25"],
    ["2c2525", "ae5342", "f6ca7e", "874634", "170f1b"],
    ["232c48", "81b8cb", "ede1c5", "394968", "141c2c"],
    ["982d29", "f0a768", "f8ecd5", "983a2c", "2d2226"],
    ["312e40", "e38d8c", "f5e1b8", "9b5961", "211c2b"],
    ["162c35", "49877e", "fff0cb", "366760", "0b1c21"],
    ["182633", "9cb6ba", "fcbd84", "355462", "141d2a"],
    ["452321", "d64c32", "ffd783", "962418", "200e13"],
    ["2b2c33", "d7b897", "ffefd0", "6f6354", "181a1b"],
    ["383335", "e8c378", "fff0ca", "826445", "252022"],
    ["111821", "497083", "fff4bd", "244967", "0a1623"],
    ["64332e", "dd8753", "f9d79c", "904432", "2a1414"],
    ["023c50", "c1cbbf", "fcf5e2", "3a6e77", "0c2637"],
    ["16253a", "708fb5", "f2d5a5", "334964", "111c30"],
    ["6e2d29", "eda176", "f9ded0", "9f4b39", "32171b"],
];

fn next(seed: &mut u32, max: u32) -> i32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    ((*seed >> 8) % max) as i32
}
fn scene(index: usize) -> String {
    let [sky, air, sun, mid, ink] = COLORS[index];
    let mut seed = 987 + index as u32 * 2003;
    let mut svg = format!(
        r##"
<defs>
<linearGradient id="sky" x2="0" y2="100%"><stop stop-color="#{sky}"/><stop offset="1" stop-color="#{air}"/></linearGradient>
<linearGradient id="night" x2="0" y2="100%"><stop stop-color="#{ink}" stop-opacity="0"/><stop offset="1" stop-color="#{ink}"/></linearGradient>
<linearGradient id="planet" x1="0" y1="0" x2="60%" y2="100%"><stop stop-color="#{sun}"/><stop offset=".37" stop-color="#{mid}"/><stop offset="1" stop-color="#{ink}"/></linearGradient>
</defs>
<rect x="-920" y="-30" width="2000" height="590" fill="url(#sky)"/>
"##
    );
    for _ in 0..210 {
        let x = next(&mut seed, 1120) - 680;
        let y = next(&mut seed, 240);
        let r = 0.35 + next(&mut seed, 90) as f32 / 100.;
        write!(
            svg,
            r##"<circle cx="{x}" cy="{y}" r="{r}" fill="#{sun}" opacity=".57"/>"##
        )
        .unwrap();
    }
    let sx = 76 + next(&mut seed, 153);
    let sy = 138 + next(&mut seed, 44);
    if index % 6 != 2 {
        let r = 45 + next(&mut seed, 37);
        write!(
            svg,
            r##"<circle cx="{sx}" cy="{sy}" r="{r}" fill="#{sun}"/>"##
        )
        .unwrap();
        for j in 1..=4 {
            let rad = r + j * 7;
            write!(svg,r##"<circle cx="{sx}" cy="{sy}" r="{rad}" fill="none" stroke="#{sun}" opacity=".28" stroke-width=".6"/>"##).unwrap();
        }
    }
    match index % 6 {
        0 => {
            // Glaciated ridgeline and a small summit marker.
            for k in 0..3 {
                let base = 236 + k * 45;
                let mut x = -730;
                while x < 540 {
                    let h = base - 57 - next(&mut seed, 85);
                    let w = 48 + next(&mut seed, 98);
                    let b = base + 54;
                    let snow = if k == 2 { mid } else { sun };
                    let shadow = if k == 0 { mid } else { ink };
                    let peak = x + w;
                    let opacity = [0.6, 0.8, 1.][k as usize];
                    write!(svg,r##"<g transform="translate({peak} {h})" opacity="{opacity}"><path fill="#{shadow}" d="M-205 {} 0 0 218 {}Z"/><path fill="#{snow}" opacity=".85" d="M0 0 -18 48 -22 38 -53 75 -58 70 -100 105Z"/></g>"##,b-h,b-h).unwrap();
                    x += w;
                }
            }
            write!(svg,r##"<path d="M-690 316 Q-210 251 65 298 L190 269 330 302 600 264 V500H-690Z" fill="#{ink}"/><path d="M188 272V234" stroke="#{sun}" stroke-width="2"/><path d="M189 235l21 8-21 4Z" fill="#{sun}"/>"##).unwrap();
        }
        1 => {
            // Night drive with receding lane markers and street lights.
            write!(svg,r##"<path fill="#{mid}" d="M-730 202H550V460H-730Z"/><path fill="#{ink}" d="M134 202h32L575 456H-266Z"/>"##).unwrap();
            for side in [-1, 1] {
                write!(svg,r##"<g transform="translate(150 202) scale({side} 1)"><path d="M26 0 450 250" stroke="#{sun}" fill="none" stroke-width="2"/>"##).unwrap();
                for d in [5, 11, 22, 43, 78, 130, 214] {
                    let x = d * 2;
                    let h = (d as f32 * 1.36) as i32 + 8;
                    write!(svg,r##"<path d="M{x} {d}v-{h}h-{}" stroke="#{ink}" stroke-width="{}" fill="none"/><path d="M{x} {}h-{}" stroke="#{sun}" stroke-width="{}"/><path d="M{} {d}l{} {}" stroke="#{sun}" stroke-width="{}"/>"##,d/3,(d/26+1),d-h,d/4+1,d/32+1,d*3/4,d/4,d/3,d/22+1).unwrap();
                }
                svg.push_str("</g>");
            }
            write!(svg,r##"<g transform="translate(149 238)"><ellipse ry="8" rx="45" cy="21" fill="#000" opacity=".62"/><path d="M-36 17 -38 4 -29 1 -21-10 21-10 29 1 38 4 36 17 30 17 30 22 17 22 17 17H-17v5H-30v-5Z" fill="#{ink}" stroke="#{mid}"/><path d="M-21 -1l4-6h34l4 6Z" fill="#{air}"/><path d="M-34 7H-12M12 7H34" stroke="#ff633c" stroke-width="4"/><path d="M-32 7H-13M13 7H32" stroke="#{sun}"/></g>"##).unwrap();
        }
        2 => {
            // Orbital transfer and eclipse.
            write!(svg,r##"<circle cx="150" cy="190" r="104" fill="url(#planet)" stroke="#{sun}" stroke-width="1"/><g transform="rotate(-23 150 189)" fill="none" stroke="#{sun}"><path d="M43 166C-115 227 440 225 257 167" stroke-width="9" opacity=".87"/><path d="M39 163C-157 241 485 236 263 162" stroke-width="1"/><ellipse cx="149" cy="192" rx="234" ry="133" opacity=".62"/></g><circle cx="{sx}" cy="80" r="18" fill="url(#planet)"/><circle cx="244" cy="284" r="24" fill="url(#planet)"/>"##).unwrap();
            for j in 0..10 {
                let x = next(&mut seed, 960) - 670;
                let y = next(&mut seed, 220) + 45;
                write!(svg,r##"<path d="M{x} {y}l{} -24" stroke="#{sun}" opacity=".55" stroke-width=".7"/>"##,40+j*2).unwrap();
            }
        }
        3 => {
            // Beacon and ocean.
            write!(
                svg,
                r##"<rect x="-780" y="221" width="1600" height="290" fill="#{mid}"/>"##
            )
            .unwrap();
            for j in 0..195 {
                let x = next(&mut seed, 1120) - 690;
                let y = 221 + next(&mut seed, 170);
                let width = next(&mut seed, 75) + 5;
                let fill = if j % 3 == 0 { ink } else { air };
                write!(svg,r##"<path d="M{x} {y}h{width}" stroke="#{fill}" stroke-width="1.5" opacity=".54"/>"##).unwrap();
            }
            write!(svg,r##"<path d="M-50 234 68 206 130 237 191 251 227 276 318 298 340 480H-50Z" fill="#{ink}"/><path d="M73 122 468 9 470 101Z" fill="#{sun}" opacity=".36"/><g transform="translate(73 123)"><path d="M-18 97 -10 8 -15 5 -10-4 -9-16 0-23 9-16 10-4 15 5 10 8 19 97Z" fill="#{ink}"/><path d="M7 10 15 97 0 97 0 10Z" fill="#{sun}" opacity=".66"/><rect x="-7" y="-13" width="14" height="11" fill="#{sun}"/><path d="M0 -23v-13" stroke="#{ink}" stroke-width="2"/></g><path d="M159 98q7-5 12 0 3-7 12-7M204 118q6-5 10 0 2-6 10-5" stroke="#{ink}" fill="none" stroke-width="2"/>"##).unwrap();
        }
        4 => {
            // Block city.
            for layer in 0..3 {
                let mut x = -690;
                while x < 510 {
                    let w = next(&mut seed, 41) + 16;
                    let h = 101 + layer * 60 + next(&mut seed, 132);
                    let color = if layer == 0 { mid } else { ink };
                    let opacity = [0.78, 0.84, 1.][layer as usize];
                    write!(svg,r##"<g transform="translate({x} {h})" opacity="{opacity}"><rect width="{w}" height="375" fill="#{color}"/><path d="M5 0v-18" stroke="#{color}" stroke-width="2"/>"##).unwrap();
                    for j in 1..16 {
                        if next(&mut seed, 4) == 0 {
                            write!(svg,r##"<rect x="4" y="{}" width="{}" height="2" fill="#{sun}" opacity=".55"/>"##,j*7,w/3).unwrap();
                        }
                    }
                    svg.push_str("</g>");
                    x += w + next(&mut seed, 8);
                }
            }
            write!(svg,r##"<path d="M-200 122 203 103" stroke="#{sun}" opacity=".5"/><path d="M192 103 179 82 187 83 206 100 230 101 232 103 205 106 187 125 178 125 192 106 171 108 163 113 167 104 163 95 172 101Z" fill="#{ink}"/>"##).unwrap();
        }
        _ => {
            // Desert plateau with a small wanderer.
            write!(svg,r##"<path d="M-770 179H-290L-226 223 -175 196 0 216 75 186 166 232 212 203 274 210 446 160H568V470H-770Z" fill="#{mid}" opacity=".51"/><path d="M-405 302Q-79 147 260 271T580 244V470H-405Z" fill="#{mid}"/><path d="M-229 82H-28L4 105 36 110 50 217 98 277 16 243 -223 231Z M366 119 257 104 244 150 232 149 212 245 356 209Z" fill="#{ink}"/><path d="M-700 282Q-390 171 -119 268T271 278L430 227 540 286V480H-700Z" fill="#{ink}"/><path d="M0 334Q189 261 301 325L300 412H-30Z" fill="#{ink}"/><g transform="translate(149 281)"><circle cy="-10" r="5" fill="#{ink}"/><path d="M-4-4H3L10 19H4L5 32H1L-1 19 -6 31H-10L-7 19H-15Z" fill="#{ink}"/><path d="M-6-4Q-20-10 -40 -3L-24-3 -5 1Z" fill="#{sun}"/></g>"##).unwrap();
        }
    }
    write!(
        svg,
        r##"<rect x="-800" y="255" width="1740" height="194" fill="url(#night)"/>"##
    )
    .unwrap();
    svg
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut opt = usvg::Options {
        font_family: "Geist".into(),
        ..Default::default()
    };
    opt.fontdb_mut()
        .load_font_data(include_bytes!("../assets/geist-700.ttf").to_vec());
    let out = Path::new("assets/demo");
    fs::create_dir_all(out)?;
    for (i, (id, name)) in TITLES.iter().enumerate() {
        let scene = scene(i);
        let title = name.to_uppercase();
        let size = (379 / title.len()).min(44);
        let text = format!(
            r##"<g font-family="Geist" fill="#fff9ee" font-weight="700" text-anchor="middle">
            <text x="150" y="382" font-size="{size}" letter-spacing="-0.6">{title}</text>
            <path d="M67 408h31m104 0h31" stroke="#fff9ee" opacity=".6" stroke-width=".8"/>
            <text x="150" y="411" font-size="8" letter-spacing="2.2">JETTY / {:02}</text>
        </g>"##,
            i + 1
        );
        for (role, w, h, view) in [
            ("cover", 300, 450, "0 0 300 450"),
            ("head", 320, 150, "-170 60 640 300"),
            ("hero", 1050, 339, "-623 52 1050 339"),
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{view}">{scene}{}</svg>"#,
                if role == "cover" { &text } else { "" }
            );
            let tree = usvg::Tree::from_str(&svg, &opt)?;
            let mut canvas = tiny_skia::Pixmap::new(w, h).unwrap();
            resvg::render(&tree, tiny_skia::Transform::default(), &mut canvas.as_mut());
            let mut seed = *id;
            let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
            for pixel in canvas.data().as_chunks::<4>().0 {
                let grain = (next(&mut seed, 10) - 5) as i8;
                rgb.extend(
                    pixel[..3]
                        .iter()
                        .map(|channel| channel.saturating_add_signed(grain)),
                );
            }
            let file = io::BufWriter::new(fs::File::create(out.join(format!("{id}-{role}.jpg")))?);
            JpegEncoder::new_with_quality(file, 89).encode(&rgb, w, h, ExtendedColorType::Rgb8)?;
        }
    }
    Ok(())
}

use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont, VariableFont};
use anyhow::{anyhow, ensure, Result};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

/// One weight instance of a typeface. MiSans ships as a variable font, so
/// every UI weight is the same file with a different `wght` coordinate.
pub struct Face {
    pub(crate) font: FontRef<'static>,
    upem: f32,
    height: f32,
    /// What drawing text in the face has worked out, kept: outlining a
    /// glyph of a variable font, its points moved for the weight, and
    /// rasterizing it cost more than all else a page draws.
    known: RefCell<Known>,
}

/// A glyph's ink: coverage from 0 to 255 for each pixel of a `w` × `h`
/// box whose top-left corner lies (`x`, `y`) from the whole pixel holding
/// the pen position.
pub(crate) struct Ink {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub cov: Vec<u8>,
}

/// Glyphs are drawn this many positions to a pixel each way, and their
/// ink kept for each.
pub(crate) const SUBPIXELS: f32 = 4.0;

/// So many glyph inks at the most are kept; past that, they are drawn
/// anew.
const GLYPHS_KEPT: usize = 16_384;

#[derive(Default)]
struct Known {
    /// Each character's glyph and advance, unscaled.
    chars: HashMap<char, (GlyphId, f32)>,
    /// The reference ideograph's ink extent at each em size.
    inks: HashMap<u32, (f32, f32)>,
    /// Each glyph's ink at each size and position within a pixel; nothing
    /// for a glyph without an outline.
    glyphs: HashMap<(u16, u32, u8, u8), Option<Rc<Ink>>>,
}

impl Face {
    /// Parse and set a weight on borrowed bytes just to prove the drawing
    /// library accepts them; the result is not kept.
    fn new_from_borrowed(data: &[u8], index: u32, weight: f32) -> Result<()> {
        let mut font = FontRef::try_from_slice_and_index(data, index).map_err(|e| anyhow!("parse font: {e}"))?;
        font.set_variation(b"wght", weight);
        font.units_per_em().ok_or_else(|| anyhow!("font has no units-per-em"))?;
        Ok(())
    }

    fn new(data: &'static [u8], index: u32, weight: f32) -> Result<Self> {
        let mut font =
            FontRef::try_from_slice_and_index(data, index).map_err(|e| anyhow!("parse font: {e}"))?;
        font.set_variation(b"wght", weight);
        let upem = font.units_per_em().ok_or_else(|| anyhow!("font has no units-per-em"))?;
        let height = font.height_unscaled();
        Ok(Face { font, upem, height, known: RefCell::new(Known::default()) })
    }

    /// The glyph for `ch`, and how far it advances the pen at `scale`.
    pub(crate) fn glyph(&self, ch: char, scale: PxScale) -> (GlyphId, f32) {
        let (id, advance) = *self.known.borrow_mut().chars.entry(ch).or_insert_with(|| {
            let id = self.font.glyph_id(ch);
            (id, self.font.h_advance_unscaled(id))
        });
        (id, advance * scale.x / self.height)
    }

    /// The ink of glyph `id` at `scale`, drawn `qx` and `qy` quarters of a
    /// pixel right of and below a whole pixel.
    pub(crate) fn ink_of(&self, id: GlyphId, scale: PxScale, qx: u8, qy: u8) -> Option<Rc<Ink>> {
        let key = (id.0, scale.x.to_bits(), qx, qy);
        if let Some(ink) = self.known.borrow().glyphs.get(&key) {
            return ink.clone();
        }
        let ink = self.ink_of_uncached(id, scale, qx, qy);
        let mut known = self.known.borrow_mut();
        if known.glyphs.len() >= GLYPHS_KEPT {
            known.glyphs.clear();
        }
        known.glyphs.insert(key, ink.clone());
        ink
    }

    /// [`Self::ink_of`] without what it keeps: the glyph's outline filled
    /// into a box as wide and as tall as its ink.
    fn ink_of_uncached(&self, id: GlyphId, scale: PxScale, qx: u8, qy: u8) -> Option<Rc<Ink>> {
        let at = ab_glyph::point(qx as f32 / SUBPIXELS, qy as f32 / SUBPIXELS);
        let outline = self.font.outline(id)?;
        let factor = self.font.as_scaled(scale).scale_factor();
        let b = outline.px_bounds(factor, at);
        let (w, h) = (b.width() as u32, b.height() as u32);
        if w == 0 || h == 0 {
            return Some(Rc::new(Ink { x: b.min.x as i32, y: b.min.y as i32, w, h, cov: Vec::new() }));
        }
        // ab_glyph's own `draw` rasterises into a box exactly as wide as the
        // ink, and its rasterizer writes a pixel's coverage to the flat
        // array by index: a line that reaches past the box's left edge, by
        // a rounding of its position, has a negative column, and the index
        // that comes to is the end of the row above rather than one to
        // leave out. That row's end then carries coverage it never drew,
        // which fills the glyph's whole box in for the quarter of a pixel
        // where it happens. So the outline is filled here instead, into a
        // box with spare columns on both sides for whatever reaches past
        // either edge, and only the ink's own columns are kept.
        const SPARE: usize = 2;
        let span = w as usize + SPARE * 2;
        let mut raster = ab_glyph_rasterizer::Rasterizer::new(span, h as usize);
        let offset = at - b.min + ab_glyph::point(SPARE as f32, 0.0);
        let up = |p: &ab_glyph::Point| ab_glyph::point(p.x * factor.horizontal, p.y * -factor.vertical) + offset;
        for curve in &outline.curves {
            match *curve {
                ab_glyph::OutlineCurve::Line(p0, p1) => raster.draw_line(up(&p0), up(&p1)),
                ab_glyph::OutlineCurve::Quad(p0, p1, p2) => raster.draw_quad(up(&p0), up(&p1), up(&p2)),
                ab_glyph::OutlineCurve::Cubic(p0, p1, p2, p3) => raster.draw_cubic(up(&p0), up(&p1), up(&p2), up(&p3)),
            }
        }
        let mut cov = vec![0u8; (w * h) as usize];
        raster.for_each_pixel(|index, coverage| {
            let (x, y) = (index % span, index / span);
            if x >= SPARE && x < SPARE + w as usize {
                cov[y * w as usize + (x - SPARE)] = (coverage.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        });
        Some(Rc::new(Ink { x: b.min.x as i32, y: b.min.y as i32, w, h, cov }))
    }

    /// ab_glyph scales by ascent-minus-descent; the UI sizes text by the em,
    /// the same way Android `sp` values are defined.
    pub fn scale(&self, em_px: f32) -> PxScale {
        PxScale::from(em_px * self.height / self.upem)
    }

    /// Whether the typeface draws `ch` itself.
    pub fn has(&self, ch: char) -> bool {
        self.font.glyph_id(ch).0 != 0
    }

    /// Vertical ink extent of the reference ideograph 「中」 relative to the
    /// baseline (negative is above). Rows centre text on this, as the stock
    /// settings do. A typeface that has no 中, such as one with Latin,
    /// Cyrillic and Vietnamese letters alone, takes the box 中 has in MiSans
    /// in proportion to its own capital height, so its text sits in a row
    /// where MiSans's Latin text does.
    pub fn ink(&self, em_px: f32) -> (f32, f32) {
        if let Some(&ink) = self.known.borrow().inks.get(&em_px.to_bits()) {
            return ink;
        }
        let ink = if self.has('中') {
            self.bounds('中', em_px)
        } else {
            let cap = self.cap(em_px);
            (-cap * IDEOGRAPH_TOP_PER_CAP, cap * IDEOGRAPH_BOTTOM_PER_CAP)
        };
        self.known.borrow_mut().inks.insert(em_px.to_bits(), ink);
        ink
    }

    /// The line text is set on, above and below the baseline (negative is
    /// above): the face's ascent and descent, which a text field's cursor
    /// spans.
    pub fn line(&self, em_px: f32) -> (f32, f32) {
        let k = em_px / self.upem;
        (-self.font.ascent_unscaled() * k, -self.font.descent_unscaled() * k)
    }

    /// Height of a capital letter above the baseline, for Latin lettering
    /// placed by its cap line.
    pub fn cap(&self, em_px: f32) -> f32 {
        -self.bounds('H', em_px).0
    }

    /// Where the ink of `text` set at `em_px` starts and ends along the
    /// line, from where the pen starts: its glyphs' leftmost ink and their
    /// rightmost, from their outlines, unrounded. The pen moves as a run of
    /// text is drawn, kerning and all.
    pub fn ink_span(&self, text: &str, em_px: f32) -> (f32, f32) {
        let scale = self.scale(em_px);
        let scaled = self.font.as_scaled(scale);
        let k = em_px / self.upem;
        let (mut pen, mut prev, mut span) = (0.0, None, (f32::MAX, f32::MIN));
        for ch in text.chars() {
            let (id, advance) = self.glyph(ch, scale);
            if let Some(p) = prev {
                pen += scaled.kern(p, id);
            }
            if let Some(o) = self.font.outline(id) {
                span = (span.0.min(pen + o.bounds.min.x * k), span.1.max(pen + o.bounds.max.x * k));
            }
            pen += advance;
            prev = Some(id);
        }
        span
    }

    /// How far along the line the pen stands before each character of
    /// `text` set at `em_px` and after the last, kerning and all: one
    /// more place than the text has characters.
    pub fn stops(&self, text: &str, em_px: f32) -> Vec<f32> {
        let scale = self.scale(em_px);
        let scaled = self.font.as_scaled(scale);
        let (mut pen, mut prev) = (0.0, None);
        let mut stops = vec![0.0];
        for ch in text.chars() {
            let (id, advance) = self.glyph(ch, scale);
            if let Some(p) = prev {
                pen += scaled.kern(p, id);
            }
            pen += advance;
            prev = Some(id);
            stops.push(pen);
        }
        stops
    }

    fn bounds(&self, ch: char, em_px: f32) -> (f32, f32) {
        let glyph = self.font.glyph_id(ch).with_scale_and_position(self.scale(em_px), ab_glyph::point(0.0, 0.0));
        let og = self.font.outline_glyph(glyph).unwrap_or_else(|| panic!("font has no outline for {ch:?}"));
        let b = og.px_bounds();
        (b.min.y, b.max.y)
    }
}

/// How far 中 reaches above the baseline and below it in MiSans, each a
/// share of its capital height: 85, 7 and 75 px at 100 px.
const IDEOGRAPH_TOP_PER_CAP: f32 = 85.0 / 75.0;
const IDEOGRAPH_BOTTOM_PER_CAP: f32 = 7.0 / 75.0;

/// `wght` per text role, fitted on Xiaomi 17 Ultra screenshots:
/// for each string, the size and weight whose rendering matches the ink
/// width, height and colour-normalised coverage (`skyward-preview --match`).
pub struct Weights {
    pub title: f32,
    pub heading: f32,
    pub label: f32,
    pub body: f32,
    pub value: f32,
    pub badge: f32,
    pub status: f32,
    pub strong: f32,
    pub speed: f32,
    pub display: f32,
}

pub const STOCK_WEIGHTS: Weights = Weights {
    title: 322.0,
    heading: 365.0,
    label: 370.0,
    body: 315.0,
    value: 320.0,
    badge: 505.0,
    status: 485.0,
    strong: 545.0,
    speed: 680.0,
    display: 480.0,
};

pub struct Fonts {
    /// Large page title.
    pub title: Face,
    /// Row, card and grid-value titles.
    pub heading: Face,
    /// Section captions.
    pub label: Face,
    /// Subtitles, placeholders and explanatory text.
    pub body: Face,
    /// Trailing values.
    pub value: Face,
    pub badge: Face,
    pub status: Face,
    /// Digits inside the battery pill.
    pub strong: Face,
    /// How fast data goes, in the status bar.
    pub speed: Face,
    /// The About page wordmark.
    pub display: Face,
    /// The terminal's monospaced face, for the characters it has.
    pub mono: Face,
    /// What the UI typeface says about itself.
    pub info: FontInfo,
    /// What the monospaced typeface says about itself.
    pub mono_info: FontInfo,
    data: &'static [u8],
    index: u32,
}

/// A typeface's own name, version and copyright, from its name table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontInfo {
    pub family: String,
    pub version: String,
    /// The copyright notice, when the font carries one; some leave it to the
    /// licence file that comes with them.
    pub copyright: Option<String>,
    /// What the font says of the terms it is used under, when it says.
    pub license: Option<String>,
}

impl Fonts {
    /// Check bytes that may be a custom interface typeface before keeping
    /// or mapping them: the name table must parse with a family and
    /// version, the outline tables must parse, and the basic Latin letters,
    /// digits and punctuation every page uses must have glyphs.
    pub fn check_bytes(data: &[u8]) -> Result<()> {
        FontInfo::read(data, 0)?;
        let face = ttf_parser::Face::parse(data, 0).map_err(|e| anyhow!("parse font: {e}"))?;
        let letters = ('A'..='Z').chain('a'..='z').chain('0'..='9');
        let marks = [' ', '.', ',', ':', ';', '/', '\\', '-', '_', '(', ')', '[', ']', '%', '+', '=', '#', '?', '!', '\''];
        ensure!(
            letters.chain(marks).all(|ch| face.glyph_index(ch).is_some()),
            "the font has no basic Latin letters, digits and punctuation"
        );
        // The drawing library must accept it as well as the name parser.
        Face::new_from_borrowed(data, 0, 400.0)?;
        Ok(())
    }

    /// The faces over interface font bytes already read into memory, with
    /// the terminal typeface mapped from its file. The bytes are kept for
    /// the life of the process, as a mapped file is, and stay usable after
    /// the storage they were read from is unmounted.
    pub fn load_owned(data: Vec<u8>, mono: impl AsRef<Path>) -> Result<Self> {
        Self::check_bytes(&data)?;
        let data: &'static [u8] = Box::leak(data.into_boxed_slice());
        Self::from_bytes(data, 0, leak(mono.as_ref())?, &STOCK_WEIGHTS)
    }

    /// Whether the interface face can draw the basic Latin letters, digits
    /// and punctuation every page uses. A font that cannot is turned down
    /// before it is kept as the custom interface typeface.
    pub fn covers_basic_latin(&self) -> bool {
        let letters = ('A'..='Z').chain('a'..='z').chain('0'..='9');
        let marks = [' ', '.', ',', ':', ';', '/', '\\', '-', '_', '(', ')', '[', ']', '%', '+', '=', '#', '?', '!', '\''];
        letters.chain(marks).all(|ch| self.body.has(ch))
    }
}

impl FontInfo {
    /// Whether the font is under the SIL Open Font License, as it says.
    pub fn open_font_license(&self) -> bool {
        self.license.as_deref().is_some_and(|l| l.contains("Open Font License"))
    }
}

impl FontInfo {
    fn read(data: &[u8], index: u32) -> Result<FontInfo> {
        let face = ttf_parser::Face::parse(data, index).map_err(|e| anyhow!("parse font: {e}"))?;
        let name = |id: u16| -> Option<String> {
            face.names().into_iter().filter(|n| n.name_id == id && n.is_unicode()).find_map(|n| n.to_string())
        };
        let needed = |id: u16| name(id).ok_or_else(|| anyhow!("the font names no entry {id}"));
        let version = needed(ttf_parser::name_id::VERSION)?;
        Ok(FontInfo {
            family: needed(ttf_parser::name_id::FAMILY)?,
            // "Version 4.009" names the version twice in a row labelled 版本.
            version: version.trim_prefix("Version ").to_string(),
            copyright: name(ttf_parser::name_id::COPYRIGHT_NOTICE),
            license: name(ttf_parser::name_id::LICENSE),
        })
    }
}

/// Map a font file for the life of the process: the faces borrow its bytes.
/// The file is not copied or read up front, so a 20 MB variable typeface
/// costs only the pages its glyphs touch and starts without an allocation.
#[cfg(unix)]
fn leak(path: &Path) -> Result<&'static [u8]> {
    use std::os::fd::AsRawFd;
    let file = std::fs::File::open(path).map_err(|e| anyhow!("read font {}: {e}", path.display()))?;
    let len = usize::try_from(file.metadata().map_err(|e| anyhow!("stat font {}: {e}", path.display()))?.len())
        .map_err(|_| anyhow!("font {} is too large to map", path.display()))?;
    if len == 0 {
        return Err(anyhow!("font {} is empty", path.display()));
    }
    // SAFETY: a read-only private mapping of an open regular file stays valid
    // after the descriptor closes, and is never unmapped because the faces
    // keep borrowing it for the life of the process.
    let at = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_PRIVATE, file.as_raw_fd(), 0) };
    if at == libc::MAP_FAILED {
        return Err(anyhow!("map font {}: {}", path.display(), std::io::Error::last_os_error()));
    }
    Ok(unsafe { std::slice::from_raw_parts(at.cast::<u8>(), len) })
}

/// Read a font file for the life of the process on systems without mappings.
#[cfg(not(unix))]
fn leak(path: &Path) -> Result<&'static [u8]> {
    let bytes = std::fs::read(path).map_err(|e| anyhow!("read font {}: {e}", path.display()))?;
    Ok(Box::leak(bytes.into_boxed_slice()))
}

impl Fonts {
    /// The UI typeface from `path` (face `index` of a collection) and the
    /// terminal's monospaced one from `mono`.
    pub fn load(path: impl AsRef<Path>, index: u32, mono: impl AsRef<Path>) -> Result<Self> {
        Self::load_with(path, index, mono, &STOCK_WEIGHTS)
    }

    pub fn load_with(path: impl AsRef<Path>, index: u32, mono: impl AsRef<Path>, w: &Weights) -> Result<Self> {
        Self::from_bytes(leak(path.as_ref())?, index, leak(mono.as_ref())?, w)
    }

    /// The faces over font files already read: one copy of the bytes backs
    /// every weight instance.
    fn from_bytes(data: &'static [u8], index: u32, mono_data: &'static [u8], w: &Weights) -> Result<Self> {
        let face = |wght: f32| Face::new(data, index, wght);
        Ok(Fonts {
            title: face(w.title)?,
            heading: face(w.heading)?,
            label: face(w.label)?,
            body: face(w.body)?,
            value: face(w.value)?,
            badge: face(w.badge)?,
            status: face(w.status)?,
            strong: face(w.strong)?,
            speed: face(w.speed)?,
            display: face(w.display)?,
            // A single-weight file: the coordinate asks for the weight it is.
            mono: Face::new(mono_data, 0, 400.0)?,
            info: FontInfo::read(data, index)?,
            mono_info: FontInfo::read(mono_data, 0)?,
            data,
            index,
        })
    }

    /// An extra instance at an arbitrary `wght` coordinate.
    pub fn face(&self, weight: f32) -> Result<Face> {
        Face::new(self.data, self.index, weight)
    }

    /// `(tag, min, default, max)` for every variation axis.
    pub fn axes(&self) -> Vec<(String, f32, f32, f32)> {
        self.title
            .font
            .variations()
            .into_iter()
            .map(|a| (String::from_utf8_lossy(&a.tag).into_owned(), a.min_value, a.default_value, a.max_value))
            .collect()
    }
}

/// The typefaces the recovery image carries, from the repository. Their
/// files are read once for the whole test program: each read is kept for
/// the life of the process, and MiSans alone is 20 MB.
#[cfg(test)]
pub(crate) fn bundled() -> Fonts {
    static FILES: std::sync::OnceLock<(&'static [u8], &'static [u8])> = std::sync::OnceLock::new();
    let &(data, mono) = FILES.get_or_init(|| {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/fonts"));
        (leak(&dir.join("MiSansVF.ttf")).unwrap(), leak(&dir.join("KirkMono-Regular.ttf")).unwrap())
    });
    Fonts::from_bytes(data, 0, mono, &STOCK_WEIGHTS).unwrap()
}

/// The typefaces of an image packed with Open Sans in MiSans's place, as
/// the Galaxy S20 FE's is, from the repository.
#[cfg(test)]
pub(crate) fn open_sans() -> Fonts {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/fonts");
    Fonts::load(format!("{dir}/OpenSansVF.ttf"), 0, format!("{dir}/KirkMono-Regular.ttf")).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typeface_with_no_ideograph_centres_text_as_misans_does() {
        let (misans, open) = (bundled(), open_sans());
        assert!(!open.heading.has('中'));
        let em = 100.0;
        assert_eq!(misans.heading.ink(em), misans.heading.bounds('中', em), "MiSans measures 中 itself, as before");
        let (top, bottom) = open.heading.ink(em);
        let cap = open.heading.cap(em);
        // Open Sans's capitals are 72 px at 100 px: the box is 中's in MiSans,
        // 85 over 7 against capitals of 75, made as much smaller.
        assert!((top + cap * 85.0 / 75.0).abs() < 0.01 && (bottom - cap * 7.0 / 75.0).abs() < 0.01, "{top} {bottom} {cap}");
        let centre = |(t, b): (f32, f32), cap: f32| ((t + b) / 2.0) / cap;
        let (m, o) = (centre(misans.heading.ink(em), misans.heading.cap(em)), centre((top, bottom), cap));
        assert!((m - o).abs() < 0.02, "capitals sit alike in a row: {m} {o}");
    }

    #[test]
    fn a_typeface_loaded_from_its_file_is_mapped_and_draws_the_same() {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/fonts"));
        let loaded = Fonts::load(dir.join("MiSansVF.ttf"), 0, dir.join("KirkMono-Regular.ttf")).unwrap();
        let bundled = bundled();
        assert!(loaded.body.has('中') && loaded.mono.has('A'));
        let scale = PxScale::from(32.0);
        assert_eq!(loaded.heading.glyph('中', scale).0, bundled.heading.glyph('中', scale).0);
        assert_eq!(loaded.axes(), bundled.axes());
    }

    #[test]
    fn a_line_is_as_tall_as_the_stock_search_fields_cursor() {
        // Xiaomi 17 Ultra, 3 px a dp, the search field's 16.9 dp text: its
        // placeholder's ink 47 px tall, its cursor 69 px, measured on screen.
        let f = bundled();
        let em = 16.9 * 3.0;
        let (ink_top, ink_bottom) = f.heading.ink(em);
        let (top, bottom) = f.heading.line(em);
        assert!((ink_bottom - ink_top - 47.0).abs() <= 2.0, "ink {ink_top}..{ink_bottom}");
        assert!((bottom - top - 69.0).abs() <= 2.0, "line {top}..{bottom}");
    }

    #[test]
    fn a_typeface_needs_the_pages_basic_latin_digits_and_punctuation() {
        let (misans, open) = (bundled(), open_sans());
        assert!(misans.covers_basic_latin(), "MiSans draws every page");
        assert!(open.covers_basic_latin(), "and so does Open Sans, which is offered as a Latin custom font");
        assert_eq!(open.info.family, "Open Sans");
    }

    #[test]
    fn custom_font_bytes_are_checked_and_loaded_owning_their_bytes() {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/fonts"));
        let data = std::fs::read(dir.join("OpenSansVF.ttf")).unwrap();
        assert!(Fonts::check_bytes(&data).is_ok(), "a real font with Latin glyphs is accepted");
        assert!(Fonts::check_bytes(b"not a font").is_err(), "and bytes that are not a font are turned down");
        let owned = Fonts::load_owned(data, dir.join("KirkMono-Regular.ttf")).unwrap();
        assert_eq!(owned.info.family, "Open Sans");
        assert!(owned.covers_basic_latin());
        assert!(!owned.title.has('中'), "a Latin-only custom font is still offered only for what it draws");
    }
}

//! A tiny browser wrapper around HarfRust, with no JS glue: plain C exports.
//!
//! It runs the shaper that the font carries in its own `Wasm` table and hands
//! back a flat list of `gid, x, y`, so the page can draw every pixel of a word
//! as one SVG path instead of one DOM node per pixel.

use harfrust::font::glyph::outline::{DrawMemory, DrawOptions, PathSink};
use harfrust::font::Variation;
use harfrust::{shape, Buffer, Direction, Font, GlyphId, ShapeOptions, Shaper, ShaperFont, Tag};
use std::cell::RefCell;
use std::fmt::Write as _;

#[derive(Default)]
struct State {
    base: Option<Font>,
    font: Option<Font>,
    run: Vec<i32>,
    path: Vec<u8>,
    height: f32,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

/// Reserve `len` bytes for the page to write into.
#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::leak(vec![0u8; len].into_boxed_slice()).as_mut_ptr()
}

/// Give back bytes reserved with `alloc`.
/// # Safety
/// `ptr` and `len` must come from one `alloc` call.
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
}

/// Parse the font. Returns its units per em, or 0 if it is not a font.
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn load(ptr: *const u8, len: usize) -> u32 {
    let data = std::slice::from_raw_parts(ptr, len).to_vec();
    STATE.with_borrow_mut(|s| {
        s.base = Font::new(data, 0);
        s.font = s.base.clone();
        s.base.as_ref().map_or(0, |f| f.units_per_em().into())
    })
}

/// Set the instance. `tags` is `count` four-byte tags, `values` the matching
/// user-space positions.
/// # Safety
/// Both pointers must cover `count` items.
#[no_mangle]
pub unsafe extern "C" fn set_axes(tags: *const [u8; 4], values: *const f32, count: usize) {
    let tags = std::slice::from_raw_parts(tags, count);
    let values = std::slice::from_raw_parts(values, count);
    let axes: Vec<Variation> = tags
        .iter()
        .zip(values)
        .map(|(tag, value)| Variation::new(Tag::new(tag), *value))
        .collect();
    STATE.with_borrow_mut(|s| {
        s.font = s
            .base
            .as_ref()
            .map(|f| f.instance_builder().variations(axes).build());
    });
}

/// Shape UTF-8 text with the font's own module. Returns the number of glyphs
/// (read `run_ptr` for `gid, x, y` triples in font units), or -1 on failure.
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn shape_text(ptr: *const u8, len: usize) -> i32 {
    let Ok(text) = std::str::from_utf8(std::slice::from_raw_parts(ptr, len)) else {
        return -1;
    };
    STATE.with_borrow_mut(|s| {
        s.run.clear();
        let Some(font) = &s.font else { return -1 };
        let face = ShaperFont::new(font);
        let attempt = || {
            let mut buffer = Buffer::new();
            buffer.push_str(text);
            buffer.set_direction(Direction::LeftToRight);
            buffer.guess_segment_properties();
            // Only the embedded module: OpenType alone would give empty boxes.
            let options = ShapeOptions::new().shapers(&[Shaper::Wasm]);
            shape(&face, &mut buffer, options).map(|()| buffer)
        };
        // harfbuzz-wasm never destroys the inner font it makes for a call, and
        // HarfRust lets one module instance hold 256 objects, so every 256th
        // call fails. The failed instance is thrown away: a second attempt
        // runs on a fresh one.
        let Ok(buffer) = attempt().or_else(|_| attempt()) else {
            return -1;
        };
        let (mut x, mut y) = (0, 0);
        for (info, pos) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
            s.run
                .extend([info.glyph_id as i32, x + pos.x_offset, y + pos.y_offset]);
            x += pos.x_advance;
            y += pos.y_advance;
        }
        // The closing triple carries the total advance.
        s.run.extend([-1, x, y]);
        (s.run.len() / 3 - 1) as i32
    })
}

#[no_mangle]
pub extern "C" fn run_ptr() -> *const i32 {
    STATE.with_borrow(|s| s.run.as_ptr())
}

/// Write the outline of a glyph of the current instance as *relative* SVG
/// path commands (y down, font units). Returns its length in bytes.
#[no_mangle]
pub extern "C" fn outline(gid: u32) -> usize {
    STATE.with_borrow_mut(|s| {
        let mut pen = RelativePen::default();
        if let Some(glyph) = s
            .font
            .as_ref()
            .and_then(|f| f.outline_glyphs().get(GlyphId::new(gid)))
        {
            let _ = glyph.draw(&DrawOptions::default(), DrawMemory::Scratch, &mut pen);
        }
        s.height = pen.top - pen.bottom;
        s.path = pen.d.into_bytes();
        s.path.len()
    })
}

#[no_mangle]
pub extern "C" fn outline_ptr() -> *const u8 {
    STATE.with_borrow(|s| s.path.as_ptr())
}

/// Height of the outline last written, in font units: the size of a pixel.
#[no_mangle]
pub extern "C" fn outline_height() -> f32 {
    STATE.with_borrow(|s| s.height)
}

#[derive(Default)]
struct RelativePen {
    d: String,
    x: f32,
    y: f32,
    start: (f32, f32),
    top: f32,
    bottom: f32,
}

impl RelativePen {
    fn delta(&self, x: f32, y: f32) -> (f32, f32) {
        let r = |v: f32| (v * 100.0).round() / 100.0 + 0.0;
        (r(x - self.x), r(self.y - y))
    }
    fn goto(&mut self, x: f32, y: f32) {
        (self.x, self.y) = (x, y);
        self.top = self.top.max(y);
        self.bottom = self.bottom.min(y);
    }
}

impl PathSink for RelativePen {
    fn move_to(&mut self, x: f32, y: f32) {
        let (dx, dy) = self.delta(x, y);
        let _ = write!(self.d, "m{dx} {dy}");
        self.start = (x, y);
        self.goto(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (dx, dy) = self.delta(x, y);
        let _ = write!(self.d, "l{dx} {dy}");
        self.goto(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (a, b) = self.delta(cx, cy);
        let (c, d) = self.delta(x, y);
        let _ = write!(self.d, "q{a} {b} {c} {d}");
        self.goto(x, y);
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (a, b) = self.delta(ax, ay);
        let (c, d) = self.delta(bx, by);
        let (e, f) = self.delta(x, y);
        let _ = write!(self.d, "c{a} {b} {c} {d} {e} {f}");
        self.goto(x, y);
    }
    fn close(&mut self) {
        self.d.push('z');
        let (x, y) = self.start;
        self.goto(x, y);
    }
}

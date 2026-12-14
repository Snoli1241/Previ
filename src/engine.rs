//! Everything that touches pdfium lives here and runs on one worker thread.
use pdfium_render::prelude::*;
use std::collections::VecDeque;
use std::sync::Arc;

/// Rotation-aware mapping between Previ's page space (points, origin top-left of the page
/// as pdfium displays it, i.e. after the file's own /Rotate) and PDF user space.
#[derive(Clone, Copy, Debug, Default)]
pub struct PageGeom {
    /// Displayed size in points (after the file's /Rotate).
    pub w: f32,
    pub h: f32,
    /// The file's own /Rotate in degrees (0, 90, 180, 270).
    pub file_rot: u16,
    /// Crop box in user space: left, bottom, width, height (unrotated).
    pub cx: f32,
    pub cy: f32,
    pub cw: f32,
    pub ch: f32,
}

impl PageGeom {
    /// Previ page space (x right, y down) -> PDF user space (x right, y up).
    pub fn to_user(&self, x: f32, y: f32) -> (f32, f32) {
        let (ux, uy) = match self.file_rot {
            90 => (y, x),
            180 => (self.cw - x, y),
            270 => (self.cw - y, self.ch - x),
            _ => (x, self.ch - y),
        };
        (self.cx + ux, self.cy + uy)
    }
    /// PDF user space -> Previ page space.
    pub fn from_user(&self, ux: f32, uy: f32) -> (f32, f32) {
        let (ux, uy) = (ux - self.cx, uy - self.cy);
        match self.file_rot {
            90 => (uy, ux),
            180 => (self.cw - ux, uy),
            270 => (self.ch - uy, self.cw - ux),
            _ => (ux, self.ch - uy),
        }
    }
}

pub struct RawDoc {
    bytes: Arc<Vec<u8>>,
    handle: FPDF_DOCUMENT,
    pages: VecDeque<(usize, FPDF_PAGE)>,
}

pub fn bind() -> Result<&'static Pdfium, String> {
    let mut candidates: Vec<std::path::PathBuf> = vec![];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.to_path_buf());
        }
    }
    if let Ok(p) = std::env::var("PREVI_PDFIUM_DIR") {
        candidates.insert(0, p.into());
    }
    candidates.push(".".into());
    let mut last = String::from("pdfium library not found");
    for dir in candidates {
        match Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&dir)) {
            Ok(b) => return Ok(Box::leak(Box::new(Pdfium::new(b)))),
            Err(e) => last = format!("{e:?}"),
        }
    }
    match Pdfium::bind_to_system_library() {
        Ok(b) => Ok(Box::leak(Box::new(Pdfium::new(b)))),
        Err(_) => Err(last),
    }
}

impl RawDoc {
    pub fn open(p: &Pdfium, bytes: Arc<Vec<u8>>, password: Option<&str>) -> Result<Self, String> {
        let b = p.bindings();
        let handle = b.FPDF_LoadMemDocument64(bytes.as_slice(), password);
        if handle.is_null() {
            let code = b.FPDF_GetLastError();
            return Err(if code == 4 { "password".into() } else { format!("pdfium error {code}") });
        }
        Ok(Self { bytes, handle, pages: VecDeque::new() })
    }
    pub fn bytes(&self) -> &Arc<Vec<u8>> {
        &self.bytes
    }
    pub fn count(&self, p: &Pdfium) -> usize {
        p.bindings().FPDF_GetPageCount(self.handle).max(0) as usize
    }
    fn page(&mut self, p: &Pdfium, i: usize) -> Option<FPDF_PAGE> {
        if let Some(pos) = self.pages.iter().position(|(k, _)| *k == i) {
            let e = self.pages.remove(pos).unwrap();
            self.pages.push_front(e);
            return Some(e.1);
        }
        let h = p.bindings().FPDF_LoadPage(self.handle, i as i32);
        if h.is_null() {
            return None;
        }
        self.pages.push_front((i, h));
        while self.pages.len() > 12 {
            let (_, old) = self.pages.pop_back().unwrap();
            p.bindings().FPDF_ClosePage(old);
        }
        Some(h)
    }
    pub fn geom(&mut self, p: &Pdfium, i: usize) -> Option<PageGeom> {
        let h = self.page(p, i)?;
        let b = p.bindings();
        let (w, h2) = (b.FPDF_GetPageWidthF(h), b.FPDF_GetPageHeightF(h));
        let file_rot = (b.FPDFPage_GetRotation(h).rem_euclid(4) * 90) as u16;
        let mut r = FS_RECTF { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };
        b.FPDF_GetPageBoundingBox(h, &mut r);
        let (cw, ch) = if file_rot % 180 == 90 { (h2, w) } else { (w, h2) };
        Some(PageGeom { w, h: h2, file_rot, cx: r.left, cy: r.bottom, cw, ch })
    }
    /// Renders a region of a page. `rot` is Previ's extra rotation (0/90/180/270), `scale` is
    /// pixels per point, (tx, ty, tw, th) the region in output pixels. Returns RGBA bytes.
    pub fn render(&mut self, p: &Pdfium, i: usize, rot: u16, scale: f32, tx: i32, ty: i32, tw: i32, th: i32) -> Option<Vec<u8>> {
        let g = self.geom(p, i)?;
        let page = self.page(p, i)?;
        let b = p.bindings();
        let (w, h) = (g.w, g.h);
        let (a, bb, c, d, e, f) = match rot % 360 {
            90 => (0.0, 1.0, -1.0, 0.0, h, 0.0),
            180 => (-1.0, 0.0, 0.0, -1.0, w, h),
            270 => (0.0, -1.0, 1.0, 0.0, 0.0, w),
            _ => (1.0, 0.0, 0.0, 1.0, 0.0, 0.0),
        };
        let m = FS_MATRIX { a: a * scale, b: bb * scale, c: c * scale, d: d * scale, e: e * scale - tx as f32, f: f * scale - ty as f32 };
        let clip = FS_RECTF { left: 0.0, top: 0.0, right: tw as f32, bottom: th as f32 };
        let bmp = b.FPDFBitmap_CreateEx(tw, th, 4 /* BGRA */, std::ptr::null_mut(), 0);
        if bmp.is_null() {
            return None;
        }
        b.FPDFBitmap_FillRect(bmp, 0, 0, tw, th, 0xFFFFFFFF);
        // FPDF_ANNOT | FPDF_REVERSE_BYTE_ORDER (gives RGBA)
        b.FPDF_RenderPageBitmapWithMatrix(bmp, page, &m, &clip, 0x01 | 0x10);
        let stride = b.FPDFBitmap_GetStride(bmp) as usize;
        let buf = b.FPDFBitmap_GetBuffer_as_vec(bmp);
        b.FPDFBitmap_Destroy(bmp);
        let row = tw as usize * 4;
        if stride == row {
            Some(buf)
        } else {
            let mut out = Vec::with_capacity(row * th as usize);
            for y in 0..th as usize {
                out.extend_from_slice(&buf[y * stride..y * stride + row]);
            }
            Some(out)
        }
    }
    pub fn close(mut self, p: &Pdfium) {
        for (_, h) in self.pages.drain(..) {
            p.bindings().FPDF_ClosePage(h);
        }
        p.bindings().FPDF_CloseDocument(self.handle);
    }
}

// ---------------------------------------------------------------- export

use crate::model::{self, Mark, Page};
use image::{DynamicImage, RgbaImage};

pub static FONT: &[u8] = include_bytes!("../assets/Inter.ttf");

pub struct Source {
    // `doc` borrows the bytes owned by `raw`, so it is declared (and dropped) first
    pub doc: Option<PdfDocument<'static>>,
    pub raw: RawDoc,
}

/// Opens the text/export view of a document over the same bytes the renderer already holds,
/// instead of a second copy of the whole file in memory.
fn shared_doc(p: &'static Pdfium, raw: &RawDoc) -> Option<PdfDocument<'static>> {
    let bytes = raw.bytes();
    // SAFETY: the Arc'd buffer lives inside `raw`, which outlives the document (`Source` drops
    // `doc` first, and `Req::Close` drops it explicitly before closing `raw`); it is never mutated.
    let slice: &'static [u8] = unsafe { std::slice::from_raw_parts(bytes.as_ptr(), bytes.len()) };
    p.load_pdf_from_byte_slice(slice, None).ok()
}

fn pcolor(c: model::Rgba) -> PdfColor {
    PdfColor::new(c[0], c[1], c[2], c[3])
}

fn add_marks(out: &PdfDocument<'static>, page: &mut PdfPage<'static>, g: &PageGeom, marks: &[Mark], font: PdfFontToken, skip_redact: bool) -> Result<(), PdfiumError> {
    for m in marks {
        match m {
            Mark::Text { x, y, text, size, color, .. } => {
                for (n, line) in text.lines().enumerate() {
                    if line.is_empty() {
                        continue;
                    }
                    let bx = x + model::TEXT_PAD;
                    let by = y + model::TEXT_PAD + size * (model::ASCENT + model::LINE * n as f32);
                    let (ux, uy) = g.to_user(bx, by);
                    let mut obj = PdfPageTextObject::new(out, line, font, PdfPoints::new(*size))?;
                    obj.set_fill_color(pcolor(*color))?;
                    if g.file_rot != 0 {
                        obj.rotate_counter_clockwise_degrees(g.file_rot as f32)?;
                    }
                    obj.translate(PdfPoints::new(ux), PdfPoints::new(uy))?;
                    page.objects_mut().add_text_object(obj)?;
                }
            }
            Mark::Ink { pts, width, color, .. } => {
                if pts.is_empty() {
                    continue;
                }
                let u = |p: [f32; 2]| {
                    let (a, b) = g.to_user(p[0], p[1]);
                    (PdfPoints::new(a), PdfPoints::new(b))
                };
                let (sx, sy) = u(pts[0]);
                let mut path = PdfPagePathObject::new(out, sx, sy, Some(pcolor(*color)), Some(PdfPoints::new(*width)), None)?;
                let segs = model::smooth(pts);
                if segs.is_empty() {
                    let (ex, ey) = u([pts[0][0] + 0.01, pts[0][1] + 0.01]);
                    path.line_to(ex, ey)?;
                }
                for s in segs {
                    let (c1x, c1y) = u(s[1]);
                    let (c2x, c2y) = u(s[2]);
                    let (ex, ey) = u(s[3]);
                    path.bezier_to(ex, ey, c1x, c1y, c2x, c2y)?;
                }
                path.set_line_cap(PdfPageObjectLineCap::Round)?;
                path.set_line_join(PdfPageObjectLineJoin::Round)?;
                page.objects_mut().add_path_object(path)?;
            }
            Mark::Highlight { r, color, .. } => {
                let rect = user_rect(g, *r);
                let mut c = *color;
                c[3] = 102;
                let mut obj = PdfPagePathObject::new_rect(out, rect, None, None, Some(pcolor(c)))?;
                obj.set_blend_mode(PdfPageObjectBlendMode::Multiply)?;
                page.objects_mut().add_path_object(obj)?;
            }
            Mark::Redact { r, .. } => {
                if skip_redact {
                    continue;
                }
                let obj = PdfPagePathObject::new_rect(out, user_rect(g, *r), None, None, Some(PdfColor::new(0, 0, 0, 255)))?;
                page.objects_mut().add_path_object(obj)?;
            }
        }
    }
    Ok(())
}

fn user_rect(g: &PageGeom, r: [f32; 4]) -> PdfRect {
    let (ax, ay) = g.to_user(r[0], r[1]);
    let (bx, by) = g.to_user(r[0] + r[2], r[1] + r[3]);
    PdfRect::new(
        PdfPoints::new(ay.min(by)),
        PdfPoints::new(ax.min(bx)),
        PdfPoints::new(ay.max(by)),
        PdfPoints::new(ax.max(bx)),
    )
}

fn rotation(deg: u16) -> PdfPageRenderRotation {
    match deg % 360 {
        90 => PdfPageRenderRotation::Degrees90,
        180 => PdfPageRenderRotation::Degrees180,
        270 => PdfPageRenderRotation::Degrees270,
        _ => PdfPageRenderRotation::None,
    }
}

/// Builds a new PDF from the given pages. Redacted pages are flattened to an image with the
/// redacted areas painted black, so the covered content is gone from the file.
pub fn build_pdf(p: &'static Pdfium, sources: &mut [Option<Source>], pages: &[Page], mut progress: impl FnMut(f32)) -> Result<Vec<u8>, String> {
    let e = |x: PdfiumError| format!("{x:?}");
    let mut out = p.create_new_pdf().map_err(e)?;
    let font = out.fonts_mut().load_true_type_from_bytes(FONT, true).map_err(e)?;
    for (n, pg) in pages.iter().enumerate() {
        let idx = out.pages().len();
        let (mut page, g) = if let Some((w, h)) = pg.blank {
            let page = out.pages_mut().create_page_at_end(PdfPagePaperSize::Custom(PdfPoints::new(w), PdfPoints::new(h))).map_err(e)?;
            (page, PageGeom { w, h, file_rot: 0, cx: 0.0, cy: 0.0, cw: w, ch: h })
        } else {
            let (s, i) = pg.src.ok_or("page has no source")?;
            let src = sources.get_mut(s).and_then(|x| x.as_mut()).ok_or("source closed")?;
            let g = src.raw.geom(p, i).ok_or("bad page")?;
            if pg.redacted() {
                let scale = 200.0 / 72.0;
                let (w, h) = ((g.w * scale).round() as i32, (g.h * scale).round() as i32);
                let mut px = src.raw.render(p, i, 0, scale, 0, 0, w, h).ok_or("render failed")?;
                for m in &pg.marks {
                    if let Mark::Redact { r, .. } = m {
                        let x0 = (r[0] * scale).floor().max(0.0) as i32;
                        let y0 = (r[1] * scale).floor().max(0.0) as i32;
                        let x1 = ((r[0] + r[2]) * scale).ceil().min(w as f32) as i32;
                        let y1 = ((r[1] + r[3]) * scale).ceil().min(h as f32) as i32;
                        for y in y0..y1 {
                            for x in x0..x1 {
                                let o = (y as usize * w as usize + x as usize) * 4;
                                px[o..o + 4].copy_from_slice(&[0, 0, 0, 255]);
                            }
                        }
                    }
                }
                let img = DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(RgbaImage::from_raw(w as u32, h as u32, px).ok_or("image")?).to_rgb8());
                let mut page = out.pages_mut().create_page_at_end(PdfPagePaperSize::Custom(PdfPoints::new(g.w), PdfPoints::new(g.h))).map_err(e)?;
                page.objects_mut().create_image_object(PdfPoints::ZERO, PdfPoints::ZERO, &img, Some(PdfPoints::new(g.w)), Some(PdfPoints::new(g.h))).map_err(e)?;
                (page, PageGeom { w: g.w, h: g.h, file_rot: 0, cx: 0.0, cy: 0.0, cw: g.w, ch: g.h })
            } else {
                if src.doc.is_none() {
                    src.doc = Some(shared_doc(p, &src.raw).ok_or("couldn't read the PDF")?);
                }
                out.pages_mut().copy_page_from_document(src.doc.as_ref().unwrap(), i as u16, idx).map_err(e)?;
                (out.pages().get(idx).map_err(e)?, g)
            }
        };
        page.set_rotation(rotation(g.file_rot + pg.rot));
        add_marks(&out, &mut page, &g, &pg.marks, font, true).map_err(e)?;
        progress((n + 1) as f32 / pages.len() as f32);
    }
    out.save_to_bytes().map_err(e)
}

// ---------------------------------------------------------------- worker thread

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Condvar, Mutex};

pub const TILE: i32 = 512;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct TileKey {
    pub src: u32,
    pub idx: u32,
    pub rot: u16,
    /// Device pixels per point × 1000.
    pub level: u32,
    pub tx: u16,
    pub ty: u16,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct ThumbKey {
    pub src: u32,
    pub idx: u32,
    pub rot: u16,
}
pub const THUMB_W: f32 = 240.0;

#[derive(Clone, Debug)]
pub enum ExportFormat {
    Pdf,
    Png(f32),
    Jpg(f32),
}

pub enum Req {
    Open { id: u64, name: String, bytes: Arc<Vec<u8>> },
    Close { src: usize },
    Rects { tag: u64, src: usize, idx: usize, ranges: Vec<(usize, usize)> },
    /// Every character's box on a page, for snapping highlights to text.
    Chars { src: usize, idx: usize },
    Export { id: u64, files: Vec<(PathBuf, Vec<Page>)>, format: ExportFormat },
}

pub struct OpenInfo {
    pub src: usize,
    pub name: String,
    pub geoms: Vec<PageGeom>,
    pub chapters: Vec<(String, usize)>,
}

pub enum Ev {
    Opened { id: u64, res: Result<OpenInfo, String> },
    Tile { key: TileKey, w: usize, h: usize, rgba: Vec<u8> },
    Thumb { key: ThumbKey, w: usize, h: usize, rgba: Vec<u8> },
    Text { src: usize, idx: usize, text: Vec<char> },
    Rects { tag: u64, rects: Vec<Vec<[f32; 4]>> },
    /// Character boxes in page space, in reading order (zero-size for characters without a box).
    Chars { src: usize, idx: usize, boxes: Vec<[f32; 4]> },
    Progress { id: u64, f: f32, label: String },
    Exported { id: u64, res: Result<usize, String> },
}

#[derive(Default)]
pub struct Wants {
    pub reqs: VecDeque<Req>,
    pub tiles: Vec<TileKey>,
    pub thumbs: Vec<ThumbKey>,
    pub text: VecDeque<(usize, usize)>,
    pub busy: HashSet<TileKey>,
}

pub struct Engine {
    pub shared: Arc<(Mutex<Wants>, Condvar)>,
    pub rx: Receiver<Ev>,
}

impl Engine {
    pub fn start(wake: impl Fn() + Send + 'static) -> Result<Engine, String> {
        let shared: Arc<(Mutex<Wants>, Condvar)> = Arc::default();
        let (tx, rx) = channel();
        let sh = shared.clone();
        let (ok_tx, ok_rx) = channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("pdfium".into())
            .spawn(move || match bind() {
                Ok(p) => {
                    let _ = ok_tx.send(Ok(()));
                    worker(p, sh, tx, wake)
                }
                Err(e) => {
                    let _ = ok_tx.send(Err(e));
                }
            })
            .map_err(|e| e.to_string())?;
        ok_rx.recv().map_err(|e| e.to_string())??;
        Ok(Engine { shared, rx })
    }
    pub fn send(&self, r: Req) {
        let (m, cv) = &*self.shared;
        m.lock().unwrap().reqs.push_back(r);
        cv.notify_one();
    }
    /// Replace the render wish-list (most important first).
    pub fn want(&self, tiles: Vec<TileKey>, thumbs: Vec<ThumbKey>) {
        let (m, cv) = &*self.shared;
        let mut w = m.lock().unwrap();
        if w.tiles != tiles || w.thumbs != thumbs {
            w.tiles = tiles;
            w.thumbs = thumbs;
            cv.notify_one();
        }
    }
    pub fn index(&self, pages: impl IntoIterator<Item = (usize, usize)>) {
        let (m, cv) = &*self.shared;
        let mut w = m.lock().unwrap();
        w.text.extend(pages);
        cv.notify_one();
    }
    pub fn clear_index(&self) {
        self.shared.0.lock().unwrap().text.clear();
    }
}

enum Job {
    Req(Req),
    Tile(TileKey),
    Thumb(ThumbKey),
    Text(usize, usize),
}

fn worker(p: &'static Pdfium, sh: Arc<(Mutex<Wants>, Condvar)>, tx: Sender<Ev>, wake: impl Fn()) {
    let mut sources: Vec<Option<Source>> = vec![];
    let send = |e: Ev| {
        // background text indexing doesn't need a redraw; the UI picks it up with the next frame
        let quiet = matches!(e, Ev::Text { .. });
        let _ = tx.send(e);
        if !quiet {
            wake();
        }
    };
    loop {
        let job = {
            let (m, cv) = &*sh;
            let mut w = m.lock().unwrap();
            loop {
                if let Some(r) = w.reqs.pop_front() {
                    break Job::Req(r);
                }
                if !w.tiles.is_empty() {
                    let k = w.tiles.remove(0);
                    w.busy.insert(k);
                    break Job::Tile(k);
                }
                if !w.thumbs.is_empty() {
                    break Job::Thumb(w.thumbs.remove(0));
                }
                if let Some((s, i)) = w.text.pop_front() {
                    break Job::Text(s, i);
                }
                w = cv.wait(w).unwrap();
            }
        };
        match job {
            Job::Tile(k) => {
                if let Some(Some(src)) = sources.get_mut(k.src as usize) {
                    if let Some(g) = src.raw.geom(p, k.idx as usize) {
                        // `level` is the page's exact on-screen width in device pixels, so a settled
                        // page is drawn 1:1 with no resampling.
                        let (pw, ph) = if k.rot % 180 == 90 { (g.h, g.w) } else { (g.w, g.h) };
                        let s = k.level as f32 / pw;
                        let (fw, fh) = (k.level as i32, (ph * s).round().max(1.0) as i32);
                        let (x, y) = (k.tx as i32 * TILE, k.ty as i32 * TILE);
                        let (w, h) = ((fw - x).min(TILE), (fh - y).min(TILE));
                        if w > 0 && h > 0 {
                            if let Some(rgba) = src.raw.render(p, k.idx as usize, k.rot, s, x, y, w, h) {
                                send(Ev::Tile { key: k, w: w as usize, h: h as usize, rgba });
                            }
                        }
                    }
                }
                sh.0.lock().unwrap().busy.remove(&k);
            }
            Job::Thumb(k) => {
                if let Some(Some(src)) = sources.get_mut(k.src as usize) {
                    if let Some(g) = src.raw.geom(p, k.idx as usize) {
                        let (pw, ph) = if k.rot % 180 == 90 { (g.h, g.w) } else { (g.w, g.h) };
                        let s = THUMB_W / pw.max(ph);
                        let (w, h) = ((pw * s).round().max(1.0) as i32, (ph * s).round().max(1.0) as i32);
                        if let Some(rgba) = src.raw.render(p, k.idx as usize, k.rot, s, 0, 0, w, h) {
                            send(Ev::Thumb { key: k, w: w as usize, h: h as usize, rgba });
                        }
                    }
                }
            }
            Job::Text(s, i) => {
                let text = page_text(p, &mut sources, s, i).unwrap_or_default();
                send(Ev::Text { src: s, idx: i, text });
            }
            Job::Req(Req::Open { id, name, bytes }) => {
                let res = (|| {
                    let mut raw = RawDoc::open(p, bytes, None)?;
                    let n = raw.count(p);
                    if n == 0 {
                        return Err("This PDF has no pages".to_string());
                    }
                    let geoms = (0..n).map(|i| raw.geom(p, i).unwrap_or(PageGeom { w: 612.0, h: 792.0, cw: 612.0, ch: 792.0, ..Default::default() })).collect();
                    let doc = shared_doc(p, &raw);
                    let chapters = doc.as_ref().map(chapters_of).unwrap_or_default();
                    sources.push(Some(Source { doc, raw }));
                    Ok(OpenInfo { src: sources.len() - 1, name, geoms, chapters })
                })();
                send(Ev::Opened { id, res });
            }
            Job::Req(Req::Close { src }) => {
                if let Some(slot) = sources.get_mut(src) {
                    if let Some(s) = slot.take() {
                        drop(s.doc);
                        s.raw.close(p);
                    }
                }
            }
            Job::Req(Req::Rects { tag, src, idx, ranges }) => {
                let rects = char_rects(p, &mut sources, src, idx, &ranges).unwrap_or_default();
                send(Ev::Rects { tag, rects });
            }
            Job::Req(Req::Chars { src, idx }) => {
                let boxes = char_boxes(p, &mut sources, src, idx).unwrap_or_default();
                send(Ev::Chars { src, idx, boxes });
            }
            Job::Req(Req::Export { id, files, format }) => {
                let n = files.len();
                let mut res = Ok(0usize);
                for (k, (path, pages)) in files.into_iter().enumerate() {
                    let label = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let r = (|| -> Result<(), String> {
                        let pdf = build_pdf(p, &mut sources, &pages, |f| send(Ev::Progress { id, f: (k as f32 + f * 0.9) / n as f32, label: label.clone() }))?;
                        match format {
                            ExportFormat::Pdf => std::fs::write(&path, pdf).map_err(|e| e.to_string()),
                            ExportFormat::Png(dpi) | ExportFormat::Jpg(dpi) => {
                                let mut raw = RawDoc::open(p, Arc::new(pdf), None)?;
                                let g = raw.geom(p, 0).ok_or("render")?;
                                let s = dpi / 72.0;
                                let (w, h) = ((g.w * s).round() as i32, (g.h * s).round() as i32);
                                let px = raw.render(p, 0, 0, s, 0, 0, w, h).ok_or("render failed")?;
                                raw.close(p);
                                let img = DynamicImage::ImageRgba8(RgbaImage::from_raw(w as u32, h as u32, px).ok_or("image")?);
                                if matches!(format, ExportFormat::Jpg(_)) {
                                    let mut f = std::io::BufWriter::new(std::fs::File::create(&path).map_err(|e| e.to_string())?);
                                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 90).encode_image(&img.to_rgb8()).map_err(|e| e.to_string())
                                } else {
                                    img.save(&path).map_err(|e| e.to_string())
                                }
                            }
                        }
                    })();
                    match r {
                        Ok(()) => {
                            if let Ok(c) = res.as_mut() {
                                *c += 1
                            }
                        }
                        Err(e) => {
                            res = Err(e);
                            break;
                        }
                    }
                }
                send(Ev::Exported { id, res });
            }
        }
    }
}

fn chapters_of(doc: &PdfDocument) -> Vec<(String, usize)> {
    let mut out = vec![];
    if let Some(first) = doc.bookmarks().root() {
        let mut cur = Some(first);
        while let Some(b) = cur {
            if let (Some(title), Some(dest)) = (b.title(), b.destination()) {
                if let Ok(i) = dest.page_index() {
                    out.push((title.trim().to_string(), i as usize));
                }
            }
            cur = b.next_sibling();
        }
    }
    out
}

fn high<'a>(p: &'static Pdfium, sources: &'a mut [Option<Source>], s: usize) -> Option<&'a PdfDocument<'static>> {
    let src = sources.get_mut(s)?.as_mut()?;
    if src.doc.is_none() {
        src.doc = shared_doc(p, &src.raw);
    }
    src.doc.as_ref()
}

fn page_text(p: &'static Pdfium, sources: &mut [Option<Source>], s: usize, i: usize) -> Option<Vec<char>> {
    let doc = high(p, sources, s)?;
    let page = doc.pages().get(i as u16).ok()?;
    let t = page.text().ok()?;
    Some(t.all().chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect())
}

fn char_boxes(p: &'static Pdfium, sources: &mut [Option<Source>], s: usize, i: usize) -> Option<Vec<[f32; 4]>> {
    let g = sources.get_mut(s)?.as_mut()?.raw.geom(p, i)?;
    let doc = high(p, sources, s)?;
    let page = doc.pages().get(i as u16).ok()?;
    let text = page.text().ok()?;
    let chars = text.chars();
    let mut out = Vec::with_capacity(chars.len());
    for ch in chars.iter() {
        let b = match (ch.unicode_char(), ch.loose_bounds()) {
            (Some(c), Ok(b)) if !c.is_control() => {
                let (x0, y0) = g.from_user(b.left().value, b.top().value);
                let (x1, y1) = g.from_user(b.right().value, b.bottom().value);
                [x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()]
            }
            _ => [0.0; 4],
        };
        out.push(b);
    }
    Some(out)
}

fn char_rects(p: &'static Pdfium, sources: &mut [Option<Source>], s: usize, i: usize, ranges: &[(usize, usize)]) -> Option<Vec<Vec<[f32; 4]>>> {
    let g = sources.get_mut(s)?.as_mut()?.raw.geom(p, i)?;
    let doc = high(p, sources, s)?;
    let page = doc.pages().get(i as u16).ok()?;
    let text = page.text().ok()?;
    let chars = text.chars();
    let mut all = vec![];
    for &(start, len) in ranges {
        let mut out = vec![];
        let mut cur: Option<[f32; 4]> = None;
        for k in start..start + len {
            let Ok(ch) = chars.get(k) else { continue };
            let Ok(b) = ch.loose_bounds() else { continue };
            let (x0, y0) = g.from_user(b.left().value, b.top().value);
            let (x1, y1) = g.from_user(b.right().value, b.bottom().value);
            let r = [x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()];
            if r[2] <= 0.01 || r[3] <= 0.01 {
                continue;
            }
            cur = match cur {
                Some(c) if (c[1] - r[1]).abs() < c[3].max(r[3]) * 0.5 => {
                    let x = c[0].min(r[0]);
                    let y = c[1].min(r[1]);
                    Some([x, y, (c[0] + c[2]).max(r[0] + r[2]) - x, (c[1] + c[3]).max(r[1] + r[3]) - y])
                }
                Some(c) => {
                    out.push(c);
                    Some(r)
                }
                None => Some(r),
            };
        }
        if let Some(c) = cur {
            out.push(c);
        }
        all.push(out);
    }
    Some(all)
}

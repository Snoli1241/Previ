//! The Previ window: viewer, sidebar, edit mode, find, export and dialogs.
use crate::engine::{self, Engine, Ev, ExportFormat, PageGeom, Req, ThumbKey, TileKey, TILE};
use crate::model::{self, Mark, Page, Rgba};
use crate::multiply;
use crate::theme::{self, ease, icon, Ic, Pal};
use egui::*;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

const PX: f32 = 96.0 / 72.0;
const GAP: f32 = 18.0;
const PAD: f32 = 28.0;
const COLORS: [Rgba; 5] = [[17, 18, 20, 255], [229, 72, 77, 255], [110, 63, 224, 255], [48, 164, 108, 255], [255, 197, 61, 255]];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tool {
    Select,
    Text,
    Draw,
    Highlight,
    Redact,
}

#[derive(Clone, Copy, PartialEq)]
enum Fit {
    Page,
    Width,
    /// what a document opens at: the page's width, but no more than 125%
    Reading,
}

struct SrcMeta {
    geoms: Vec<PageGeom>,
    chapters: Vec<(String, usize)>,
}

struct Tex {
    tex: TextureHandle,
    used: u64,
    /// when it arrived, for the fade-in
    born: f64,
}

#[derive(Clone, Copy)]
struct Anchor {
    page: usize,
    fx: f32,
    fy: f32,
    /// where the anchor point should sit, relative to the view's top-left
    vx: f32,
    vy: f32,
}

struct ZoomAnim {
    from: f32,
    to: f32,
    t0: f64,
    dur: f64,
    anchor: Anchor,
}

enum Drag {
    None,
    Move { pid: u64, mid: u64, start: Mark, from: [f32; 2], moved: bool },
    Resize { pid: u64, mid: u64, start: Mark, from: [f32; 2], w0: f32, moved: bool },
    Ink { pid: u64, mid: u64 },
    Rect { pid: u64, tool: Tool, a: [f32; 2], b: [f32; 2] },
    Pan { last: Pos2 },
    Scrollbar { grab: f32 },
    Thumbs { ids: Vec<u64>, over: Option<usize> },
}

#[derive(Clone)]
struct Hit {
    pid: u64,
    n: usize,
    src: usize,
    idx: usize,
    at: usize,
    len: usize,
}

#[derive(Default)]
struct Find {
    open: bool,
    focus: bool,
    q: String,
    searched: String,
    hits: Vec<Hit>,
    cur: usize,
    changed: f64,
    stale: bool,
    tag: u64,
    /// page id, all rects on the page, rects of the current hit
    rects: Option<(u64, Vec<[f32; 4]>, Vec<[f32; 4]>)>,
    want_jump: bool,
    pulse: f64,
    shake: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum PagesSel {
    All,
    Selected,
    Custom,
}
#[derive(Clone, Copy, PartialEq)]
enum Split {
    One,
    Ranges,
    Every,
    Chapters,
    Single,
}
#[derive(Clone, Copy, PartialEq)]
enum Fmt {
    Pdf,
    Png,
    Jpg,
}

struct ExportDlg {
    pages: PagesSel,
    custom: String,
    split: Split,
    every: String,
    fmt: Fmt,
    dpi: f32,
    focus_custom: bool,
}

enum Pending {
    Open(Vec<PathBuf>),
    CloseTab(u64),
    CloseWindow,
}

struct Confirm {
    title: String,
    text: String,
    ok: String,
    action: Pending,
}

struct OpenGroup {
    /// the tab this opens into
    tab: u64,
    paths: Vec<PathBuf>,
    replace: bool,
    at: Option<usize>,
    ids: Vec<u64>,
    names: Vec<String>,
    got: HashMap<u64, Result<engine::OpenInfo, String>>,
}

/// Something a context-menu item does.
#[derive(Clone, Copy)]
enum Act {
    RotL,
    RotR,
    Dup,
    Blank(usize),
    InsertPdf(usize),
    ExportSel,
    Delete,
    EditOn,
    CopyMark(u64, u64),
    DupMark(u64, u64),
    Front(u64, u64),
    DelMark(u64, u64),
    Paste(u64),
    CloseTab(u64),
    CloseOthers(u64),
    TabToWindow(u64),
}

struct MenuItem {
    label: String,
    kbd: &'static str,
    danger: bool,
    disabled: bool,
    /// None draws a separator line
    act: Option<Act>,
}

struct Menu {
    at: Pos2,
    items: Vec<MenuItem>,
    t0: f64,
}

fn item(label: impl Into<String>, kbd: &'static str, act: Act) -> MenuItem {
    MenuItem { label: label.into(), kbd, danger: false, disabled: false, act: Some(act) }
}
fn sep() -> MenuItem {
    MenuItem { label: String::new(), kbd: "", danger: false, disabled: false, act: None }
}

#[derive(Clone, Copy, PartialEq)]
enum AskDefault {
    Pending,
    Open,
    Done,
}

/// What the updater is doing, shown in Settings.
#[derive(Clone, PartialEq)]
enum UpdStatus {
    Checking,
    UpToDate,
    Downloading(f32),
    Ready(String),
    Failed,
    DevBuild,
}

pub enum UpdMsg {
    UpToDate,
    /// a newer version exists and is downloading
    Found(String),
    Progress(f32),
    Ready(String),
    Failed,
}

/// Everything that belongs to one open document. The active tab's state lives directly in
/// `App`; the others wait here and are swapped in when you switch tabs.
#[derive(Default)]
struct DocTab {
    sources: HashMap<usize, SrcMeta>,
    pages: Vec<Page>,
    name: String,
    paths: Vec<PathBuf>,
    undo: Vec<Vec<Page>>,
    redo: Vec<Vec<Page>>,
    zoom: f32,
    fit: Option<Fit>,
    scroll: Vec2,
    settle_t: f64,
    level: u32,
    prev_level: u32,
    cur: usize,
    side_reveal: Option<usize>,
    edit: bool,
    sel: BTreeSet<u64>,
    sel_anchor: Option<u64>,
    mark_sel: Option<(u64, u64)>,
    find: Find,
    index: HashMap<(usize, usize), Vec<char>>,
    indexing: HashSet<(usize, usize)>,
    chars: HashMap<(usize, usize), Vec<[f32; 4]>>,
    chars_req: HashSet<(usize, usize)>,
    page_input: String,
    seen: HashMap<u64, f64>,
    page_seen: HashMap<u64, f64>,
    thumb_pos: HashMap<u64, (f32, f32, f64)>,
    spins: HashMap<u64, (u16, f32, f64)>,
    doc_t0: f64,
}

impl DocTab {
    fn empty() -> Self {
        DocTab { zoom: 1.0, fit: Some(Fit::Page), page_input: "1".into(), doc_t0: -10.0, ..Default::default() }
    }
}

struct TabMeta {
    id: u64,
    /// the tab's document while it isn't the active one
    doc: DocTab,
    /// when it opened / started closing, for the tab strip's animations
    opened: f64,
    closing: Option<f64>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum OpenIn {
    Tabs,
    Windows,
}

pub struct App {
    eng: Engine,
    sources: HashMap<usize, SrcMeta>,
    pages: Vec<Page>,
    name: String,
    nid: u64,
    undo: Vec<Vec<Page>>,
    redo: Vec<Vec<Page>>,

    zoom: f32,
    fit: Option<Fit>,
    anim: Option<ZoomAnim>,
    scroll: Vec2,
    settle_t: f64,
    level: u32,
    prev_level: u32,
    view: Rect,
    last_view_size: Vec2,
    cur: usize,
    tiles: HashMap<TileKey, Tex>,
    thumbs: HashMap<ThumbKey, Tex>,
    frame: u64,

    sidebar: bool,
    side_reveal: Option<usize>,
    edit: bool,
    tool: Tool,
    color: Rgba,
    size: f32,
    sel: BTreeSet<u64>,
    sel_anchor: Option<u64>,
    mark_sel: Option<(u64, u64)>,
    editing: Option<(u64, u64)>,
    edit_buf: String,
    edit_focus: bool,
    drag: Drag,
    clip: Option<Mark>,
    nudge_t: f64,
    ctx_target: Option<(u64, Option<u64>)>,

    find: Find,
    index: HashMap<(usize, usize), Vec<char>>,

    export: Option<ExportDlg>,
    confirm: Option<Confirm>,
    toast: Option<(String, f64)>,
    busy: Option<(String, f32)>,
    export_id: u64,

    groups: Vec<OpenGroup>,
    seq: u64,
    page_input: String,
    zoom_hud: f64,
    page_hud: f64,
    tip_shown: bool,
    update: Option<String>,
    upd_rx: Option<Receiver<UpdMsg>>,
    fatal: Option<String>,
    visible: Vec<(usize, Rect)>,
    edit_rect: Option<Rect>,
    edit_created: bool,
    side_thumb_wants: Vec<ThumbKey>,
    side_reveal_pending: Option<usize>,
    top_extra: f32,
    start_t: f64,
    title: String,
    chars: HashMap<(usize, usize), Vec<[f32; 4]>>,
    menu: Option<Menu>,
    /// when each page (by id) first appeared, for the fade-in of new pages and thumbnails
    seen: HashMap<u64, f64>,
    page_seen: HashMap<u64, f64>,
    /// last top of each thumbnail, the offset it is gliding away from, and since when
    thumb_pos: HashMap<u64, (f32, f32, f64)>,
    /// pages fading out before they're removed
    deleting: Option<(HashSet<u64>, f64)>,
    /// pages turning after a rotate: previous rotation, degrees turned, start time
    spins: HashMap<u64, (u16, f32, f64)>,
    now: f64,
    chars_req: HashSet<(usize, usize)>,
    indexing: HashSet<(usize, usize)>,
    focus_page_input: bool,
    upd_auto: bool,
    export_seq: u64,
    ask_default: AskDefault,
    ask_never: bool,
    upd_restart_at: Option<f64>,
    select_page_input: bool,
    doc_t0: f64,
    paths: Vec<PathBuf>,
    tabs: Vec<TabMeta>,
    active: usize,
    tab_seq: u64,
    open_in: OpenIn,
    settings_open: Option<f64>,
    tab_drag: Option<(u64, f32)>,
    closing_window: bool,
    inbox: Option<Receiver<Vec<PathBuf>>>,
    upd_status: UpdStatus,
    gear_rect: Rect,
    tab_cycle: Option<bool>,
    tab_drag_pos: Pos2,
    tab_out: bool,
    geom_init: bool,
    geom_saved: Option<[f32; 5]>,
    geom_dirty_t: f64,
    vis_since: HashMap<u64, f64>,
    upd_pill: Option<(String, f32)>,
    resize_t: f64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, files: Vec<PathBuf>, upd_rx: Option<Receiver<UpdMsg>>, inbox: Option<Receiver<Vec<PathBuf>>>) -> Self {
        theme::install(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let (eng, fatal) = match Engine::start(move || ctx.request_repaint()) {
            Ok(e) => (e, None),
            Err(e) => {
                // keep the UI alive with a dead engine so the error can be shown
                let (_tx, rx) = std::sync::mpsc::channel();
                (Engine { shared: Default::default(), rx }, Some(format!("Couldn't load the PDF engine (pdfium.dll). Reinstall Previ.\n\n{e}")))
            }
        };
        let mut app = App {
            eng,
            sources: HashMap::new(),
            pages: vec![],
            name: String::new(),
            nid: 1,
            undo: vec![],
            redo: vec![],
            zoom: 1.0,
            fit: Some(Fit::Page),
            anim: None,
            scroll: Vec2::ZERO,
            settle_t: 0.0,
            level: 0,
            prev_level: 0,
            view: Rect::NOTHING,
            last_view_size: Vec2::ZERO,
            cur: 0,
            tiles: HashMap::new(),
            thumbs: HashMap::new(),
            frame: 0,
            sidebar: false,
            side_reveal: None,
            edit: false,
            tool: Tool::Select,
            color: COLORS[0],
            size: 14.0,
            sel: BTreeSet::new(),
            sel_anchor: None,
            mark_sel: None,
            editing: None,
            edit_buf: String::new(),
            edit_focus: false,
            drag: Drag::None,
            clip: None,
            nudge_t: 0.0,
            ctx_target: None,
            find: Find::default(),
            index: HashMap::new(),
            export: None,
            confirm: None,
            toast: None,
            busy: None,
            export_id: 0,
            groups: vec![],
            seq: 0,
            page_input: "1".into(),
            zoom_hud: -10.0,
            page_hud: -10.0,
            tip_shown: false,
            update: None,
            upd_rx,
            fatal,
            visible: vec![],
            edit_rect: None,
            edit_created: false,
            side_thumb_wants: vec![],
            side_reveal_pending: None,
            top_extra: 0.0,
            start_t: -1.0,
            title: String::new(),
            chars: HashMap::new(),
            menu: None,
            seen: HashMap::new(),
            page_seen: HashMap::new(),
            thumb_pos: HashMap::new(),
            deleting: None,
            spins: HashMap::new(),
            now: 0.0,
            chars_req: HashSet::new(),
            indexing: HashSet::new(),
            focus_page_input: false,
            upd_auto: false,
            export_seq: 0,
            ask_default: {
                // opened by double-clicking a PDF: Previ is clearly the PDF app, stop asking
                if !files.is_empty() {
                    crate::shell::set_flag("never_ask_default");
                }
                if crate::shell::flag("never_ask_default") || crate::shell::is_default() {
                    AskDefault::Done
                } else {
                    AskDefault::Pending
                }
            },
            ask_never: false,
            upd_restart_at: None,
            select_page_input: false,
            paths: vec![],
            tabs: vec![TabMeta { id: 1, doc: DocTab::default(), opened: -10.0, closing: None }],
            active: 0,
            tab_seq: 1,
            open_in: OpenIn::Tabs,
            settings_open: None,
            tab_drag: None,
            closing_window: false,
            inbox,
            gear_rect: Rect::NOTHING,
            tab_cycle: None,
            tab_drag_pos: Pos2::ZERO,
            tab_out: false,
            geom_init: false,
            geom_saved: None,
            geom_dirty_t: 0.0,
            vis_since: HashMap::new(),
            upd_pill: None,
            resize_t: 0.0,
            upd_status: if crate::updates::update_url().is_some() { UpdStatus::Checking } else { UpdStatus::DevBuild },
            doc_t0: -10.0,
        };
        if !files.is_empty() {
            app.open_docs(files);
        }
        if cfg!(debug_assertions) && std::env::var_os("PREVI_FAKE_UPDATE").is_some() {
            app.upd_pill = Some(("Updating Previ".into(), 0.45));
        }
        app
    }

    // ------------------------------------------------------------ tabs

    /// Exchanges the active document's state with `d`.
    fn swap_doc(&mut self, d: &mut DocTab) {
        use std::mem::swap;
        swap(&mut self.sources, &mut d.sources);
        swap(&mut self.pages, &mut d.pages);
        swap(&mut self.name, &mut d.name);
        swap(&mut self.paths, &mut d.paths);
        swap(&mut self.undo, &mut d.undo);
        swap(&mut self.redo, &mut d.redo);
        swap(&mut self.zoom, &mut d.zoom);
        swap(&mut self.fit, &mut d.fit);
        swap(&mut self.scroll, &mut d.scroll);
        swap(&mut self.settle_t, &mut d.settle_t);
        swap(&mut self.level, &mut d.level);
        swap(&mut self.prev_level, &mut d.prev_level);
        swap(&mut self.cur, &mut d.cur);
        swap(&mut self.side_reveal, &mut d.side_reveal);
        swap(&mut self.edit, &mut d.edit);
        swap(&mut self.sel, &mut d.sel);
        swap(&mut self.sel_anchor, &mut d.sel_anchor);
        swap(&mut self.mark_sel, &mut d.mark_sel);
        swap(&mut self.find, &mut d.find);
        swap(&mut self.index, &mut d.index);
        swap(&mut self.indexing, &mut d.indexing);
        swap(&mut self.chars, &mut d.chars);
        swap(&mut self.chars_req, &mut d.chars_req);
        swap(&mut self.page_input, &mut d.page_input);
        swap(&mut self.seen, &mut d.seen);
        swap(&mut self.page_seen, &mut d.page_seen);
        swap(&mut self.thumb_pos, &mut d.thumb_pos);
        swap(&mut self.spins, &mut d.spins);
        swap(&mut self.doc_t0, &mut d.doc_t0);
    }
    /// Leaves the active document in a clean state before it's put away.
    fn settle_active(&mut self) {
        self.commit_text();
        self.editing = None;
        self.drag = Drag::None;
        self.menu = None;
        self.deleting = None;
        if let Some(a) = self.anim.take() {
            self.zoom = a.to;
        }
        self.visible.clear();
    }
    fn switch_tab(&mut self, i: usize) {
        if i == self.active || i >= self.tabs.len() || self.tabs[i].closing.is_some() {
            return;
        }
        self.settle_active();
        let mut d = std::mem::take(&mut self.tabs[self.active].doc);
        self.swap_doc(&mut d);
        self.tabs[self.active].doc = d;
        let mut d = std::mem::take(&mut self.tabs[i].doc);
        self.swap_doc(&mut d);
        self.tabs[i].doc = d;
        self.active = i;
        self.title.clear();
    }
    /// Opens an empty tab next to the current one and makes it active.
    fn new_tab(&mut self) {
        self.tab_seq += 1;
        let t = TabMeta { id: self.tab_seq, doc: DocTab::empty(), opened: self.now, closing: None };
        let at = self.active + 1;
        self.tabs.insert(at, t);
        // the new tab's slot holds an empty document; switch_tab swaps it in
        self.switch_tab_raw(at);
    }
    fn switch_tab_raw(&mut self, i: usize) {
        // like switch_tab, for a tab index that was just shifted by an insert
        self.settle_active();
        let cur = if i <= self.active { self.active + 1 } else { self.active };
        let mut d = std::mem::take(&mut self.tabs[cur].doc);
        self.swap_doc(&mut d);
        self.tabs[cur].doc = d;
        let mut d = std::mem::take(&mut self.tabs[i].doc);
        self.swap_doc(&mut d);
        self.tabs[i].doc = d;
        self.active = i;
        self.title.clear();
    }
    fn tab_dirty(&self, i: usize) -> bool {
        if i == self.active {
            !self.undo.is_empty()
        } else {
            !self.tabs[i].doc.undo.is_empty()
        }
    }
    fn tab_name(&self, i: usize) -> String {
        let n = if i == self.active { &self.name } else { &self.tabs[i].doc.name };
        if n.is_empty() {
            "New tab".into()
        } else {
            n.clone()
        }
    }
    fn tab_index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }
    /// Asks before closing a tab with unexported changes.
    fn request_close_tab(&mut self, ctx: &Context, i: usize) {
        if self.tab_dirty(i) {
            let name = self.tab_name(i);
            self.confirm = Some(Confirm { title: format!("Close {name}?"), text: "Your changes haven't been exported and will be lost.".into(), ok: "Close without exporting".into(), action: Pending::CloseTab(self.tabs[i].id) });
            return;
        }
        self.close_tab(ctx, i);
    }
    fn close_tab(&mut self, ctx: &Context, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        // the last tab just empties, back to the start screen
        if self.tabs.iter().filter(|t| t.closing.is_none()).count() <= 1 {
            if i == self.active {
                self.reset_doc();
            }
            return;
        }
        if i == self.active {
            // move to a neighbour first
            let next = (i + 1..self.tabs.len()).chain((0..i).rev()).find(|k| self.tabs[*k].closing.is_none()).unwrap();
            self.switch_tab(next);
        }
        let srcs: Vec<usize> = self.tabs[i].doc.sources.keys().copied().collect();
        for s in srcs {
            self.eng.send(Req::Close { src: s });
        }
        self.tabs[i].doc = DocTab::default();
        self.tabs[i].closing = Some(ctx.input(|t| t.time));
        ctx.request_repaint();
    }
    /// Drops tabs whose closing animation has finished.
    fn reap_tabs(&mut self) {
        let now = self.now;
        let mut k = 0;
        while k < self.tabs.len() {
            if self.tabs[k].closing.map(|t| now - t > 0.22).unwrap_or(false) && k != self.active {
                self.tabs.remove(k);
                if self.active > k {
                    self.active -= 1;
                }
            } else {
                k += 1;
            }
        }
    }
    fn any_dirty(&self) -> bool {
        (0..self.tabs.len()).any(|i| self.tabs[i].closing.is_none() && self.tab_dirty(i))
    }
    /// The files open in every tab, for reopening them after an update restart.
    fn open_files(&self) -> Vec<PathBuf> {
        let mut out = vec![];
        for (i, t) in self.tabs.iter().enumerate() {
            if t.closing.is_some() {
                continue;
            }
            let p = if i == self.active { &self.paths } else { &t.doc.paths };
            out.extend(p.iter().take(1).cloned());
        }
        out
    }
    /// Opens files in a separate Previ window each.
    fn spawn_windows(&self, paths: &[PathBuf]) {
        if let Ok(exe) = std::env::current_exe() {
            for p in paths {
                let _ = std::process::Command::new(&exe).arg("--new-window").arg(p).spawn();
            }
        }
    }

    fn id(&mut self) -> u64 {
        self.nid += 1;
        self.nid
    }
    fn dirty(&self) -> bool {
        !self.undo.is_empty()
    }
    fn toast(&mut self, ctx: &Context, s: impl Into<String>) {
        self.toast = Some((s.into(), ctx.input(|i| i.time)));
    }
    fn snapshot(&mut self) {
        self.undo.push(self.pages.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    fn restore(&mut self, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(p) = from.pop() {
            to.push(std::mem::replace(&mut self.pages, p));
            self.mark_sel = None;
            self.editing = None;
            self.sel.retain(|id| self.pages.iter().any(|p| p.id == *id));
            self.cur = self.cur.min(self.pages.len().saturating_sub(1));
        }
    }

    // ------------------------------------------------------------ geometry

    fn base(&self, pg: &Page) -> (f32, f32) {
        if let Some(b) = pg.blank {
            return b;
        }
        pg.src
            .and_then(|(s, i)| self.sources.get(&s).and_then(|m| m.geoms.get(i)))
            .map(|g| (g.w, g.h))
            .unwrap_or((612.0, 792.0))
    }
    fn disp(&self, pg: &Page) -> (f32, f32) {
        let (w, h) = self.base(pg);
        if pg.rot % 180 == 90 {
            (h, w)
        } else {
            (w, h)
        }
    }
    /// Page rectangles in content space (logical px), snapped to device pixels.
    fn layout(&self, z: f32, ppp: f32) -> (Vec<Rect>, Vec2) {
        // Same as the web version: pages in one column, centred when they fit (with 28px
        // padding each side), otherwise starting 28px from the left; 28px above the first page
        // (76px in edit mode), 18px between pages and 45% of the view height after the last.
        let vw = self.view.width().max(100.0);
        let vh = self.view.height().max(100.0);
        let snap = |v: f32| (v * ppp).round() / ppp;
        let mut y = PAD + self.top_extra;
        let mut max_row = vw;
        let mut out = Vec::with_capacity(self.pages.len());
        for pg in &self.pages {
            let (w, h) = self.disp(pg);
            let (w, h) = (snap(w * z * PX), snap(h * z * PX));
            max_row = max_row.max(w + 2.0 * PAD);
            let x = if w <= vw - 2.0 * PAD { snap((vw - w) / 2.0) } else { PAD };
            out.push(Rect::from_min_size(pos2(x, snap(y)), vec2(w, h)));
            y += h + GAP;
        }
        let total = vec2(max_row, y - GAP + vh * 0.45);
        (out, total)
    }
    /// A page's width in device pixels at render level `lv` (zoom × 100 000), computed exactly
    /// like `layout` so tiles and the drawn page agree to the pixel.
    fn page_px(&self, pg: &Page, lv: u32, ppp: f32) -> u32 {
        let (w, _) = self.disp(pg);
        ((w * (lv as f32 / 1e5) * PX) * ppp).round().max(1.0) as u32
    }
    fn page_at(rects: &[Rect], y: f32) -> usize {
        let i = rects.partition_point(|r| r.min.y <= y);
        i.saturating_sub(1)
    }
    fn clamp_scroll(&mut self, total: Vec2) {
        let max = (total - self.view.size()).max(Vec2::ZERO);
        self.scroll = self.scroll.clamp(Vec2::ZERO, max);
    }
    /// The zoom anchor, like the web version's startSession: the point under (vx, vy) is held
    /// still while zooming. If that point is beside or below the page it is moved onto the
    /// page's edge, so zooming never drifts into the empty space around a page.
    fn anchor_at(&self, rects: &[Rect], mut vx: f32, mut vy: f32) -> Option<Anchor> {
        if rects.is_empty() {
            return None;
        }
        let x = self.scroll.x + vx;
        let y = self.scroll.y + vy;
        let i = Self::page_at(rects, y);
        let r = rects[i];
        if x < r.min.x {
            vx += r.min.x - x;
        } else if x > r.max.x {
            vx -= x - r.max.x;
        }
        if y > r.max.y {
            vy -= y - r.max.y;
        }
        let cl = |v: f32| v.clamp(0.0, 1.0);
        Some(Anchor { page: i, fx: cl((x - r.min.x) / r.width()), fy: cl((y - r.min.y) / r.height()), vx, vy })
    }
    fn apply_zoom(&mut self, z: f32, a: Option<Anchor>, ppp: f32) {
        self.zoom = z.clamp(0.1, 6.0);
        let (rects, total) = self.layout(self.zoom, ppp);
        if let Some(a) = a {
            if let Some(r) = rects.get(a.page) {
                self.scroll = vec2(r.min.x + a.fx * r.width() - a.vx, r.min.y + a.fy * r.height() - a.vy);
            }
        }
        self.clamp_scroll(total);
        self.scroll = (self.scroll * ppp).round() / ppp;
    }
    /// Smoothly zooms to `to`, keeping the page under the view centre (or `a`) in place.
    fn zoom_to(&mut self, ctx: &Context, to: f32, a: Option<Anchor>, dur: f64) {
        let to = to.clamp(0.1, 6.0);
        let now = ctx.input(|i| i.time);
        let ppp = ctx.pixels_per_point();
        let anchor = match (&self.anim, a) {
            (_, Some(a)) => Some(a),
            (Some(an), None) => Some(an.anchor),
            (None, None) => {
                let (rects, _) = self.layout(self.zoom, ppp);
                self.anchor_at(&rects, self.view.width() / 2.0, self.view.height() / 2.0)
            }
        };
        let Some(anchor) = anchor else { return };
        if dur <= 0.0 {
            self.anim = None;
            self.apply_zoom(to, Some(anchor), ppp);
            self.settle_t = now;
            return;
        }
        self.anim = Some(ZoomAnim { from: self.zoom, to, t0: now, dur, anchor });
        self.zoom_hud = now;
    }
    fn pending_zoom(&self) -> f32 {
        self.anim.as_ref().map(|a| a.to).unwrap_or(self.zoom)
    }
    fn fit_value(&self, f: Fit) -> f32 {
        let Some(pg) = self.pages.get(self.cur) else { return 1.0 };
        let (w, h) = self.disp(pg);
        let fw = (self.view.width() - 64.0) / (w * PX);
        match f {
            Fit::Width => fw.min(1.6),
            Fit::Reading => fw.min(1.25).max(fw.min((self.view.height() - 48.0) / (h * PX))),
            Fit::Page => fw.min((self.view.height() - 48.0) / (h * PX)).min(3.0),
        }
        .max(0.1)
    }
    fn do_fit(&mut self, ctx: &Context, f: Fit, animate: bool) {
        self.fit = Some(f);
        let z = self.fit_value(f);
        let ppp = ctx.pixels_per_point();
        let (rects, _) = self.layout(self.zoom, ppp);
        let a = rects.get(self.cur).map(|r| {
            let top = r.min.y - self.scroll.y;
            if f == Fit::Page || top >= -4.0 {
                // bring the page's top to 20px below the bar
                Anchor { page: self.cur, fx: 0.5, fy: 0.0, vx: self.view.width() / 2.0, vy: 20.0 }
            } else {
                self.anchor_at(&rects, self.view.width() / 2.0, (self.view.height() / 2.0).min(120.0)).unwrap()
            }
        });
        self.zoom_to(ctx, z, a, if animate { 0.24 } else { 0.0 });
    }
    fn goto(&mut self, ctx: &Context, i: usize) {
        if self.pages.is_empty() {
            return;
        }
        let i = i.min(self.pages.len() - 1);
        let (rects, total) = self.layout(self.zoom, ctx.pixels_per_point());
        self.scroll.y = rects[i].min.y - 18.0;
        self.clamp_scroll(total);
        self.cur = i;
        self.page_input = (i + 1).to_string();
        self.side_reveal = Some(i);
    }
    fn to_page(pg_rot: u16, base: (f32, f32), r: Rect, p: Pos2) -> [f32; 2] {
        let (w, h) = base;
        let (dw, _) = if pg_rot % 180 == 90 { (h, w) } else { (w, h) };
        let s = r.width() / dw;
        let u = (p - r.min) / s;
        match pg_rot % 360 {
            90 => [u.y, h - u.x],
            180 => [w - u.x, h - u.y],
            270 => [w - u.y, u.x],
            _ => [u.x, u.y],
        }
    }
    fn to_screen(pg_rot: u16, base: (f32, f32), r: Rect, q: [f32; 2]) -> Pos2 {
        let (w, h) = base;
        let (dw, _) = if pg_rot % 180 == 90 { (h, w) } else { (w, h) };
        let s = r.width() / dw;
        let (x, y) = (q[0], q[1]);
        let v = match pg_rot % 360 {
            90 => vec2(h - y, x),
            180 => vec2(w - x, h - y),
            270 => vec2(y, w - x),
            _ => vec2(x, y),
        };
        r.min + v * s
    }

    // ------------------------------------------------------------ documents

    fn open_dialog(&mut self, at: Option<usize>) {
        if let Some(files) = rfd::FileDialog::new().add_filter("PDF", &["pdf", "PDF"]).set_title(if at.is_some() { "Insert PDF" } else { "Open PDF" }).pick_files() {
            match at {
                Some(_) => self.open_paths(files, at, false, false),
                None => self.open_docs(files),
            }
        }
    }
    /// True when the active tab shows nothing and nothing is loading into it.
    fn active_empty(&self) -> bool {
        let id = self.tabs[self.active].id;
        self.pages.is_empty() && !self.groups.iter().any(|g| g.tab == id)
    }
    /// Opens each PDF as its own document: in a new tab (or the current one, if it's empty),
    /// or in a new window when the "open in windows" setting is on.
    pub fn open_docs(&mut self, paths: Vec<PathBuf>) {
        let paths: Vec<PathBuf> = paths.into_iter().filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("pdf")).unwrap_or(false)).collect();
        for (k, p) in paths.into_iter().enumerate() {
            // already open? just show it
            if let Some(i) = (0..self.tabs.len()).find(|&i| self.tabs[i].closing.is_none() && (if i == self.active { &self.paths } else { &self.tabs[i].doc.paths }).first() == Some(&p)) {
                self.switch_tab(i);
                continue;
            }
            if !self.active_empty() {
                if self.open_in == OpenIn::Windows {
                    self.spawn_windows(&[p]);
                    continue;
                }
                self.new_tab();
            }
            let _ = k;
            self.open_paths(vec![p], None, true, false);
        }
    }
    fn open_paths(&mut self, paths: Vec<PathBuf>, at: Option<usize>, replace: bool, ask: bool) {
        let paths: Vec<PathBuf> = paths.into_iter().filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("pdf")).unwrap_or(false)).collect();
        if paths.is_empty() || self.fatal.is_some() {
            return;
        }
        if replace && ask && self.dirty() && !self.pages.is_empty() {
            let n = paths[0].file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            self.confirm = Some(Confirm {
                title: format!("Open {n}?"),
                text: format!("Your changes to {} haven't been exported and will be lost.", self.name),
                ok: "Discard and open".into(),
                action: Pending::Open(paths),
            });
            return;
        }
        let mut g = OpenGroup { tab: self.tabs[self.active].id, paths: paths.clone(), replace, at, ids: vec![], names: vec![], got: HashMap::new() };
        for p in paths {
            match std::fs::read(&p) {
                Ok(bytes) => {
                    self.seq += 1;
                    let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Document".into());
                    g.ids.push(self.seq);
                    g.names.push(name.clone());
                    self.eng.send(Req::Open { id: self.seq, name, bytes: std::sync::Arc::new(bytes) });
                }
                Err(e) => self.toast = Some((format!("Couldn't read {}: {e}", p.display()), 0.0)),
            }
        }
        if !g.ids.is_empty() {
            self.busy = Some(("Opening".into(), -1.0));
            self.groups.push(g);
        }
    }
    fn reset_doc(&mut self) {
        for s in self.sources.keys() {
            self.eng.send(Req::Close { src: *s });
        }
        // only this document: other tabs keep their files, caches and search index
        self.sources.clear();
        self.pages.clear();
        self.name.clear();
        self.paths.clear();
        self.chars.clear();
        self.chars_req.clear();
        self.index.clear();
        self.indexing.clear();
        self.seen.clear();
        self.page_seen.clear();
        self.thumb_pos.clear();
        self.spins.clear();
        self.deleting = None;
        self.menu = None;
        self.undo.clear();
        self.redo.clear();
        self.sel.clear();
        self.mark_sel = None;
        self.editing = None;
        self.find = Find::default();
        self.cur = 0;
        self.edit = false;
        self.tool = Tool::Select;
    }
    fn finish_group(&mut self, ctx: &Context, mut g: OpenGroup) {
        // the document lands in the tab it was opened for
        match self.tab_index(g.tab) {
            Some(i) if self.tabs[i].closing.is_none() => self.switch_tab(i),
            _ => {
                for r in g.got.values().flatten() {
                    self.eng.send(Req::Close { src: r.src });
                }
                return;
            }
        }
        let mut added = vec![];
        let mut first_name = None;
        let mut errors = vec![];
        let fresh = g.replace || self.pages.is_empty();
        if fresh && g.got.values().any(|r| r.is_ok()) && !self.pages.is_empty() {
            self.reset_doc();
        }
        if !fresh {
            self.snapshot();
        }
        for (k, id) in g.ids.iter().enumerate() {
            match g.got.remove(id) {
                Some(Ok(info)) => {
                    first_name.get_or_insert(g.names[k].clone());
                    for i in 0..info.geoms.len() {
                        let pid = self.id();
                        added.push(Page { id: pid, src: Some((info.src, i)), blank: None, rot: 0, marks: vec![] });
                    }
                    self.sources.insert(info.src, SrcMeta { geoms: info.geoms, chapters: info.chapters });
                }
                Some(Err(e)) => errors.push(if e == "password" { format!("{} is password-protected", g.names[k]) } else { format!("Couldn't open {}", g.names[k]) }),
                None => {}
            }
        }
        if let Some(e) = errors.first() {
            self.toast(ctx, e.clone());
        }
        if added.is_empty() {
            if !fresh {
                self.undo.pop();
            }
            return;
        }
        let n = added.len();
        let at = if fresh { self.pages.len() } else { g.at.unwrap_or(self.pages.len()).min(self.pages.len()) };
        self.pages.splice(at..at, added);
        if fresh {
            self.name = first_name.unwrap_or_default();
            self.paths = g.paths.clone();
            self.cur = 0;
            self.scroll = Vec2::ZERO;
            self.fit = Some(Fit::Reading);
            self.zoom = self.fit_value(Fit::Reading);
            self.anim = None;
            self.settle_t = 0.0;
            self.doc_t0 = ctx.input(|i| i.time);
        } else {
            self.toast(ctx, format!("Added {n} page{}", if n > 1 { "s" } else { "" }));
        }
    }

    // ------------------------------------------------------------ page operations

    fn targets(&self) -> Vec<u64> {
        if self.sel.is_empty() {
            self.pages.get(self.cur).map(|p| vec![p.id]).unwrap_or_default()
        } else {
            self.pages.iter().filter(|p| self.sel.contains(&p.id)).map(|p| p.id).collect()
        }
    }
    fn rotate(&mut self, d: u16) {
        let t = self.targets();
        if t.is_empty() {
            return;
        }
        self.snapshot();
        let now = self.now;
        for p in self.pages.iter_mut().filter(|p| t.contains(&p.id)) {
            self.spins.insert(p.id, (p.rot, if d == 90 { 90.0 } else { -90.0 }, now));
            p.rot = (p.rot + d) % 360;
        }
    }
    fn delete_pages(&mut self, ctx: &Context) {
        let t = self.targets();
        if t.is_empty() {
            return;
        }
        if t.len() >= self.pages.len() {
            return self.toast(ctx, "A PDF needs at least one page");
        }
        // fade them out first, then remove (finish_delete)
        if self.deleting.is_none() {
            self.deleting = Some((t.into_iter().collect(), ctx.input(|i| i.time)));
            ctx.request_repaint();
        }
    }
    fn finish_delete(&mut self, ctx: &Context) {
        let Some((ids, t0)) = &self.deleting else { return };
        if self.now - t0 < 0.16 {
            ctx.request_repaint();
            return;
        }
        let ids = ids.clone();
        self.deleting = None;
        self.snapshot();
        self.pages.retain(|p| !ids.contains(&p.id));
        self.sel.clear();
        self.cur = self.cur.min(self.pages.len().saturating_sub(1));
        self.toast(ctx, format!("Deleted {} page{} · Ctrl Z to undo", ids.len(), if ids.len() > 1 { "s" } else { "" }));
    }
    /// A page's turn in progress: (previous rotation, degrees turned so far).
    fn spin_at(&self, id: u64, now: f64) -> Option<(u16, f32)> {
        let (old, delta, t0) = *self.spins.get(&id)?;
        let t = ((now - t0) / 0.34) as f32;
        (t < 1.0).then(|| (old, delta * theme::bezier(0.34, 1.3, 0.5, 1.0, t)))
    }
    /// Draws the page's previous rendering turning into its new orientation inside `r`.
    fn draw_spin(&self, p: &Painter, r: Rect, s: usize, idx: usize, (old, ang): (u16, f32)) {
        let key = ThumbKey { src: s as u32, idx: idx as u32, rot: old };
        let Some(t) = self.thumbs.get(&key) else { return };
        // the old picture has the old proportions: width and height swapped
        let size = vec2(r.height(), r.width());
        let rot = emath::Rot2::from_angle(ang.to_radians());
        let c = r.center();
        let mut mesh = egui::epaint::Mesh::with_texture(t.tex.id());
        let corners = [(-0.5, -0.5, 0.0, 0.0), (0.5, -0.5, 1.0, 0.0), (0.5, 0.5, 1.0, 1.0), (-0.5, 0.5, 0.0, 1.0)];
        for (x, y, u, v) in corners {
            mesh.vertices.push(egui::epaint::Vertex { pos: c + rot * vec2(x * size.x, y * size.y), uv: pos2(u, v), color: Color32::WHITE });
        }
        mesh.indices.extend([0, 1, 2, 0, 2, 3]);
        p.add(mesh);
    }
    fn duplicate_pages(&mut self) {
        let t = self.targets();
        let Some(last) = self.pages.iter().rposition(|p| t.contains(&p.id)) else { return };
        self.snapshot();
        let mut copies: Vec<Page> = self.pages.iter().filter(|p| t.contains(&p.id)).cloned().collect();
        for c in &mut copies {
            c.id = self.id();
            for m in &mut c.marks {
                let n = self.id();
                m.set_id(n);
            }
        }
        self.sel = copies.iter().map(|c| c.id).collect();
        self.pages.splice(last + 1..last + 1, copies);
    }
    fn insert_blank(&mut self, ctx: &Context, after: usize) {
        let Some(r) = self.pages.get(after.min(self.pages.len().saturating_sub(1))) else { return };
        let (w, h) = self.disp(r);
        self.snapshot();
        let id = self.id();
        self.pages.insert((after + 1).min(self.pages.len()), Page { id, src: None, blank: Some((w.round(), h.round())), rot: 0, marks: vec![] });
        self.sel = [id].into();
        self.toast(ctx, "Blank page added");
    }
    fn last_selected(&self) -> usize {
        self.pages.iter().rposition(|p| self.sel.contains(&p.id)).unwrap_or(self.cur)
    }

    // ------------------------------------------------------------ marks

    fn page_mut(&mut self, pid: u64) -> Option<&mut Page> {
        self.pages.iter_mut().find(|p| p.id == pid)
    }
    fn mark(&self, pid: u64, mid: u64) -> Option<&Mark> {
        self.pages.iter().find(|p| p.id == pid)?.marks.iter().find(|m| m.id() == mid)
    }
    fn mark_mut(&mut self, pid: u64, mid: u64) -> Option<&mut Mark> {
        self.page_mut(pid)?.marks.iter_mut().find(|m| m.id() == mid)
    }
    fn text_size(ctx: &Context, text: &str, size: f32) -> Vec2 {
        let font = FontId::new(size.max(1.0), FontFamily::Name("mark".into()));
        let mut w: f32 = 6.0;
        let mut n = 0;
        for line in text.split('\n') {
            n += 1;
            let g = ctx.fonts(|f| f.layout_no_wrap(line.to_string(), font.clone(), Color32::WHITE));
            w = w.max(g.size().x);
        }
        vec2(w + 2.0 * model::TEXT_PAD, n.max(1) as f32 * model::LINE * size + 2.0 * model::TEXT_PAD)
    }
    /// Bounding box of a mark in page points.
    fn bbox(ctx: &Context, m: &Mark) -> [f32; 4] {
        match m {
            Mark::Text { x, y, text, size, .. } => {
                let s = Self::text_size(ctx, text, *size);
                [*x, *y, s.x, s.y]
            }
            Mark::Ink { pts, width, .. } => {
                let (mut a, mut b) = ([f32::MAX; 2], [f32::MIN; 2]);
                for p in pts {
                    a = [a[0].min(p[0]), a[1].min(p[1])];
                    b = [b[0].max(p[0]), b[1].max(p[1])];
                }
                let w = width / 2.0;
                [a[0] - w, a[1] - w, b[0] - a[0] + 2.0 * w, b[1] - a[1] + 2.0 * w]
            }
            Mark::Highlight { r, .. } | Mark::Redact { r, .. } => *r,
        }
    }
    fn hit_mark(&self, ctx: &Context, pg: &Page, q: [f32; 2], tol: f32) -> Option<u64> {
        for m in pg.marks.iter().rev() {
            let hit = match m {
                Mark::Ink { pts, width, .. } => pts.windows(2).any(|w| seg_dist(q, w[0], w[1]) <= width / 2.0 + tol) || (pts.len() == 1 && dist(q, pts[0]) <= tol + width),
                _ => {
                    let b = Self::bbox(ctx, m);
                    q[0] >= b[0] - tol && q[0] <= b[0] + b[2] + tol && q[1] >= b[1] - tol && q[1] <= b[1] + b[3] + tol
                }
            };
            if hit {
                return Some(m.id());
            }
        }
        None
    }
    /// Debug builds only: writes the app state for automated UI tests.
    fn dump_state(&self) {
        let Some(path) = std::env::var_os("PREVI_STATE") else { return };
        let pages: Vec<String> = self.pages.iter().map(|p| format!("{}:{}:r{}:m{}{}", p.id, p.src.map(|s| s.1.to_string()).unwrap_or("blank".into()), p.rot, p.marks.len(), p.marks.iter().map(|m| match m { Mark::Text { text, .. } => format!("[T:{text}]"), Mark::Ink { .. } => "[I]".into(), Mark::Highlight { .. } => "[H]".into(), Mark::Redact { .. } => "[R]".into() }).collect::<String>())).collect();
        let s = format!(
            "cur={}\ninput={}\nzoom={:.3}\nfit={}\nscroll={:.0},{:.0}\nedit={}\ntool={:?}\nsel={:?}\nmark_sel={:?}\nediting={}\nsidebar={}\nfind_open={}\nhits={}\nhit_cur={}\nmenu={}\nexport={}\nundo={}\nredo={}\ncolor={:?}\nsize={}\npages={}\nn={}\nclip={}\ntabs={}\nactive={}\nnames={}\nconfirm={}\nsettings={}\nopen_in={}\n",
            self.cur, self.page_input, self.zoom, match self.fit { Some(Fit::Page) => "page", Some(Fit::Width) => "width", Some(Fit::Reading) => "reading", None => "none" }, self.scroll.x, self.scroll.y, self.edit, self.tool,
            self.sel.iter().filter_map(|id| self.pages.iter().position(|p| p.id == *id)).collect::<Vec<_>>(),
            self.mark_sel.map(|m| m.1), self.editing.is_some(), self.sidebar, self.find.open, self.find.hits.len(), self.find.cur,
            self.menu.as_ref().map(|m| m.items.iter().filter_map(|i| i.act.map(|_| i.label.clone())).collect::<Vec<_>>().join("|")).unwrap_or_default(),
            self.export.is_some(), self.undo.len(), self.redo.len(), self.color, self.size, pages.join(" "), self.pages.len(), self.clip.is_some(),
            self.tabs.iter().filter(|t| t.closing.is_none()).count(), self.active,
            (0..self.tabs.len()).filter(|&k| self.tabs[k].closing.is_none()).map(|k| self.tab_name(k)).collect::<Vec<_>>().join("|"),
            self.confirm.as_ref().map(|c| c.title.clone()).unwrap_or_default(), self.settings_open.is_some(), if self.open_in == OpenIn::Tabs { "tabs" } else { "windows" }
        );
        let _ = std::fs::write(path, s);
    }
    /// Asks the engine for a page's character boxes (once), for highlights that follow text.
    fn want_chars(&mut self, pg: &Page) {
        if let Some((s, i)) = pg.src {
            if !self.chars.contains_key(&(s, i)) && self.chars_req.insert((s, i)) {
                self.eng.send(Req::Chars { src: s, idx: i });
            }
        }
    }
    /// The text between two points on a page, as one rectangle per line, or None when the drag
    /// didn't start on text (then the highlight is a plain rectangle).
    fn text_span(&self, pg: &Page, a: [f32; 2], b: [f32; 2]) -> Option<Vec<[f32; 4]>> {
        let (s, i) = pg.src?;
        let boxes = self.chars.get(&(s, i))?;
        let near = |q: [f32; 2]| -> Option<(usize, f32)> {
            boxes
                .iter()
                .enumerate()
                .filter(|(_, r)| r[2] > 0.0 && r[3] > 0.0)
                .map(|(k, r)| {
                    let dx = (r[0] - q[0]).max(q[0] - (r[0] + r[2])).max(0.0);
                    let dy = (r[1] - q[1]).max(q[1] - (r[1] + r[3])).max(0.0);
                    (k, dx + dy * 4.0)
                })
                .min_by(|x, y| x.1.total_cmp(&y.1))
        };
        let (ia, da) = near(a)?;
        if da > 6.0 {
            return None;
        }
        let (ib, _) = near(b)?;
        let (lo, hi) = (ia.min(ib), ia.max(ib));
        let mut out: Vec<[f32; 4]> = vec![];
        let mut cur: Option<[f32; 4]> = None;
        for r in &boxes[lo..=hi] {
            if r[2] <= 0.0 || r[3] <= 0.0 {
                continue;
            }
            cur = match cur {
                Some(c) if (c[1] + c[3] / 2.0 - (r[1] + r[3] / 2.0)).abs() < c[3].max(r[3]) * 0.5 => {
                    let x = c[0].min(r[0]);
                    let y = c[1].min(r[1]);
                    Some([x, y, (c[0] + c[2]).max(r[0] + r[2]) - x, (c[1] + c[3]).max(r[1] + r[3]) - y])
                }
                Some(c) => {
                    out.push(c);
                    Some(*r)
                }
                None => Some(*r),
            };
        }
        out.extend(cur);
        (!out.is_empty()).then_some(out)
    }
    fn start_editing(&mut self, pid: u64, mid: u64) {
        if let Some(Mark::Text { text, .. }) = self.mark(pid, mid) {
            self.edit_buf = text.clone();
            self.editing = Some((pid, mid));
            self.mark_sel = Some((pid, mid));
            self.edit_focus = true;
        }
    }
    fn commit_text(&mut self) {
        let Some((pid, mid)) = self.editing.take() else { return };
        let buf = std::mem::take(&mut self.edit_buf);
        let old = match self.mark(pid, mid) {
            Some(Mark::Text { text, .. }) => text.clone(),
            _ => return,
        };
        if buf.trim().is_empty() {
            if !old.is_empty() {
                self.snapshot();
            }
            if let Some(p) = self.page_mut(pid) {
                p.marks.retain(|m| m.id() != mid);
            }
            self.mark_sel = None;
        } else if buf != old {
            if !old.is_empty() {
                self.snapshot();
            }
            if let Some(Mark::Text { text, .. }) = self.mark_mut(pid, mid) {
                *text = buf;
            }
        }
    }
    fn delete_mark(&mut self) {
        let Some((pid, mid)) = self.mark_sel.take() else { return };
        self.snapshot();
        if let Some(p) = self.page_mut(pid) {
            p.marks.retain(|m| m.id() != mid);
        }
    }
    fn paste_mark(&mut self, onto: Option<u64>) {
        let Some(mut m) = self.clip.clone() else { return };
        let pid = onto.or_else(|| self.pages.get(self.cur).map(|p| p.id));
        let Some(pid) = pid else { return };
        self.snapshot();
        let id = self.id();
        m.set_id(id);
        m.offset(14.0, 14.0);
        self.clip = Some(m.clone());
        if let Some(p) = self.page_mut(pid) {
            p.marks.push(m);
        }
        self.mark_sel = Some((pid, id));
    }
    fn apply_style(&mut self, color: Option<Rgba>, size: Option<f32>) {
        let Some((pid, mid)) = self.mark_sel else { return };
        let Some(m) = self.mark(pid, mid).cloned() else { return };
        let mut n = m.clone();
        match &mut n {
            Mark::Text { color: c, size: s, .. } => {
                if let Some(x) = color {
                    *c = x
                }
                if let Some(x) = size {
                    *s = x
                }
            }
            Mark::Ink { color: c, width, .. } => {
                if let Some(x) = color {
                    *c = x
                }
                if let Some(x) = size {
                    *width = (x / 7.0).max(1.0)
                }
            }
            Mark::Highlight { color: c, .. } => {
                if let Some(x) = color {
                    *c = x
                }
            }
            Mark::Redact { .. } => {}
        }
        if n != m {
            self.snapshot();
            if let Some(x) = self.mark_mut(pid, mid) {
                *x = n;
            }
        }
    }
    fn set_tool(&mut self, ctx: &Context, t: Tool) {
        self.tool = t;
        if t == Tool::Highlight && self.color == COLORS[0] {
            self.color = COLORS[4];
        }
        if t == Tool::Redact && !self.tip_shown {
            self.tip_shown = true;
            self.toast(ctx, "Drag over anything to redact it. It's permanently removed when you export.");
        }
    }
    fn set_edit(&mut self, ctx: &Context, on: bool) {
        if on && self.pages.is_empty() {
            return;
        }
        if !on {
            self.commit_text();
            self.mark_sel = None;
            self.tool = Tool::Select;
        }
        if on && !self.edit && !self.tip_shown {
            self.tip_shown = true;
            self.toast(ctx, "Tip: right-click a page or mark for more options");
        }
        self.edit = on;
    }

    // ------------------------------------------------------------ find

    /// Opens Find and starts reading the document's text in the background (only now, so just
    /// viewing a PDF costs nothing extra).
    fn open_find(&mut self) {
        self.find.open = true;
        self.find.focus = true;
        let missing: Vec<(usize, usize)> = self.pages.iter().filter_map(|p| p.src).filter(|k| !self.index.contains_key(k) && !self.indexing.contains(k)).collect();
        if !missing.is_empty() {
            self.indexing.extend(missing.iter().copied());
            // the page you're on first, then onwards
            let cur = self.pages.get(self.cur).and_then(|p| p.src);
            let mut order = missing;
            if let Some(c) = cur {
                order.sort_by_key(|k| (k.0 != c.0, if k.1 >= c.1 { k.1 - c.1 } else { usize::MAX / 2 + k.1 }));
            }
            self.eng.index(order.into_iter());
        }
    }
    fn run_search(&mut self) {
        let q: Vec<char> = self.find.q.trim().to_lowercase().chars().collect();
        let keep = self.find.hits.get(self.find.cur).map(|h| (h.pid, h.at));
        let fresh = self.find.searched != self.find.q;
        self.find.searched = self.find.q.clone();
        self.find.hits.clear();
        self.find.stale = false;
        if q.is_empty() {
            self.find.rects = None;
            return;
        }
        for (n, pg) in self.pages.iter().enumerate() {
            let Some((s, i)) = pg.src else { continue };
            let Some(text) = self.index.get(&(s, i)) else { continue };
            let mut k = 0;
            while k + q.len() <= text.len() {
                if text[k..k + q.len()] == q[..] {
                    self.find.hits.push(Hit { pid: pg.id, n, src: s, idx: i, at: k, len: q.len() });
                    k += q.len();
                } else {
                    k += 1;
                }
            }
        }
        if fresh {
            self.find.cur = self.find.hits.iter().position(|h| h.n >= self.cur).unwrap_or(0);
            self.find.want_jump = !self.find.hits.is_empty();
            self.find.rects = None;
        } else if let Some((pid, at)) = keep {
            self.find.cur = self.find.hits.iter().position(|h| h.pid == pid && h.at == at).unwrap_or(0);
        }
        if !self.find.hits.is_empty() && self.find.rects.is_none() {
            self.request_rects();
        }
    }
    fn request_rects(&mut self) {
        let Some(h) = self.find.hits.get(self.find.cur).cloned() else { return };
        let ranges: Vec<(usize, usize)> = std::iter::once((h.at, h.len)).chain(self.find.hits.iter().filter(|x| x.pid == h.pid && x.at != h.at).map(|x| (x.at, x.len))).collect();
        self.find.tag += 1;
        self.eng.send(Req::Rects { tag: self.find.tag, src: h.src, idx: h.idx, ranges });
    }
    fn step_find(&mut self, d: i32) {
        if self.find.hits.is_empty() {
            return;
        }
        let n = self.find.hits.len() as i32;
        self.find.cur = ((self.find.cur as i32 + d).rem_euclid(n)) as usize;
        self.find.want_jump = true;
        self.find.rects = None;
        self.request_rects();
    }
    fn index_done(&self) -> (usize, usize) {
        let total = self.pages.iter().filter(|p| p.src.is_some()).count();
        let have = self.pages.iter().filter(|p| p.src.map(|k| self.index.contains_key(&k)).unwrap_or(false)).count();
        (have, total)
    }

    // ------------------------------------------------------------ events from the engine

    fn pump(&mut self, ctx: &Context) {
        let mut text_arrived = false;
        while let Ok(ev) = self.eng.rx.try_recv() {
            match ev {
                Ev::Opened { id, res } => {
                    if let Some(gi) = self.groups.iter().position(|g| g.ids.contains(&id)) {
                        self.groups[gi].got.insert(id, res);
                        if self.groups[gi].got.len() == self.groups[gi].ids.len() {
                            let g = self.groups.remove(gi);
                            self.busy = None;
                            self.finish_group(ctx, g);
                        }
                    }
                }
                Ev::Tile { key, w, h, rgba } => {
                    let tex = ctx.load_texture(format!("t{key:?}"), ColorImage::from_rgba_unmultiplied([w, h], &rgba), TextureOptions::LINEAR);
                    self.tiles.insert(key, Tex { tex, used: self.frame, born: ctx.input(|i| i.time) });
                }
                Ev::Thumb { key, w, h, rgba } => {
                    let tex = ctx.load_texture(format!("p{key:?}"), ColorImage::from_rgba_unmultiplied([w, h], &rgba), TextureOptions::LINEAR);
                    self.thumbs.insert(key, Tex { tex, used: self.frame, born: ctx.input(|i| i.time) });
                }
                Ev::Text { src, idx, text } => {
                    if self.sources.contains_key(&src) {
                        self.index.insert((src, idx), text);
                        text_arrived = true;
                    }
                }
                Ev::Rects { tag, rects } => {
                    if tag == self.find.tag {
                        if let Some(h) = self.find.hits.get(self.find.cur) {
                            // first group is the current match, the rest are the page's other matches
                            let cur = rects.first().cloned().unwrap_or_default();
                            let all = rects.into_iter().skip(1).flatten().collect();
                            self.find.rects = Some((h.pid, all, cur));
                            self.find.pulse = ctx.input(|i| i.time);
                        }
                    }
                }
                Ev::Chars { src, idx, boxes } => {
                    self.chars.insert((src, idx), boxes);
                }
                Ev::Progress { id, f, label } => {
                    if id == self.export_id {
                        self.busy = Some((format!("Exporting {label}"), f));
                    }
                }
                Ev::Exported { id, res } => {
                    if id == self.export_id {
                        self.busy = None;
                        match res {
                            Ok(1) => self.toast(ctx, "Exported"),
                            Ok(n) => self.toast(ctx, format!("Exported {n} files")),
                            Err(e) => self.toast(ctx, format!("Export failed: {e}")),
                        }
                    }
                }
            }
        }
        if text_arrived && !self.find.q.trim().is_empty() {
            self.find.stale = true;
        }
        let msgs: Vec<UpdMsg> = self.upd_rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        let now = ctx.input(|i| i.time);
        // an update found right after launch is installed straight away and your files reopen;
        // only unexported edits make it wait (then the banner offers the restart)
        let can_auto = !self.any_dirty() && (self.start_t < 0.0 || now - self.start_t < 30.0 || self.pages.is_empty());
        if self.upd_auto && self.any_dirty() {
            self.upd_auto = false;
            self.upd_pill = None;
        }
        for m in msgs {
            match m {
                UpdMsg::UpToDate => self.upd_status = UpdStatus::UpToDate,
                UpdMsg::Found(_) => {
                    self.upd_status = UpdStatus::Downloading(0.0);
                    if can_auto {
                        self.upd_auto = true;
                        self.upd_pill = Some(("Updating Previ".into(), 0.0));
                    }
                }
                UpdMsg::Progress(f) => {
                    self.upd_status = UpdStatus::Downloading(f);
                    if self.upd_auto {
                        self.upd_pill = Some(("Updating Previ".into(), f.clamp(0.0, 1.0)));
                    }
                }
                UpdMsg::Ready(v) => {
                    self.upd_status = UpdStatus::Ready(v.clone());
                    if self.upd_auto && !self.any_dirty() {
                        self.upd_pill = Some(("Restarting".into(), 1.0));
                        self.upd_restart_at = Some(now + 0.4);
                    } else {
                        self.update = Some(v);
                    }
                }
                UpdMsg::Failed => {
                    self.upd_status = UpdStatus::Failed;
                    if self.upd_auto {
                        self.upd_auto = false;
                        self.upd_pill = None;
                    }
                }
            }
        }
        // files sent from Explorer to this running window
        let incoming: Vec<Vec<PathBuf>> = self.inbox.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        for paths in incoming {
            self.open_docs(paths);
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if let Some(t) = self.upd_restart_at {
            if ctx.input(|i| i.time) >= t {
                self.upd_restart_at = None;
                crate::updates::restart_into_update(self.open_files());
            } else {
                ctx.request_repaint();
            }
        }
    }
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}
fn seg_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    if l == 0.0 {
        return dist(p, a);
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0);
    dist(p, [a[0] + t * dx, a[1] + t * dy])
}
fn c32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}
fn simplify(pts: &[[f32; 2]], tol: f32) -> Vec<[f32; 2]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for p in &pts[1..pts.len() - 1] {
        if dist(*p, *out.last().unwrap()) > tol {
            out.push(*p);
        }
    }
    out.push(*pts.last().unwrap());
    out
}

include!("ui.rs");

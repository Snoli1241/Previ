//! Draws highlights with a real "multiply" blend, like a marker on paper: black text under a
//! highlight stays black and crisp, only the white paper takes the colour. egui itself only
//! does normal alpha blending, so this is a tiny OpenGL pass run as a paint callback.
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use egui::{Color32, PaintCallback, Rect};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
pub struct Quad {
    pub rect: Rect,
    pub color: Color32,
    /// 0..1, how strongly the colour is applied
    pub strength: f32,
    pub radius: f32,
}

struct Prog {
    prog: glow::Program,
    vao: Option<glow::VertexArray>,
    vbo: glow::Buffer,
    locs: [u32; 4],
}

static PROG: Mutex<Option<Result<Prog, ()>>> = Mutex::new(None);

/// A paint callback covering `clip` that multiplies the given quads into what is already drawn.
pub fn callback(clip: Rect, quads: Vec<Quad>) -> PaintCallback {
    PaintCallback {
        rect: clip,
        callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| unsafe {
            draw(painter.gl(), &info, &quads);
        })),
    }
}

unsafe fn build(gl: &glow::Context) -> Result<Prog, ()> {
    let sv = egui_glow::ShaderVersion::get(gl);
    let (vin, vout, fin, frag_out, frag_decl, prec) = if sv.is_new_shader_interface() {
        ("in", "out", "in", "o_color", "out vec4 o_color;\n", if sv.is_embedded() { "precision mediump float;\n" } else { "" })
    } else {
        ("attribute", "varying", "varying", "gl_FragColor", "", if sv.is_embedded() { "precision mediump float;\n" } else { "" })
    };
    let vs = format!(
        "{}{prec}{vin} vec2 a_pos; {vin} vec2 a_local; {vin} vec2 a_half; {vin} vec4 a_col;\n\
         {vout} vec2 v_local; {vout} vec2 v_half; {vout} vec4 v_col;\n\
         void main() {{ v_local = a_local; v_half = a_half; v_col = a_col; gl_Position = vec4(a_pos, 0.0, 1.0); }}\n",
        sv.version_declaration()
    );
    let fs = format!(
        "{}{prec}{frag_decl}{fin} vec2 v_local; {fin} vec2 v_half; {fin} vec4 v_col;\n\
         void main() {{\n\
           float r = v_col.a;\n\
           vec2 q = abs(v_local) - v_half + vec2(r);\n\
           float d = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;\n\
           float a = clamp(0.5 - d, 0.0, 1.0);\n\
           {frag_out} = vec4(mix(vec3(1.0), v_col.rgb, a), 1.0);\n\
         }}\n",
        sv.version_declaration()
    );
    let prog = gl.create_program().map_err(|_| ())?;
    let mut shaders = vec![];
    for (kind, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
        let s = gl.create_shader(kind).map_err(|_| ())?;
        gl.shader_source(s, &src);
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            return Err(());
        }
        gl.attach_shader(prog, s);
        shaders.push(s);
    }
    for (i, n) in ["a_pos", "a_local", "a_half", "a_col"].iter().enumerate() {
        gl.bind_attrib_location(prog, i as u32, n);
    }
    gl.link_program(prog);
    for s in shaders {
        gl.detach_shader(prog, s);
        gl.delete_shader(s);
    }
    if !gl.get_program_link_status(prog) {
        return Err(());
    }
    let vao = if sv.is_new_shader_interface() { gl.create_vertex_array().ok() } else { None };
    let vbo = gl.create_buffer().map_err(|_| ())?;
    Ok(Prog { prog, vao, vbo, locs: [0, 1, 2, 3] })
}

unsafe fn draw(gl: &glow::Context, info: &egui::PaintCallbackInfo, quads: &[Quad]) {
    if quads.is_empty() {
        return;
    }
    let mut lock = PROG.lock().unwrap();
    if lock.is_none() {
        *lock = Some(build(gl));
    }
    let Some(Ok(p)) = lock.as_ref() else { return };
    let ppp = info.pixels_per_point;
    let vp = info.viewport;
    let (w, h) = (vp.width() * ppp, vp.height() * ppp);
    // 12 floats per vertex: pos(2) local(2) half(2) col(4) + pad(2) kept simple: 10 used
    let mut v: Vec<f32> = Vec::with_capacity(quads.len() * 6 * 10);
    for q in quads {
        let r = q.rect;
        let x0 = (r.min.x - vp.min.x) * ppp;
        let y0 = (r.min.y - vp.min.y) * ppp;
        let x1 = (r.max.x - vp.min.x) * ppp;
        let y1 = (r.max.y - vp.min.y) * ppp;
        let (hx, hy) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
        let c = q.color;
        let s = q.strength.clamp(0.0, 1.0);
        // colour the paper is multiplied by: white blended towards the highlight colour
        let m = |ch: u8| 1.0 - s * (1.0 - ch as f32 / 255.0);
        let col = [m(c.r()), m(c.g()), m(c.b()), q.radius * ppp];
        // pad by a pixel so the antialiased edge isn't cut off
        let (ex, ey) = (hx + 1.0, hy + 1.0);
        let corners = [(-ex, -ey), (ex, -ey), (ex, ey), (-ex, -ey), (ex, ey), (-ex, ey)];
        for (lx, ly) in corners {
            let px = x0 + hx + lx;
            let py = y0 + hy + ly;
            v.extend_from_slice(&[px / w * 2.0 - 1.0, 1.0 - py / h * 2.0, lx, ly, hx, hy]);
            v.extend_from_slice(&col);
        }
    }
    let bytes: Vec<u8> = v.iter().flat_map(|f| f.to_ne_bytes()).collect();
    gl.use_program(Some(p.prog));
    if let Some(vao) = p.vao {
        gl.bind_vertex_array(Some(vao));
    }
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(p.vbo));
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STREAM_DRAW);
    let stride = 10 * 4;
    let sizes = [2, 2, 2, 4];
    let mut off = 0;
    for (i, sz) in sizes.iter().enumerate() {
        gl.enable_vertex_attrib_array(p.locs[i]);
        gl.vertex_attrib_pointer_f32(p.locs[i], *sz, glow::FLOAT, false, stride, off);
        off += sz * 4;
    }
    gl.enable(glow::BLEND);
    gl.blend_equation(glow::FUNC_ADD);
    gl.blend_func_separate(glow::DST_COLOR, glow::ZERO, glow::ZERO, glow::ONE);
    gl.draw_arrays(glow::TRIANGLES, 0, (quads.len() * 6) as i32);
    for l in p.locs {
        gl.disable_vertex_attrib_array(l);
    }
    if p.vao.is_some() {
        gl.bind_vertex_array(None);
    }
    gl.bind_buffer(glow::ARRAY_BUFFER, None);
}

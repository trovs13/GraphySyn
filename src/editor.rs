use crate::{hex, model::*, App, ACCENT};
use eframe::egui::{self, vec2, Align2, Color32, FontId, Key, Pos2, Rect, Sense, Shape, Stroke};
use std::{sync::Arc, time::Instant};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tool { #[default] Pen, Eraser, Select, Laser, Marker, Shape, Text, Hand }
const TOOLS: [(Tool, &str, Key); 8] = [(Tool::Pen, "Caneta", Key::P), (Tool::Eraser, "Borracha", Key::E),
    (Tool::Select, "Laço", Key::V), (Tool::Laser, "Laser", Key::R), (Tool::Marker, "Marca-texto", Key::M),
    (Tool::Shape, "Formas", Key::S), (Tool::Text, "Texto", Key::T), (Tool::Hand, "Mover", Key::H)];
const PALETTE: [&str; 12] = ["#20252b", "#ffffff", "#e34e54", "#4285d4", "#399469", "#efb648", "#a36bd2", "#e77da7", "#ee8249", "#52bcc8", "#838b95", "#6a4634"];
const SHAPES: [(&str, &str); 7] = [("line", "Linha"), ("rectangle", "Retângulo"), ("ellipse", "Elipse"), ("triangle", "Triângulo"), ("rightTriangle", "Tri. retângulo"), ("diamond", "Losango"), ("parallelogram", "Paralelogramo")];
const GRIDS: [&str; 5] = ["none", "square", "dots", "engineering", "music"];

pub struct Editor {
    tool: Tool, color: &'static str, size: f32, opacity: f32, shape: &'static str, layer: usize, layers_open: bool,
    undo: Vec<Vec<Layer>>, redo: Vec<Vec<Layer>>, draft: Option<Obj>, start: Pos2, last: Pos2,
    selected: Vec<usize>, moving: bool, boxing: bool, laser: Vec<(Pos2, Instant)>, text: Option<(Pos2, String)>,
}
impl Default for Editor {
    fn default() -> Self {
        Editor { tool: Tool::Pen, color: PALETTE[0], size: 3.0, opacity: 1.0, shape: "rectangle", layer: 0, layers_open: false,
            undo: vec![], redo: vec![], draft: None, start: Pos2::ZERO, last: Pos2::ZERO,
            selected: vec![], moving: false, boxing: false, laser: vec![], text: None }
    }
}
impl Editor {
    fn checkpoint(&mut self, b: &Book) {
        self.undo.push(b.layers.clone());
        if self.undo.len() > 100 { self.undo.remove(0); }
        self.redo.clear();
    }
    fn history(&mut self, b: &mut Book, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(l) = from.pop() {
            to.push(std::mem::replace(&mut b.layers, l));
            self.selected.clear();
            self.layer = self.layer.min(b.layers.len() - 1);
        }
    }
}
fn make_shape(kind: &str, a: Pos2, b: Pos2) -> Shp {
    let r = Rect::from_two_pos(a, b);
    let p = |u: f32, v: f32| Pt { x: r.min.x + u * r.width(), y: r.min.y + v * r.height() };
    let mut s = Shp { kind: kind.into(), closed: true, ..Default::default() };
    s.points = match kind {
        "line" => { s.closed = false; vec![Pt { x: a.x, y: a.y }, Pt { x: b.x, y: b.y }] }
        "ellipse" => { (s.cx, s.cy, s.rx, s.ry) = (r.center().x, r.center().y, r.width() / 2.0, r.height() / 2.0); vec![] }
        "triangle" => vec![p(0.5, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
        "rightTriangle" => vec![p(0.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
        "diamond" => vec![p(0.5, 0.0), p(1.0, 0.5), p(0.5, 1.0), p(0.0, 0.5)],
        "parallelogram" => vec![p(0.25, 0.0), p(1.0, 0.0), p(0.75, 1.0), p(0.0, 1.0)],
        _ => vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
    };
    s
}
fn bounds(o: &Obj) -> Rect {
    if o.kind == "text" { return Rect::from_min_size(Pos2::new(o.x, o.y), vec2(o.text.chars().count() as f32 * o.font_size * 0.55, o.font_size * 1.2)); }
    let mut r = Rect::NOTHING;
    for p in o.outline() { r.extend_with(Pos2::new(p.x, p.y)); }
    r
}
fn touches(o: &Obj, p: Pos2, radius: f32) -> bool {
    if o.kind == "text" { return bounds(o).expand(radius).contains(p); }
    let v: Vec<Pos2> = o.outline().iter().map(|q| Pos2::new(q.x, q.y)).collect();
    (0..v.len()).any(|i| {
        let (a, d) = (v[i], v[(i + 1).min(v.len() - 1)] - v[i]);
        let t = if d.length_sq() > 0.0 { ((p - a).dot(d) / d.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
        p.distance(a + d * t) <= radius + o.size / 2.0
    })
}

impl App {
    pub fn editor(&mut self, ctx: &egui::Context) {
        let Some(n) = self.open else { return };
        let (ed, b) = (&mut self.ed, &mut self.lib.books[n]);
        let mut changed = false;
        let mut back = false;
        if !ctx.wants_keyboard_input() {
            ctx.input(|i| {
                let cmd = i.modifiers.command;
                if cmd && i.key_pressed(Key::Z) { ed.history(b, i.modifiers.shift); changed = true; }
                if cmd && i.key_pressed(Key::Y) { ed.history(b, true); changed = true; }
                if !cmd { for (t, _, k) in TOOLS { if i.key_pressed(k) { ed.tool = t; ed.selected.clear(); } } }
                let dup = cmd && i.key_pressed(Key::D);
                let del = i.key_pressed(Key::Delete);
                if (dup || del) && !ed.selected.is_empty() {
                    ed.checkpoint(b);
                    let objs = &mut b.layers[ed.layer].objects;
                    if dup {
                        for &k in &ed.selected { let mut o = (*objs[k]).clone(); o.shift(20.0, 20.0); o.extra.remove("id"); objs.push(Arc::new(o)); }
                    } else {
                        let mut k = 0;
                        objs.retain(|_| { k += 1; !ed.selected.contains(&(k - 1)) });
                    }
                    ed.selected.clear(); changed = true;
                }
            });
        }
        egui::TopBottomPanel::top("head").show(ctx, |ui| ui.horizontal(|ui| {
            back = ui.button("‹").clicked();
            changed |= ui.add(egui::TextEdit::singleline(&mut b.name).desired_width(130.0)).changed();
            ui.separator();
            for (t, name, _) in TOOLS { if ui.selectable_label(ed.tool == t, name).clicked() { ed.tool = t; ed.selected.clear(); } }
            ui.separator();
            if ui.button("↶").clicked() { ed.history(b, false); changed = true; }
            if ui.button("↷").clicked() { ed.history(b, true); changed = true; }
            ui.toggle_value(&mut ed.layers_open, "Camadas");
        }));
        if !matches!(ed.tool, Tool::Hand | Tool::Select) {
            egui::TopBottomPanel::top("props").show(ctx, |ui| ui.horizontal_wrapped(|ui| {
                if ed.tool != Tool::Eraser && ed.tool != Tool::Laser {
                    for c in PALETTE {
                        let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                        ui.painter().circle(r.center(), 9.0, hex(c), Stroke::new(if ed.color == c { 3.0 } else { 1.0 }, ACCENT));
                        if resp.clicked() { ed.color = c; }
                    }
                }
                ui.add(egui::Slider::new(&mut ed.size, 1.0..=30.0).text("Espessura"));
                ui.add(egui::Slider::new(&mut ed.opacity, 0.1..=1.0).text("Opacidade"));
                if ed.tool == Tool::Shape { for (k, name) in SHAPES { ui.selectable_value(&mut ed.shape, k, name); } }
            }));
        }
        if ed.layers_open {
            egui::SidePanel::right("layers").show(ctx, |ui| {
                ui.heading("Camadas");
                for (i, l) in b.layers.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        changed |= ui.checkbox(&mut l.visible, "").changed();
                        if ui.selectable_label(ed.layer == i, &l.name).clicked() { ed.layer = i; ed.selected.clear(); }
                        changed |= ui.toggle_value(&mut l.locked, "Travar").changed();
                    });
                }
                if ui.button("+ Nova camada").clicked() {
                    ed.checkpoint(b);
                    let name = format!("Camada {}", b.layers.len() + 1);
                    b.layers.push(Layer { id: format!("c{}", b.layers.len() + 1), name, visible: true, ..Default::default() });
                    ed.layer = b.layers.len() - 1; ed.selected.clear(); changed = true;
                }
            });
        }
        egui::TopBottomPanel::bottom("foot").show(ctx, |ui| ui.horizontal(|ui| {
            let mut c = hex(&b.bg).to_array(); 
            let mut rgb = [c[0], c[1], c[2]];
            if ui.color_edit_button_srgb(&mut rgb).changed() { c = [rgb[0], rgb[1], rgb[2], 255]; b.bg = format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]); changed = true; }
            if ui.button(format!("Fundo: {}", b.grid)).clicked() {
                let i = GRIDS.iter().position(|g| *g == b.grid).map_or(0, |i| i + 1);
                b.grid = GRIDS[i % GRIDS.len()].into(); changed = true;
            }
            if ui.button("−").clicked() { b.view.z = (b.view.z / 1.2).max(0.1); }
            if ui.button(format!("{:.0}%", b.view.z * 100.0)).clicked() { b.view.z = 1.0; }
            if ui.button("+").clicked() { b.view.z = (b.view.z * 1.2).min(10.0); }
            if ui.button("Centralizar").clicked() { b.view = View { x: 0.0, y: 0.0, z: 1.0 }; }
        }));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| changed |= canvas(ui, ed, b));
        self.dirty |= changed;
        if back { self.open = None; self.save(); }
    }
}

fn canvas(ui: &mut egui::Ui, ed: &mut Editor, b: &mut Book) -> bool {
    let mut changed = false;
    let (res, paint) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let org = res.rect.min.to_vec2();
    let (pos, down, pressed, scroll, zoom) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down(), i.pointer.primary_pressed(), i.smooth_scroll_delta, i.zoom_delta()));
    if res.hovered() {
        b.view.x += scroll.x; b.view.y += scroll.y;
        if let (Some(p), true) = (pos, zoom != 1.0) {
            let z = (b.view.z * zoom).clamp(0.1, 10.0);
            let (a, k) = (p - org, z / b.view.z);
            b.view = View { x: a.x - (a.x - b.view.x) * k, y: a.y - (a.y - b.view.y) * k, z };
        }
    }
    if res.dragged_by(egui::PointerButton::Secondary) || res.dragged_by(egui::PointerButton::Middle) || (ed.tool == Tool::Hand && res.dragged()) {
        b.view.x += res.drag_delta().x; b.view.y += res.drag_delta().y;
    }
    let v = b.view;
    let off = org + vec2(v.x, v.y);
    let screen = move |x: f32, y: f32| Pos2::new(x * v.z, y * v.z) + off;
    let free = !b.layers[ed.layer].locked && b.layers[ed.layer].visible;
    if let Some(p) = pos {
        let w = ((p - off).to_vec2() / v.z).to_pos2();
        if pressed && res.contains_pointer() && free {
            (ed.start, ed.last) = (w, w);
            let base = Obj { color: ed.color.into(), size: ed.size, opacity: Some(ed.opacity), ..Default::default() };
            match ed.tool {
                Tool::Pen | Tool::Marker => {
                    let marker = ed.tool == Tool::Marker;
                    let mut o = Obj { kind: "stroke".into(), points: vec![Pt { x: w.x, y: w.y }], ..base };
                    if marker { o.size = ed.size * 4.0; o.opacity = Some(0.35); o.extra.insert("pen".into(), "highlighter".into()); }
                    ed.draft = Some(o);
                }
                Tool::Shape => ed.draft = Some(Obj { kind: "shape".into(), ..base }),
                Tool::Eraser => ed.checkpoint(b),
                Tool::Text if ed.text.is_none() => ed.text = Some((w, String::new())),
                Tool::Select => {
                    let objs = &b.layers[ed.layer].objects;
                    ed.moving = ed.selected.iter().any(|&k| bounds(&objs[k]).expand(8.0).contains(w));
                    ed.boxing = !ed.moving;
                    if ed.moving { ed.checkpoint(b); } else { ed.selected.clear(); }
                }
                _ => {}
            }
        }
        if down && res.is_pointer_button_down_on() && free {
            match ed.tool {
                Tool::Eraser => {
                    let r = ed.size * 3.0 / v.z;
                    let steps = (w.distance(ed.last) / r).ceil().max(1.0) as usize;
                    let before = b.layers[ed.layer].objects.len();
                    for i in 0..=steps {
                        let q = ed.last.lerp(w, i as f32 / steps as f32);
                        b.layers[ed.layer].objects.retain(|o| o.kind == "image" || !touches(o, q, r));
                    }
                    changed |= before != b.layers[ed.layer].objects.len();
                }
                Tool::Select if ed.moving => {
                    let d = w - ed.last;
                    for &k in &ed.selected { Arc::make_mut(&mut b.layers[ed.layer].objects[k]).shift(d.x, d.y); }
                    changed |= d != egui::Vec2::ZERO;
                }
                Tool::Laser => ed.laser.push((w, Instant::now())),
                _ => if let Some(o) = &mut ed.draft {
                    if o.kind == "shape" { o.shape = Some(make_shape(ed.shape, ed.start, w)); }
                    else if w.distance(ed.last) * v.z > 1.0 { o.points.push(Pt { x: w.x, y: w.y }); }
                }
            }
            ed.last = w;
        }
    }
    if !down {
        if let Some(o) = ed.draft.take() {
            if o.kind != "shape" || o.shape.is_some() {
                ed.checkpoint(b);
                b.layers[ed.layer].objects.push(Arc::new(o)); changed = true;
            }
        }
        if ed.boxing {
            let area = Rect::from_two_pos(ed.start, ed.last);
            ed.selected = b.layers[ed.layer].objects.iter().enumerate().filter(|(_, o)| area.intersects(bounds(o))).map(|(i, _)| i).collect();
        }
        ed.boxing = false; ed.moving = false;
    }
    // papel
    let bg = hex(&b.bg);
    paint.rect_filled(res.rect, 0.0, bg);
    let dark = (bg.r() as u32 + bg.g() as u32 + bg.b() as u32) < 375;
    let line = Stroke::new(1.0, Color32::from_gray(if dark { 70 } else { 215 }));
    let step = 32.0 * v.z;
    if b.grid != "none" && step > 6.0 {
        let mut y = res.rect.top() + v.y.rem_euclid(step);
        let mut row = 0;
        while y < res.rect.bottom() {
            if b.grid == "music" { if row % 3 == 0 { for k in 0..5 { paint.hline(res.rect.x_range(), y + k as f32 * step / 4.0, line); } } }
            else if b.grid == "dots" {
                let mut x = res.rect.left() + v.x.rem_euclid(step);
                while x < res.rect.right() { paint.circle_filled(Pos2::new(x, y), 1.3, line.color); x += step; }
            } else { paint.hline(res.rect.x_range(), y, line); }
            y += step; row += 1;
        }
        if b.grid != "dots" && b.grid != "music" && b.grid != "lines" {
            let s = if b.grid == "engineering" { step / 2.0 } else { step };
            let mut x = res.rect.left() + v.x.rem_euclid(s);
            while x < res.rect.right() { paint.vline(x, res.rect.y_range(), line); x += s; }
        }
    }
    // objetos
    let visible = b.layers.iter().filter(|l| l.visible).flat_map(|l| &l.objects).map(|o| o.as_ref());
    for o in visible.chain(&ed.draft) {
        let color = hex(&o.color).gamma_multiply(o.opacity.unwrap_or(1.0));
        if o.kind == "text" {
            paint.text(screen(o.x, o.y), Align2::LEFT_TOP, &o.text, FontId::proportional((o.font_size * v.z).clamp(1.0, 500.0)), color);
            continue;
        }
        let pts: Vec<Pos2> = o.outline().iter().map(|p| screen(p.x, p.y)).collect();
        if pts.len() == 1 { paint.circle_filled(pts[0], o.size * v.z / 2.0, color); }
        else if pts.len() > 1 { paint.add(Shape::line(pts, Stroke::new(o.size * v.z, color))); }
    }
    let world_rect = |r: Rect| Rect::from_two_pos(screen(r.min.x, r.min.y), screen(r.max.x, r.max.y));
    let sel = Stroke::new(1.5, ACCENT);
    for &k in &ed.selected {
        if let Some(o) = b.layers[ed.layer].objects.get(k) { paint.rect_stroke(world_rect(bounds(o)).expand(4.0), 3.0, sel, egui::StrokeKind::Outside); }
    }
    if ed.boxing { paint.rect_stroke(world_rect(Rect::from_two_pos(ed.start, ed.last)), 0.0, sel, egui::StrokeKind::Outside); }
    ed.laser.retain(|(_, t)| t.elapsed().as_secs_f32() < 1.2);
    for (p, t) in &ed.laser {
        paint.circle_filled(screen(p.x, p.y), 4.0, Color32::from_rgb(240, 47, 80).gamma_multiply(1.0 - t.elapsed().as_secs_f32() / 1.2));
    }
    if !ed.laser.is_empty() { ui.ctx().request_repaint(); }
    // editor de texto flutuante
    if let Some((at, mut s)) = ed.text.take() {
        let mut done = false;
        let mut cancel = false;
        egui::Area::new("texto".into()).fixed_pos(screen(at.x, at.y)).show(ui.ctx(), |ui| {
            let r = ui.text_edit_singleline(&mut s);
            if r.lost_focus() { done = true; cancel = ui.input(|i| i.key_pressed(Key::Escape)); } else { r.request_focus(); }
        });
        if !done { ed.text = Some((at, s)); }
        else if !cancel && !s.trim().is_empty() {
            ed.checkpoint(b);
            b.layers[ed.layer].objects.push(Arc::new(Obj { kind: "text".into(), x: at.x, y: at.y, text: s,
                font_size: 12.0 + ed.size * 4.0, color: ed.color.into(), opacity: Some(ed.opacity), ..Default::default() }));
            changed = true;
        }
    }
    changed
}

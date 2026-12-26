#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod board;

use board::{Board, Stroke};
use eframe::egui::{self, Color32, Key, Modifiers, PointerButton, Pos2, Sense, Shape, Vec2};
use std::{path::PathBuf, sync::Arc, time::Instant};

#[derive(Clone, Copy, PartialEq)]
enum Tool { Pen, Marker, Eraser, Line, Rect, Ellipse }

struct App {
    board: Board,
    tool: Tool,
    color: [u8; 3],
    width: f32,
    pan: Vec2,
    zoom: f32,
    current: Option<Stroke>,
    start: [f32; 2],
    last: Option<[f32; 2]>,
    autosave: PathBuf,
    saved_at: Instant,
    status: String,
}

impl App {
    fn new() -> Self {
        let dir = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("GraphySyn");
        let _ = std::fs::create_dir_all(&dir);
        let autosave = dir.join("quadro.json");
        let mut board = Board::default();
        let mut status = String::new();
        if autosave.exists() {
            match Board::load(&autosave) {
                Ok(s) => board.strokes = s,
                Err(e) => {
                    // preserva o arquivo com problema em vez de sobrescrevê-lo
                    let _ = std::fs::rename(&autosave, autosave.with_extension("corrompido"));
                    status = format!("Falha ao abrir o último quadro: {e}");
                }
            }
        }
        Self { board, tool: Tool::Pen, color: [30, 30, 30], width: 3.0, pan: Vec2::ZERO, zoom: 1.0,
               current: None, start: [0.0; 2], last: None, autosave, saved_at: Instant::now(), status }
    }

    fn autosave_now(&mut self) {
        match self.board.save(&self.autosave) {
            Ok(()) => self.board.dirty = false,
            Err(e) => self.status = format!("Erro ao salvar: {e}"),
        }
        self.saved_at = Instant::now();
    }

    fn save_as(&mut self) {
        let dialog = rfd::FileDialog::new().add_filter("Quadro", &["json"]).set_file_name("quadro.json");
        if let Some(path) = dialog.save_file() {
            self.status = match self.board.save(&path) {
                Ok(()) => "Quadro salvo".into(),
                Err(e) => format!("Erro ao salvar: {e}"),
            };
        }
    }

    fn open(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("Quadro", &["json"]).pick_file() {
            match Board::load(&path) {
                Ok(s) => {
                    self.board.checkpoint(); // Ctrl+Z volta ao quadro anterior
                    self.board.strokes = s;
                    self.status = "Quadro aberto".into();
                }
                Err(e) => self.status = format!("Arquivo inválido: {e}"),
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (t, name) in [(Tool::Pen, "Caneta"), (Tool::Marker, "Marca-texto"), (Tool::Eraser, "Borracha"),
                              (Tool::Line, "Linha"), (Tool::Rect, "Retângulo"), (Tool::Ellipse, "Elipse")] {
                ui.selectable_value(&mut self.tool, t, name);
            }
            ui.separator();
            ui.color_edit_button_srgb(&mut self.color);
            ui.add(egui::Slider::new(&mut self.width, 1.0..=30.0).text("espessura"));
            ui.separator();
            if ui.button("Desfazer").clicked() { self.board.undo(); }
            if ui.button("Refazer").clicked() { self.board.redo(); }
            if ui.button("Abrir").clicked() { self.open(); }
            if ui.button("Salvar").clicked() { self.save_as(); }
            if ui.button("Limpar").clicked() && !self.board.strokes.is_empty() {
                self.board.checkpoint();
                self.board.strokes.clear();
            }
            if ui.button(format!("{:.0}%", self.zoom * 100.0)).clicked() { self.zoom = 1.0; self.pan = Vec2::ZERO; }
            ui.label(&self.status);
        });
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let (res, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let origin = res.rect.min.to_vec2();
        painter.rect_filled(res.rect, 0.0, Color32::WHITE);
        let (pointer, down, pressed, scroll, zoom) = ui.input(|i| (
            i.pointer.interact_pos(), i.pointer.button_down(PointerButton::Primary),
            i.pointer.button_pressed(PointerButton::Primary), i.smooth_scroll_delta, i.zoom_delta()));

        if res.hovered() {
            self.pan += scroll;
            if let Some(p) = pointer {
                let new = (self.zoom * zoom).clamp(0.1, 10.0);
                let anchor = p.to_vec2() - origin;
                self.pan = anchor - (anchor - self.pan) * (new / self.zoom);
                self.zoom = new;
            }
        }
        if res.dragged_by(PointerButton::Secondary) || res.dragged_by(PointerButton::Middle) {
            self.pan += res.drag_delta();
        }

        if let Some(p) = pointer {
            let w = (p.to_vec2() - origin - self.pan) / self.zoom;
            let w = [w.x, w.y];
            if pressed && res.contains_pointer() {
                self.start = w;
                self.last = Some(w);
                if self.tool == Tool::Eraser {
                    self.board.checkpoint();
                } else {
                    let [r, g, b] = self.color;
                    let (alpha, width) = if self.tool == Tool::Marker { (90, self.width * 4.0) } else { (255, self.width) };
                    self.current = Some(Stroke { points: vec![w], color: [r, g, b, alpha], width });
                }
            }
            if let (true, Some(last)) = (down, self.last) {
                if self.tool == Tool::Eraser {
                    // interpola para não pular traços em movimentos rápidos
                    let radius = 8.0 / self.zoom;
                    let steps = ((w[0] - last[0]).hypot(w[1] - last[1]) / radius).ceil().max(1.0) as usize;
                    for i in 0..=steps {
                        let t = i as f32 / steps as f32;
                        self.board.erase([last[0] + (w[0] - last[0]) * t, last[1] + (w[1] - last[1]) * t], radius);
                    }
                } else if let Some(s) = &mut self.current {
                    match self.tool {
                        Tool::Pen | Tool::Marker => {
                            let q = s.points[s.points.len() - 1];
                            if (w[0] - q[0]).hypot(w[1] - q[1]) * self.zoom > 1.0 { s.points.push(w); }
                        }
                        _ => s.points = shape(self.tool, self.start, w),
                    }
                }
                self.last = Some(w);
            }
        }
        if !down {
            self.last = None;
            if let Some(s) = self.current.take() {
                self.board.checkpoint();
                self.board.strokes.push(Arc::new(s));
            }
        }

        let to_screen = |p: &[f32; 2]| Pos2::new(p[0], p[1]) * self.zoom + origin + self.pan;
        for s in self.board.strokes.iter().map(|s| s.as_ref()).chain(&self.current) {
            let points: Vec<Pos2> = s.points.iter().map(to_screen).collect();
            let width = s.width * self.zoom;
            // não desenha o que está fora da tela
            if !egui::Rect::from_points(&points).expand(width).intersects(res.rect) { continue; }
            let [r, g, b, a] = s.color;
            let color = Color32::from_rgba_unmultiplied(r, g, b, a);
            if a == 255 || points.len() == 1 {
                painter.circle_filled(points[0], width / 2.0, color);
                painter.circle_filled(points[points.len() - 1], width / 2.0, color);
            }
            if points.len() > 1 { painter.add(Shape::line(points, egui::Stroke::new(width, color))); }
        }
    }
}

fn shape(tool: Tool, a: [f32; 2], b: [f32; 2]) -> Vec<[f32; 2]> {
    match tool {
        Tool::Rect => vec![a, [b[0], a[1]], b, [a[0], b[1]], a],
        Tool::Ellipse => (0..=72).map(|i| {
            let t = i as f32 / 72.0 * std::f32::consts::TAU;
            [(a[0] + b[0]) / 2.0 + (b[0] - a[0]) / 2.0 * t.cos(), (a[1] + b[1]) / 2.0 + (b[1] - a[1]) / 2.0 * t.sin()]
        }).collect(),
        _ => vec![a, b],
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.current.is_none() {
            // Ctrl+Shift+Z precisa ser consumido antes de Ctrl+Z
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
                || i.consume_key(Modifiers::COMMAND, Key::Y)) { self.board.redo(); }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) { self.board.undo(); }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) { self.save_as(); }
        }
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| self.toolbar(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| self.canvas(ui));
        if self.board.dirty {
            if self.saved_at.elapsed().as_secs() >= 5 && self.current.is_none() { self.autosave_now(); }
            ctx.request_repaint_after(std::time::Duration::from_secs(5));
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.board.dirty { self.autosave_now(); }
    }
}

fn main() -> eframe::Result {
    eframe::run_native("GraphySyn", Default::default(), Box::new(|_| Ok(Box::new(App::new()))))
}

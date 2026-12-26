#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod editor;
mod model;

use eframe::egui::{self, vec2, Align2, Color32, FontId, RichText, Sense};
use model::{Book, Library};
use std::{path::PathBuf, time::Instant};

pub const ACCENT: Color32 = Color32::from_rgb(0x39, 0x79, 0x69);
pub fn hex(s: &str) -> Color32 { Color32::from_hex(s).unwrap_or(Color32::from_rgb(32, 37, 43)) }

pub struct App {
    pub lib: Library, pub open: Option<usize>, pub ed: editor::Editor,
    path: PathBuf, pub dirty: bool, saved: Instant, pub status: String, confirm: Option<usize>,
}
impl App {
    fn new() -> Self {
        let dir = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("GraphySyn");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("biblioteca.json");
        let mut status = String::new();
        let lib = if path.exists() {
            Library::load(&path).unwrap_or_else(|e| {
                let _ = std::fs::rename(&path, path.with_extension("corrompido"));
                status = format!("Biblioteca ilegível (arquivo preservado): {e}");
                Library::default()
            })
        } else { Library::default() };
        App { lib, open: None, ed: Default::default(), path, dirty: false, saved: Instant::now(), status, confirm: None }
    }
    pub fn save(&mut self) {
        match self.lib.save(&self.path) { Ok(()) => self.dirty = false, Err(e) => self.status = format!("Erro ao salvar: {e}") }
        self.saved = Instant::now();
    }
    fn home(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(24.0);
            ui.label(RichText::new("SEU ESPAÇO DE ESTUDO").small().color(ACCENT));
            ui.label(RichText::new("Meus quadros.").size(34.0).strong());
            ui.label("Uma ideia, um traço. Sem limites de página.");
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("+ Novo quadro").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    self.lib.books.push(Book::new(self.lib.books.len()));
                    self.open = Some(self.lib.books.len() - 1);
                    self.ed = Default::default();
                    self.dirty = true;
                }
                if ui.button("Importar").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Biblioteca", &["json", "permuta"]).pick_file() {
                        match Library::load(&p) {
                            Ok(l) => { self.lib.books.extend(l.books); self.dirty = true; self.status = "Importado".into(); }
                            Err(e) => self.status = format!("Falha ao importar: {e}"),
                        }
                    }
                }
                if ui.button("Backup de tudo").clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_file_name("graphysyn-backup.json").save_file() {
                        self.status = match self.lib.save(&p) { Ok(()) => "Backup salvo".into(), Err(e) => e.to_string() };
                    }
                }
                ui.label(&self.status);
            });
            ui.separator();
            let mut delete = None;
            ui.horizontal_wrapped(|ui| for (i, b) in self.lib.books.iter().enumerate() {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    let (r, resp) = ui.allocate_exact_size(vec2(170.0, 210.0), Sense::click());
                    ui.painter().rect_filled(r, 12.0, hex(&b.cover));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{:02}", i + 1), FontId::proportional(40.0), Color32::WHITE);
                    if resp.clicked() { self.open = Some(i); self.ed = Default::default(); }
                    ui.label(RichText::new(&b.name).strong());
                    let ask = self.confirm == Some(i);
                    if ui.small_button(if ask { "Confirmar exclusão?" } else { "Excluir" }).clicked() {
                        if ask { delete = Some(i); } else { self.confirm = Some(i); }
                    }
                });
            });
            if let Some(i) = delete { self.lib.books.remove(i); self.confirm = None; self.dirty = true; }
        }));
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.open.is_some() { self.editor(ctx) } else { self.home(ctx) }
        if self.dirty {
            if self.saved.elapsed().as_secs() >= 3 && !ctx.input(|i| i.pointer.any_down()) { self.save(); }
            ctx.request_repaint_after(std::time::Duration::from_secs(3));
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { if self.dirty { self.save(); } }
}
fn main() -> eframe::Result {
    eframe::run_native("GraphySyn", Default::default(), Box::new(|cc| {
        cc.egui_ctx.set_theme(egui::Theme::Light);
        Ok(Box::new(App::new()))
    }))
}

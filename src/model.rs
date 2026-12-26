//! Mesmo formato do biblioteca.json original; campos desconhecidos são preservados.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{fs, io, path::Path, sync::Arc};

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Pt { pub x: f32, pub y: f32 }
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Shp {
    pub kind: String,
    #[serde(skip_serializing_if = "Vec::is_empty")] pub points: Vec<Pt>,
    pub closed: bool, pub cx: f32, pub cy: f32, pub rx: f32, pub ry: f32,
    #[serde(flatten)] pub extra: Map<String, Value>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Obj {
    #[serde(rename = "type")] pub kind: String,
    #[serde(skip_serializing_if = "Vec::is_empty")] pub points: Vec<Pt>,
    #[serde(skip_serializing_if = "Option::is_none")] pub shape: Option<Shp>,
    pub color: String, pub size: f32, pub opacity: Option<f32>,
    pub x: f32, pub y: f32, pub text: String, pub font_size: f32,
    #[serde(flatten)] pub extra: Map<String, Value>,
}
impl Obj {
    pub fn outline(&self) -> Vec<Pt> {
        match &self.shape {
            Some(s) if s.points.is_empty() => (0..=72).map(|i| {
                let t = i as f32 / 72.0 * std::f32::consts::TAU;
                Pt { x: s.cx + s.rx * t.cos(), y: s.cy + s.ry * t.sin() }
            }).collect(),
            Some(s) => { let mut p = s.points.clone(); if s.closed { p.push(p[0]); } p }
            None if self.kind == "text" => vec![Pt { x: self.x, y: self.y }],
            None => self.points.clone(),
        }
    }
    pub fn shift(&mut self, dx: f32, dy: f32) {
        self.x += dx; self.y += dy;
        for p in self.points.iter_mut().chain(self.shape.iter_mut().flat_map(|s| s.points.iter_mut())) { p.x += dx; p.y += dy; }
        if let Some(s) = &mut self.shape { s.cx += dx; s.cy += dy; }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    pub id: String, pub name: String, pub visible: bool, pub locked: bool,
    pub objects: Vec<Arc<Obj>>,
    #[serde(flatten)] pub extra: Map<String, Value>,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct View { pub x: f32, pub y: f32, pub z: f32 }
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub name: String,
    #[serde(default)] pub cover: String,
    #[serde(default)] pub bg: String,
    #[serde(default)] pub grid: String,
    pub view: View,
    pub layers: Vec<Layer>,
    #[serde(flatten)] pub extra: Map<String, Value>,
}
impl Book {
    pub fn new(n: usize) -> Self {
        let covers = ["#54796a", "#647a91", "#b59072", "#787a97"];
        Book { name: format!("Quadro {}", n + 1), cover: covers[n % 4].into(), bg: "#ffffff".into(), grid: "none".into(),
               view: View { x: 0.0, y: 0.0, z: 1.0 }, extra: Map::new(),
               layers: vec![Layer { id: "c1".into(), name: "Camada 1".into(), visible: true, ..Default::default() }] }
    }
}
#[derive(Serialize, Deserialize)]
pub struct Library {
    pub version: u32,
    pub books: Vec<Book>,
    #[serde(flatten)] pub extra: Map<String, Value>,
}
impl Default for Library { fn default() -> Self { Library { version: 1, books: vec![], extra: Map::new() } } }
impl Library {
    pub fn load(p: &Path) -> io::Result<Self> {
        let l: Library = serde_json::from_slice(&fs::read(p)?)?;
        if l.version != 1 || l.books.iter().any(|b| b.layers.is_empty() || b.view.z <= 0.0) {
            return Err(io::Error::other("formato inválido"));
        }
        Ok(l)
    }
    pub fn save(&self, p: &Path) -> io::Result<()> {
        let tmp = p.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        if p.exists() { fs::copy(p, p.with_extension("bak"))?; }
        fs::rename(tmp, p)
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn preserva_dados_do_original() {
        let j = r##"{"version":1,"books":[{"id":"a","name":"Q","view":{"x":0,"y":0,"z":1},"layers":[{"name":"C","visible":true,"objects":[{"type":"image","src":"data:x","w":10}]}]}]}"##;
        let l: super::Library = serde_json::from_str(j).unwrap();
        let out = serde_json::to_string(&l).unwrap();
        assert!(out.contains("data:x") && out.contains(r#""id":"a""#));
    }
}

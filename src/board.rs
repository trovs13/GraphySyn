use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path, sync::Arc};

#[derive(Clone, Serialize, Deserialize)]
pub struct Stroke {
    pub points: Vec<[f32; 2]>,
    pub color: [u8; 4],
    pub width: f32,
}

/// Arc torna cada cópia do histórico barata: os pontos não são duplicados.
pub type Strokes = Vec<Arc<Stroke>>;

#[derive(Default)]
pub struct Board {
    pub strokes: Strokes,
    undo: Vec<Strokes>,
    redo: Vec<Strokes>,
    pub dirty: bool,
}

impl Board {
    /// Chamar antes de qualquer alteração.
    pub fn checkpoint(&mut self) {
        self.undo.push(self.strokes.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }
    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.strokes, previous));
            self.dirty = true;
        }
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.strokes, next));
            self.dirty = true;
        }
    }
    /// Apaga os traços que passam perto de `p`.
    pub fn erase(&mut self, p: [f32; 2], radius: f32) {
        let hit = |s: &Arc<Stroke>| {
            let r = radius + s.width / 2.0;
            let n = s.points.len();
            (0..n).any(|i| distance(p, s.points[i], s.points[(i + 1).min(n - 1)]) <= r)
        };
        self.strokes.retain(|s| !hit(s));
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(&self.strokes)?)?;
        fs::rename(tmp, path)
    }
    pub fn load(path: &Path) -> io::Result<Strokes> {
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }
}

fn distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx * dx + dy * dy;
    let t = if len > 0.0 { ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len } else { 0.0 };
    let t = t.clamp(0.0, 1.0);
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line() -> Arc<Stroke> {
        Arc::new(Stroke { points: vec![[0.0, 0.0], [10.0, 0.0]], color: [0, 0, 0, 255], width: 2.0 })
    }
    #[test]
    fn apagar_desfazer_refazer() {
        let mut b = Board { strokes: vec![line()], ..Default::default() };
        b.checkpoint();
        b.erase([5.0, 1.0], 1.0);
        assert!(b.strokes.is_empty());
        b.undo();
        assert_eq!(b.strokes.len(), 1);
        b.redo();
        assert!(b.strokes.is_empty());
    }
    #[test]
    fn salvar_e_abrir() {
        let path = std::env::temp_dir().join("graphysyn-teste.json");
        let b = Board { strokes: vec![line()], ..Default::default() };
        b.save(&path).unwrap();
        b.save(&path).unwrap(); // sobrescrever também precisa funcionar
        assert_eq!(Board::load(&path).unwrap()[0].points, line().points);
    }
}

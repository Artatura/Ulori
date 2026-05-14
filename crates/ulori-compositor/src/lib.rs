#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct SurfaceId(u64);

impl SurfaceId {
    pub const fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        let right = self.x.saturating_add(self.width as i32);
        let bottom = self.y.saturating_add(self.height as i32);
        x >= self.x && y >= self.y && x < right && y < bottom
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Surface {
    pub id: SurfaceId,
    pub title: String,
    pub bounds: Rect,
    pub visible: bool,
}

#[derive(Debug)]
pub struct CompositorState {
    next_id: u64,
    surfaces: Vec<Surface>,
    focused: Option<SurfaceId>,
    damaged: Vec<Rect>,
}

impl Default for CompositorState {
    fn default() -> Self {
        Self {
            next_id: 1,
            surfaces: Vec::new(),
            focused: None,
            damaged: Vec::new(),
        }
    }
}

impl CompositorState {
    pub fn create_surface(&mut self, title: impl Into<String>, bounds: Rect) -> SurfaceId {
        let id = SurfaceId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.surfaces.push(Surface {
            id,
            title: title.into(),
            bounds,
            visible: true,
        });
        self.focused = Some(id);
        self.damaged.push(bounds);
        id
    }

    pub fn surfaces_bottom_to_top(&self) -> &[Surface] {
        &self.surfaces
    }

    pub fn focused(&self) -> Option<SurfaceId> {
        self.focused
    }

    pub fn hit_test(&self, x: i32, y: i32) -> Option<SurfaceId> {
        self.surfaces
            .iter()
            .rev()
            .find(|surface| surface.visible && surface.bounds.contains(x, y))
            .map(|surface| surface.id)
    }

    pub fn raise(&mut self, id: SurfaceId) -> bool {
        let Some(index) = self.surfaces.iter().position(|surface| surface.id == id) else {
            return false;
        };

        let surface = self.surfaces.remove(index);
        self.damaged.push(surface.bounds);
        self.focused = Some(id);
        self.surfaces.push(surface);
        true
    }

    pub fn move_surface(&mut self, id: SurfaceId, x: i32, y: i32) -> bool {
        let Some(surface) = self.surfaces.iter_mut().find(|surface| surface.id == id) else {
            return false;
        };

        self.damaged.push(surface.bounds);
        surface.bounds.x = x;
        surface.bounds.y = y;
        self.damaged.push(surface.bounds);
        true
    }

    pub fn take_damage(&mut self) -> Vec<Rect> {
        core::mem::take(&mut self.damaged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_testing_prefers_topmost_surface() {
        let mut compositor = CompositorState::default();
        let bottom = compositor.create_surface("bottom", Rect::new(0, 0, 200, 200));
        let top = compositor.create_surface("top", Rect::new(50, 50, 200, 200));

        assert_eq!(compositor.hit_test(75, 75), Some(top));
        assert_eq!(compositor.hit_test(25, 25), Some(bottom));
    }

    #[test]
    fn raising_updates_focus_and_z_order() {
        let mut compositor = CompositorState::default();
        let first = compositor.create_surface("first", Rect::new(0, 0, 200, 200));
        let second = compositor.create_surface("second", Rect::new(50, 50, 200, 200));

        assert_eq!(compositor.hit_test(75, 75), Some(second));
        assert!(compositor.raise(first));
        assert_eq!(compositor.focused(), Some(first));
        assert_eq!(compositor.hit_test(75, 75), Some(first));
    }

    #[test]
    fn moving_surface_marks_old_and_new_regions_damaged() {
        let mut compositor = CompositorState::default();
        let id = compositor.create_surface("app", Rect::new(0, 0, 100, 100));
        compositor.take_damage();

        assert!(compositor.move_surface(id, 20, 30));
        assert_eq!(
            compositor.take_damage(),
            vec![Rect::new(0, 0, 100, 100), Rect::new(20, 30, 100, 100)]
        );
    }
}

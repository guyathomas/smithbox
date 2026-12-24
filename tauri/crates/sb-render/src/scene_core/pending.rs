/// Which [changes](super::scene_changes) an object of a scene has on their way, so that it is made anew once, however often it asks
#[derive(Default)]
pub(crate) struct Pending {
    /// Something is different since the scene was changed last
    is_dirty: bool,
    /// Whether a change is on its way that has to be made before the next frame, or when there is time
    is_urgent: bool,
    is_waiting: bool,
}

impl Pending {
    /// Whether a change has to be sent, as none of this kind is on its way
    pub fn ask(&mut self, is_urgent: bool) -> bool {
        self.is_dirty = true;
        !std::mem::replace(self.of(is_urgent), true)
    }

    /// Call it when a change of this kind has come. Whether there is something to do, which another one may have done.
    pub fn take(&mut self, is_urgent: bool) -> bool {
        *self.of(is_urgent) = false;
        std::mem::take(&mut self.is_dirty)
    }

    fn of(&mut self, is_urgent: bool) -> &mut bool {
        if is_urgent {
            &mut self.is_urgent
        } else {
            &mut self.is_waiting
        }
    }
}

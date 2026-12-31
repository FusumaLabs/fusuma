//! Immutable identity and inputs associated with a submitted shader readback.

use alloc::sync::Arc;
use fusuma_render::shader::ShaderCx;

#[derive(Clone, Debug)]
pub(super) struct Identity(Arc<()>);

impl Identity {
    pub fn new() -> Self {
        Self(Arc::new(()))
    }
}

#[derive(Clone, Debug)]
pub(super) struct Binding {
    identity: Identity,
    frame: [u32; 3],
    params: [i32; 4],
    origin: [u32; 2],
    size: [u32; 2],
}

impl Binding {
    pub fn new(identity: &Identity, frame: &ShaderCx, origin: [u32; 2], size: [u32; 2]) -> Self {
        Self {
            identity: identity.clone(),
            frame: [frame.w, frame.h, frame.time_ms],
            params: frame.params,
            origin,
            size,
        }
    }

    pub fn matches(
        &self,
        identity: &Identity,
        frame: &ShaderCx,
        origin: [u32; 2],
        size: [u32; 2],
    ) -> bool {
        Arc::ptr_eq(&self.identity.0, &identity.0)
            && self.frame == [frame.w, frame.h, frame.time_ms]
            && self.params == frame.params
            && self.origin == origin
            && self.size == size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_rejects_another_program_every_frame_field_and_rectangle() {
        let identity = Identity::new();
        let other = Identity::new();
        let frame = ShaderCx {
            w: 8,
            h: 6,
            time_ms: 3,
            params: [1, 2, 3, 4],
        };
        let binding = Binding::new(&identity, &frame, [2, 1], [4, 3]);
        assert!(binding.matches(&identity, &frame, [2, 1], [4, 3]));
        assert!(!binding.matches(&other, &frame, [2, 1], [4, 3]));
        for changed in [
            ShaderCx { w: 9, ..frame },
            ShaderCx { h: 7, ..frame },
            ShaderCx {
                time_ms: 4,
                ..frame
            },
            ShaderCx {
                params: [0, 2, 3, 4],
                ..frame
            },
            ShaderCx {
                params: [1, 0, 3, 4],
                ..frame
            },
            ShaderCx {
                params: [1, 2, 0, 4],
                ..frame
            },
            ShaderCx {
                params: [1, 2, 3, 0],
                ..frame
            },
        ] {
            assert!(!binding.matches(&identity, &changed, [2, 1], [4, 3]));
        }
        assert!(!binding.matches(&identity, &frame, [1, 1], [4, 3]));
        assert!(!binding.matches(&identity, &frame, [2, 0], [4, 3]));
        assert!(!binding.matches(&identity, &frame, [2, 1], [3, 3]));
        assert!(!binding.matches(&identity, &frame, [2, 1], [4, 2]));
    }
}

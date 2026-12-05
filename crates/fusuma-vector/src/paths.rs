//! What a picture is drawn onto: something that fills and strokes paths. Every [`Renderer`] is one (through [`OnRenderer`]); so is
//! anything of your own that takes the same two calls, such as the canvas a widget draws on.

use fusuma_render::{Color, PathCmd, Renderer};

/// A target for the paths of a picture.
pub trait Paths {
    /// What a call can fail with.
    type Error;

    /// Fills `path`.
    ///
    /// # Errors
    /// The target's error.
    fn fill_path(&mut self, path: &[PathCmd], color: Color) -> Result<(), Self::Error>;

    /// Strokes `path` with a line `width` pixels wide.
    ///
    /// # Errors
    /// The target's error.
    fn stroke_path(
        &mut self,
        path: &[PathCmd],
        width: u32,
        color: Color,
    ) -> Result<(), Self::Error>;
}

/// A [`Renderer`] as a [`Paths`].
#[derive(Debug)]
pub struct OnRenderer<'a, R>(pub &'a mut R);

impl<R: Renderer> Paths for OnRenderer<'_, R> {
    type Error = R::Error;

    fn fill_path(&mut self, path: &[PathCmd], color: Color) -> Result<(), R::Error> {
        self.0.fill_path(path, color)
    }

    fn stroke_path(&mut self, path: &[PathCmd], width: u32, color: Color) -> Result<(), R::Error> {
        self.0.stroke_path(path, width, color)
    }
}

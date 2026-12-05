//! The Vector page's pictures: a Lottie animation that plays with the frame clock and an SVG that follows the theme, each kept in
//! a `static` and read the first time it is drawn.

use fusuma::{LottieBox, SvgBox};

/// A square that turns once in two seconds, in a ring that breathes.
pub static SPINNER: LottieBox = LottieBox::new(
    r#"{"v":"5.7","fr":30,"ip":0,"op":60,"w":100,"h":100,"layers":[
  {"ty":4,"ind":1,"ip":0,"op":60,"ks":{"p":{"a":0,"k":[50,50]},
     "r":{"a":1,"k":[{"t":0,"s":[0]},{"t":60,"s":[360]}]}},
   "shapes":[
     {"ty":"rc","p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[40,40]},"r":{"a":0,"k":10}},
     {"ty":"fl","c":{"a":0,"k":[0.95,0.35,0.25,1]},"o":{"a":0,"k":100}}]},
  {"ty":4,"ind":2,"ip":0,"op":60,"ks":{"p":{"a":0,"k":[50,50]},
     "s":{"a":1,"k":[{"t":0,"s":[70,70]},{"t":30,"s":[100,100]},{"t":60,"s":[70,70]}]}},
   "shapes":[
     {"ty":"el","p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[80,80]}},
     {"ty":"st","c":{"a":0,"k":[0.4,0.7,1,1]},"o":{"a":0,"k":100},"w":{"a":0,"k":4}}]}]}"#,
);

/// A dot that falls and rises: the same clock, a different movement.
pub static BOUNCE: LottieBox = LottieBox::new(
    r#"{"fr":30,"ip":0,"op":45,"w":100,"h":100,"layers":[
  {"ty":4,"ind":1,"ip":0,"op":45,"ks":{"p":{"a":1,"k":[
      {"t":0,"s":[50,20]},{"t":22,"s":[50,80]},{"t":45,"s":[50,20]}]}},
   "shapes":[
     {"ty":"el","p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[24,24]}},
     {"ty":"fl","c":{"a":0,"k":[0.35,0.8,0.5,1]},"o":{"a":0,"k":100}}]}]}"#,
);

/// A star in the colour of the text: it is the same in light and dark.
pub static STAR: SvgBox = SvgBox::new(
    r#"<svg viewBox="0 0 24 24"><path d="M12 2 L15 9 L22 9.5 L16.5 14 L18.5 21 L12 17 L5.5 21 L7.5 14 L2 9.5 L9 9 Z" fill="currentColor"/></svg>"#,
);

/// A badge of two shapes with their own colours and a stroke.
pub static BADGE: SvgBox = SvgBox::new(
    r##"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="#e8553f" stroke="#7a1f12" stroke-width="2"/><rect x="8" y="8" width="8" height="8" rx="2" fill="#fff"/></svg>"##,
);

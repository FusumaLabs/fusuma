#[cfg(test)]
mod review_default_dirty_behavior {
    use super::{Length, Nodes, Rect, Size, Style};
    struct T {
        styles: [Style; 3],
        sizes: [Size; 3],
        rects: [Rect; 3],
    }
    impl Nodes for T {
        type Id = usize;
        fn style(&self, i: usize) -> Style {
            self.styles[i]
        }
        fn parent(&self, i: usize) -> Option<usize> {
            i.checked_sub(1)
        }
        fn first_child(&self, i: usize) -> Option<usize> {
            (i < 2).then_some(i + 1)
        }
        fn next_sibling(&self, _: usize) -> Option<usize> {
            None
        }
        fn measured(&self, i: usize) -> Size {
            self.sizes[i]
        }
        fn set_measured(&mut self, i: usize, s: Size) {
            self.sizes[i] = s;
        }
        fn rect(&self, i: usize) -> Rect {
            self.rects[i]
        }
        fn set_rect(&mut self, i: usize, r: Rect) {
            self.rects[i] = r;
        }
    }
    #[test]
    fn review_default_dirty_updates_definiteness_and_subtree_context() {
        let mut t = T {
            styles: [Style::DEFAULT; 3],
            sizes: [Size::new(0, 0); 3],
            rects: [Rect::new(0, 0, 0, 0); 3],
        };
        t.styles[0] = Style {
            width: Length::Fixed(100),
            height: Length::Fixed(200),
            ..Style::DEFAULT
        };
        t.styles[1] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        t.styles[2] = Style {
            width: Length::Fixed(20),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        let bounds = Rect::new(0, 0, 100, 200);
        super::layout(&mut t, 0, bounds);
        assert_eq!(t.rects[2].h, 50);
        t.styles[0].height = Length::Content;
        t.styles[0].min.h = 200;
        super::layout(&mut t, 0, bounds);
        assert_eq!(t.rects[2].h, 0);
        super::layout(&mut t, 1, Rect::new(0, 0, 100, 300));
        assert_eq!(t.rects[2].h, 75);
        super::layout(&mut t, 0, bounds);
        assert_eq!(t.rects[2].h, 0);
    }
}
#[cfg(test)]
mod review_deep_percent_reparent {
    use super::{Dirty, Length, Nodes, Rect, Size, Style};
    #[derive(Clone)]
    struct T {
        s: [Style; 6],
        p: [Option<usize>; 6],
        first: [Option<usize>; 6],
        next: [Option<usize>; 6],
        size: [Size; 6],
        rect: [Rect; 6],
        d: [Dirty; 6],
    }
    impl Nodes for T {
        type Id = usize;
        fn style(&self, i: usize) -> Style {
            self.s[i]
        }
        fn parent(&self, i: usize) -> Option<usize> {
            self.p[i]
        }
        fn first_child(&self, i: usize) -> Option<usize> {
            self.first[i]
        }
        fn next_sibling(&self, i: usize) -> Option<usize> {
            self.next[i]
        }
        fn measured(&self, i: usize) -> Size {
            self.size[i]
        }
        fn set_measured(&mut self, i: usize, s: Size) {
            self.size[i] = s;
        }
        fn rect(&self, i: usize) -> Rect {
            self.rect[i]
        }
        fn set_rect(&mut self, i: usize, r: Rect) {
            self.rect[i] = r;
        }
        fn dirty(&self, i: usize) -> Dirty {
            self.d[i]
        }
        fn set_dirty(&mut self, i: usize, d: Dirty) {
            self.d[i] = d;
        }
    }
    #[test]
    fn review_nested_percent_reparent_then_parent_basis_changes() {
        let mut t = T {
            s: [Style::DEFAULT; 6],
            p: [None, Some(0), Some(0), Some(1), Some(3), Some(4)],
            first: [Some(1), Some(3), None, Some(4), Some(5), None],
            next: [None, Some(2), None, None, None, None],
            size: [Size::new(0, 0); 6],
            rect: [Rect::new(0, 0, 0, 0); 6],
            d: [Dirty::ALL; 6],
        };
        for style in &mut t.s[..3] {
            *style = Style {
                width: Length::Fixed(100),
                height: Length::Fixed(200),
                ..Style::DEFAULT
            };
        }
        t.s[3] = Style {
            width: Length::Fixed(100),
            height: Length::Percent(100),
            ..Style::DEFAULT
        };
        t.s[4] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        t.s[5] = Style {
            width: Length::Fixed(20),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        let bounds = Rect::new(0, 0, 100, 400);
        super::layout(&mut t, 0, bounds);
        assert_eq!(t.rect[5].h, 50);
        t.first[1] = None;
        t.first[2] = Some(3);
        t.p[3] = Some(2);
        super::mark(&mut t, 1);
        super::mark(&mut t, 2);
        super::layout(&mut t, 0, bounds);
        let mut fresh = t.clone();
        fresh.d = [Dirty::ALL; 6];
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(t.rect, fresh.rect);
        t.s[2].height = Length::Content;
        t.s[2].min.h = 200;
        super::mark(&mut t, 2);
        let mut fresh = t.clone();
        fresh.d = [Dirty::ALL; 6];
        super::layout(&mut t, 0, bounds);
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(t.rect, fresh.rect);
        assert_eq!(t.rect[5].h, 0);
        t.s[2].height = Length::Fixed(200);
        super::mark(&mut t, 2);
        let mut fresh = t.clone();
        fresh.d = [Dirty::ALL; 6];
        super::layout(&mut t, 0, bounds);
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(t.rect, fresh.rect);
        assert_eq!(t.rect[5].h, 50);
        // Detach a previously summarized branch, then attach it under the old parent.
        t.first[2] = None;
        t.p[3] = None;
        super::mark(&mut t, 2);
        super::layout(&mut t, 0, bounds);
        let mut fresh = t.clone();
        fresh.d = [Dirty::ALL; 6];
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(t.rect[..3], fresh.rect[..3]);
        t.first[1] = Some(3);
        t.p[3] = Some(1);
        super::mark(&mut t, 1);
        super::layout(&mut t, 0, bounds);
        let mut fresh = t.clone();
        fresh.d = [Dirty::ALL; 6];
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(t.rect, fresh.rect);
        t.s[1].height = Length::Content;
        t.s[1].min.h = 200;
        super::mark(&mut t, 1);
        let mut fresh = t.clone();
        fresh.d = [Dirty::ALL; 6];
        super::layout(&mut t, 0, bounds);
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(t.rect, fresh.rect);
        assert_eq!(t.rect[5].h, 0);
    }
}
#[cfg(test)]
mod review_swap_percent_summary {
    use super::{Dirty, Length, Nodes, Rect, Size, Style};
    #[derive(Clone)]
    struct T {
        s: [Style; 6],
        p: [Option<usize>; 6],
        first: [Option<usize>; 6],
        next: [Option<usize>; 6],
        size: [Size; 6],
        rect: [Rect; 6],
        d: [Dirty; 6],
    }
    impl Nodes for T {
        type Id = usize;
        fn style(&self, i: usize) -> Style {
            self.s[i]
        }
        fn parent(&self, i: usize) -> Option<usize> {
            self.p[i]
        }
        fn first_child(&self, i: usize) -> Option<usize> {
            self.first[i]
        }
        fn next_sibling(&self, i: usize) -> Option<usize> {
            self.next[i]
        }
        fn measured(&self, i: usize) -> Size {
            self.size[i]
        }
        fn set_measured(&mut self, i: usize, s: Size) {
            self.size[i] = s;
        }
        fn rect(&self, i: usize) -> Rect {
            self.rect[i]
        }
        fn set_rect(&mut self, i: usize, r: Rect) {
            self.rect[i] = r;
        }
        fn dirty(&self, i: usize) -> Dirty {
            self.d[i]
        }
        fn set_dirty(&mut self, i: usize, d: Dirty) {
            self.d[i] = d;
        }
    }
    #[test]
    fn review_swap_summarized_and_unsummarized_child_then_change_parent_basis() {
        let mut t = T {
            s: [Style::DEFAULT; 6],
            p: [None, Some(0), Some(0), Some(1), Some(2), Some(3)],
            first: [Some(1), Some(3), Some(4), Some(5), None, None],
            next: [None, Some(2), None, None, None, None],
            size: [Size::new(0, 0); 6],
            rect: [Rect::new(0, 0, 0, 0); 6],
            d: [Dirty::ALL; 6],
        };
        for style in &mut t.s[..3] {
            *style = Style {
                width: Length::Fixed(100),
                height: Length::Fixed(200),
                ..Style::DEFAULT
            };
        }
        t.s[3] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        t.s[4] = Style {
            width: Length::Fixed(20),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        t.s[5] = t.s[4];
        let bounds = Rect::new(0, 0, 100, 400);
        super::layout(&mut t, 0, bounds);
        assert_eq!(t.rect[5].h, 50);
        t.first[1] = Some(4);
        t.first[2] = Some(3);
        t.p[3] = Some(2);
        t.p[4] = Some(1);
        super::mark(&mut t, 1);
        super::mark(&mut t, 2);
        super::layout(&mut t, 0, bounds);
        let mut fresh = t.clone();
        fresh.d = [Dirty::ALL; 6];
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(t.rect, fresh.rect);
        t.s[2].height = Length::Content;
        t.s[2].min.h = 200;
        super::mark(&mut t, 2);
        let mut fresh = t.clone();
        fresh.d = [Dirty::ALL; 6];
        super::layout(&mut t, 0, bounds);
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(t.rect, fresh.rect);
        assert_eq!(t.rect[5].h, 0);
    }
}

#[cfg(test)]
mod review_percent_chain_counts {
    use super::{Dirty, Length, Nodes, Rect, Size, Style};
    extern crate std;
    use core::cell::Cell;
    struct Chain<const N: usize> {
        styles: [Style; N],
        sizes: [Size; N],
        rects: [Rect; N],
        dirty: [Dirty; N],
        style_calls: Cell<u32>,
        rect_writes: u32,
    }
    impl<const N: usize> Nodes for Chain<N> {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.style_calls.set(self.style_calls.get() + 1);
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            id.checked_sub(1)
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            (id + 1 < N).then_some(id + 1)
        }
        fn next_sibling(&self, _: usize) -> Option<usize> {
            None
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, s: Size) {
            self.sizes[id] = s;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, r: Rect) {
            self.rect_writes += 1;
            self.rects[id] = r;
        }
        fn dirty(&self, id: usize) -> Dirty {
            self.dirty[id]
        }
        fn set_dirty(&mut self, id: usize, d: Dirty) {
            self.dirty[id] = d;
        }
    }
    #[test]
    fn review_deep_percent_column_still_updates_when_basis_changes() {
        const N: usize = 128;
        let mut tree = Chain {
            styles: [Style::DEFAULT; N],
            sizes: [Size::new(0, 0); N],
            rects: [Rect::new(0, 0, 0, 0); N],
            dirty: [Dirty::ALL; N],
            style_calls: Cell::new(0),
            rect_writes: 0,
        };
        for style in &mut tree.styles {
            style.width = Length::Fixed(10);
            style.height = Length::Percent(100);
        }
        tree.styles[0].height = Length::Fixed(100);
        tree.styles[N - 2].wrap = true;
        tree.styles[N - 2].column_wrap = true;
        let bounds = Rect::new(0, 0, 10, 100);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[N - 1].h, 100);
        tree.styles[0].height = Length::Content;
        tree.styles[0].min.h = 100;
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[N - 2].h, 100);
        assert_eq!(tree.rects[N - 1].h, 0);
        tree.styles[0].height = Length::Fixed(100);
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[N - 1].h, 100);
    }

    #[test]
    fn review_removed_last_flow_avoids_stale_summary_walk() {
        const N: usize = 128;
        let mut tree = Chain {
            styles: [Style::DEFAULT; N],
            sizes: [Size::new(0, 0); N],
            rects: [Rect::new(0, 0, 0, 0); N],
            dirty: [Dirty::ALL; N],
            style_calls: Cell::new(0),
            rect_writes: 0,
        };
        for style in &mut tree.styles {
            style.width = Length::Fixed(10);
            style.height = Length::Percent(100);
        }
        tree.styles[0].height = Length::Fixed(100);
        tree.styles[N - 2].wrap = true;
        tree.styles[N - 2].column_wrap = true;
        let bounds = Rect::new(0, 0, 10, 100);
        super::layout(&mut tree, 0, bounds);
        tree.styles[N - 2].wrap = false;
        tree.styles[N - 2].column_wrap = false;
        super::mark(&mut tree, N - 2);
        super::layout(&mut tree, 0, bounds);
        tree.style_calls.set(0);
        tree.rect_writes = 0;
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        std::println!(
            "after last flow removal: style_calls={}, rect_writes={}",
            tree.style_calls.get(),
            tree.rect_writes
        );
        assert_eq!(tree.rect_writes, 0);
        assert!(
            tree.style_calls.get() <= 16,
            "removed flow left stale summary"
        );
    }

    #[test]
    fn review_removing_one_of_two_flows_preserves_other_summary() {
        const N: usize = 8;
        let mut tree = Chain {
            styles: [Style::DEFAULT; N],
            sizes: [Size::new(0, 0); N],
            rects: [Rect::new(0, 0, 0, 0); N],
            dirty: [Dirty::ALL; N],
            style_calls: Cell::new(0),
            rect_writes: 0,
        };
        for style in &mut tree.styles {
            style.width = Length::Fixed(10);
            style.height = Length::Percent(100);
        }
        tree.styles[0].height = Length::Fixed(100);
        for id in [N - 4, N - 2] {
            tree.styles[id].wrap = true;
            tree.styles[id].column_wrap = true;
        }
        let bounds = Rect::new(0, 0, 10, 100);
        super::layout(&mut tree, 0, bounds);
        tree.styles[N - 4].wrap = false;
        tree.styles[N - 4].column_wrap = false;
        super::mark(&mut tree, N - 4);
        super::layout(&mut tree, 0, bounds);
        assert!(tree.dirty[0].any(Dirty::PERCENT_COLUMN));
        tree.styles[0].height = Length::Content;
        tree.styles[0].min.h = 100;
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[N - 1].h, 0);
        tree.styles[0].height = Length::Fixed(100);
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[N - 1].h, 100);
    }

    #[test]
    fn review_new_flow_laid_out_as_subtree_updates_ancestor_summary() {
        const N: usize = 8;
        let mut tree = Chain {
            styles: [Style::DEFAULT; N],
            sizes: [Size::new(0, 0); N],
            rects: [Rect::new(0, 0, 0, 0); N],
            dirty: [Dirty::ALL; N],
            style_calls: Cell::new(0),
            rect_writes: 0,
        };
        for style in &mut tree.styles {
            style.width = Length::Fixed(10);
            style.height = Length::Percent(100);
        }
        tree.styles[0].height = Length::Fixed(100);
        let bounds = Rect::new(0, 0, 10, 100);
        super::layout(&mut tree, 0, bounds);
        tree.styles[N - 2].wrap = true;
        tree.styles[N - 2].column_wrap = true;
        super::mark(&mut tree, N - 2);
        super::layout(&mut tree, N - 2, bounds);
        super::layout(&mut tree, 0, bounds);
        assert!(tree.dirty[0].any(Dirty::PERCENT_COLUMN));
        tree.styles[0].height = Length::Content;
        tree.styles[0].min.h = 100;
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[N - 1].h, 0);
        tree.styles[0].height = Length::Fixed(100);
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[N - 1].h, 100);
    }

    #[test]
    fn review_unchanged_root_marked_over_percent_chain_without_flows() {
        const N: usize = 128;
        let mut tree = Chain {
            styles: [Style::DEFAULT; N],
            sizes: [Size::new(0, 0); N],
            rects: [Rect::new(0, 0, 0, 0); N],
            dirty: [Dirty::ALL; N],
            style_calls: Cell::new(0),
            rect_writes: 0,
        };
        for style in &mut tree.styles {
            style.width = Length::Fixed(10);
            style.height = Length::Percent(100);
        }
        tree.styles[0].height = Length::Fixed(100);
        let bounds = Rect::new(0, 0, 10, 100);
        super::layout(&mut tree, 0, bounds);
        tree.style_calls.set(0);
        tree.rect_writes = 0;
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        std::println!(
            "N={N}, style_calls={}, rect_writes={}",
            tree.style_calls.get(),
            tree.rect_writes
        );
        assert_eq!(tree.rect_writes, 0);
        assert!(
            tree.style_calls.get() <= 16,
            "unrelated clean percentage chain was revisited"
        );
    }
}

#[cfg(test)]
mod review_reparent_percent_summary {
    use super::{Dirty, Length, Nodes, Rect, Size, Style};

    #[derive(Clone)]
    struct Tree {
        styles: [Style; 5],
        parents: [Option<usize>; 5],
        first: [Option<usize>; 5],
        next: [Option<usize>; 5],
        sizes: [Size; 5],
        rects: [Rect; 5],
        dirty: [Dirty; 5],
    }
    impl Nodes for Tree {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            self.parents[id]
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            self.first[id]
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            self.next[id]
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, s: Size) {
            self.sizes[id] = s;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, r: Rect) {
            self.rects[id] = r;
        }
        fn dirty(&self, id: usize) -> Dirty {
            self.dirty[id]
        }
        fn set_dirty(&mut self, id: usize, d: Dirty) {
            self.dirty[id] = d;
        }
    }

    #[test]
    fn review_removing_one_sibling_flow_preserves_other_summary() {
        let mut tree = Tree {
            styles: [Style::DEFAULT; 5],
            parents: [None, Some(0), Some(0), Some(1), Some(2)],
            first: [Some(1), Some(3), Some(4), None, None],
            next: [None, Some(2), None, None, None],
            sizes: [Size::new(0, 0); 5],
            rects: [Rect::new(0, 0, 0, 0); 5],
            dirty: [Dirty::ALL; 5],
        };
        tree.styles[0].width = Length::Fixed(100);
        tree.styles[0].height = Length::Fixed(200);
        for id in [1, 2] {
            tree.styles[id] = Style {
                wrap: true,
                column_wrap: true,
                width: Length::Fixed(100),
                height: Length::Percent(50),
                ..Style::DEFAULT
            };
        }
        for id in [3, 4] {
            tree.styles[id].width = Length::Fixed(20);
            tree.styles[id].height = Length::Percent(50);
        }
        let bounds = Rect::new(0, 0, 100, 200);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[4].h, 50);
        tree.styles[1].wrap = false;
        tree.styles[1].column_wrap = false;
        super::mark(&mut tree, 1);
        super::layout(&mut tree, 0, bounds);
        assert!(!tree.dirty[1].any(Dirty::PERCENT_COLUMN));
        assert!(tree.dirty[0].any(Dirty::PERCENT_COLUMN));
        tree.styles[0].height = Length::Content;
        tree.styles[0].min.h = 200;
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[4].h, 0);
        tree.styles[0].height = Length::Fixed(200);
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[4].h, 50);
    }

    #[test]
    fn review_reparented_clean_percent_flow_inherits_new_summary() {
        let mut tree = Tree {
            styles: [Style::DEFAULT; 5],
            parents: [None, Some(0), Some(0), Some(1), Some(3)],
            first: [Some(1), Some(3), None, Some(4), None],
            next: [None, Some(2), None, None, None],
            sizes: [Size::new(0, 0); 5],
            rects: [Rect::new(0, 0, 0, 0); 5],
            dirty: [Dirty::ALL; 5],
        };
        for style in &mut tree.styles[..3] {
            style.width = Length::Fixed(100);
            style.height = Length::Fixed(200);
        }
        tree.styles[3] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        tree.styles[4] = Style {
            width: Length::Fixed(20),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        let bounds = Rect::new(0, 0, 100, 400);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[4].h, 50);
        tree.first[1] = None;
        tree.first[2] = Some(3);
        tree.parents[3] = Some(2);
        super::mark(&mut tree, 1);
        super::mark(&mut tree, 2);
        super::layout(&mut tree, 0, bounds);
        assert!(tree.dirty[2].any(Dirty::PERCENT_COLUMN));
        tree.styles[2].height = Length::Content;
        tree.styles[2].min.h = 200;
        let mut fresh = tree.clone();
        fresh.dirty = [Dirty::ALL; 5];
        super::mark(&mut tree, 2);
        super::layout(&mut tree, 0, bounds);
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(tree.rects[4], fresh.rects[4]);
        assert_eq!(tree.rects[4].h, 0);
    }
}

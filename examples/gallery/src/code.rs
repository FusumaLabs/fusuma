//! The code of a page: under the page, a Code button and, when it is pressed, the usage of each part of the page and the source
//! of the widgets that part is made from.
//!
//! The text is made when the gallery is built (see `build.rs`): the usage from the functions of `snippets.rs`, which are
//! compiled with the gallery (and built into a tree by a test), so an example cannot be out of date, and the source from
//! `crates/fusuma/src/reactive`. All of it is `&'static str`, so the gallery stays `no_std` with no allocator, and a chip that
//! leaves the `code` feature off carries none of it and shows no button.

#[cfg(feature = "code")]
pub use on::*;

#[cfg(feature = "code")]
mod on {
    use fusuma::{
        BuildError, Children, CrossAlign, Cx, Icon, Length, NodeId, Style, View, ViewMarker, chip,
        code_view, column, named, row, scroll, section, spacer, styled, wrap,
    };

    use crate::Page;
    use crate::pages::{Look, PageMsg, wid};

    /// The code of one part of a page.
    #[derive(Clone, Copy, Debug)]
    pub struct Snip {
        /// The name of the page ([`Page::name`]).
        pub page: &'static str,
        /// The title of the part ([`Page::parts`]), or "" for a page of one part.
        pub part: &'static str,
        /// The tabs: "Usage", then the widgets whose source follows.
        pub tabs: &'static [&'static str],
        /// The text of each tab.
        pub texts: &'static [&'static str],
    }

    include!(concat!(env!("OUT_DIR"), "/code_gen.rs"));

    /// The heading over the code: what the "Code" row of the sidebar scrolls to.
    pub const HEADING: &str = "Code for this page";

    /// Whether the code is open, which part of the page it is on and which tab of that part.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct CodeState {
        /// Whether the code is shown.
        pub open: bool,
        /// The part of the page (its place in [`Page::parts`]).
        pub part: u8,
        /// The tab of the part's code.
        pub tab: u8,
    }

    impl CodeState {
        /// Closed, on the first part and its first tab.
        pub const NONE: Self = Self {
            open: false,
            part: 0,
            tab: 0,
        };

        /// Shows the code of part `part` (the first tab of it).
        pub const fn show_part(&mut self, part: u8) {
            self.part = part;
            self.tab = 0;
        }

        /// Back to the first part, as a page shows when it comes.
        pub const fn reset(&mut self) {
            self.show_part(0);
        }
    }

    /// The snippet of `part` of `page` (`part` is "" for a page that has no parts).
    #[must_use]
    pub fn find(page: &str, part: &str) -> Option<&'static Snip> {
        SNIPS.iter().find(|s| s.page == page && s.part == part)
    }

    /// The parts of `page` that have code, in the page's order: its parts, or the one snippet of a page that has none.
    #[must_use]
    pub fn parts_of(page: Page) -> &'static [&'static str] {
        if page.parts().is_empty() {
            &[""]
        } else {
            page.parts()
        }
    }

    /// The panel under a page: the heading and the Code button, and open the chips of the parts and of the tabs over the code.
    fn panel(look: Look, page: Page, state: CodeState) -> Option<impl View<PageMsg>> {
        if look.lite {
            return None;
        }
        let parts = parts_of(page);
        let part = usize::from(state.part).min(parts.len() - 1);
        let snip = find(page.name(), parts[part])?;
        let tab = usize::from(state.tab).min(snip.tabs.len() - 1);
        let part_chip = |k: usize| {
            (parts.len() > 1)
                .then(|| parts.get(k))
                .flatten()
                .map(|name| {
                    named(
                        fusuma::Id::new(wid::CODE_PART0.0 + k as u16),
                        chip(name, k == part).on_press(PageMsg::CodePart(k as u8)),
                    )
                })
        };
        let tab_chip = |k: usize| {
            (snip.tabs.len() > 1)
                .then(|| snip.tabs.get(k))
                .flatten()
                .map(|name| {
                    named(
                        fusuma::Id::new(wid::CODE_TAB0.0 + k as u16),
                        chip(name, k == tab).on_press(PageMsg::CodeTab(k as u8)),
                    )
                })
        };
        Some(
            column((
                row((
                    section(HEADING),
                    styled(Style::new().width(Length::Fill(1)), spacer()),
                    named(
                        wid::CODE_BUTTON,
                        chip("Code", state.open)
                            .icon(Icon::CodeXml)
                            .on_press(PageMsg::Code),
                    ),
                ))
                .width(Length::Fill(1))
                .gap(look.sm)
                .align(CrossAlign::Center),
                state.open.then(|| {
                    column((
                        wrap((
                            part_chip(0),
                            part_chip(1),
                            part_chip(2),
                            part_chip(3),
                            part_chip(4),
                            part_chip(5),
                            part_chip(6),
                            part_chip(7),
                            part_chip(8),
                            part_chip(9),
                            part_chip(10),
                            part_chip(11),
                        ))
                        .width(Length::Fill(1))
                        .gap(look.sm),
                        wrap((
                            tab_chip(0),
                            tab_chip(1),
                            tab_chip(2),
                            tab_chip(3),
                            tab_chip(4),
                            tab_chip(5),
                        ))
                        .width(Length::Fill(1))
                        .gap(look.sm),
                        // At most so tall; a longer text scrolls inside its box, so a long source does not push the page away.
                        styled(
                            Style::new()
                                .max_size(
                                    0,
                                    (look.list_h + 2 * look.row_h).min(u32::from(u16::MAX)) as u16,
                                )
                                .align(CrossAlign::Stretch),
                            scroll((code_view(snip.texts[tab]),)),
                        ),
                    ))
                    .gap(look.sm)
                }),
            ))
            .gap(look.sm),
        )
    }

    /// `page`, and last of its children the code of `page_no` (nothing on a watch, which has no room for it).
    pub fn with_code<C: Children<PageMsg>>(
        look: Look,
        page_no: Page,
        state: CodeState,
        page: C,
    ) -> WithCode<C, impl View<PageMsg>> {
        WithCode {
            page,
            panel: panel(look, page_no, state),
        }
    }

    /// The children of a page and, last of them, the page's code.
    #[derive(Debug)]
    pub struct WithCode<C, P> {
        page: C,
        panel: Option<P>,
    }

    impl<C: Children<PageMsg>, P: View<PageMsg>> Children<PageMsg> for WithCode<C, P> {
        fn build_all<const N: usize, const K: usize>(
            &self,
            cx: &mut Cx<'_, PageMsg, N, K>,
            parent: NodeId,
        ) -> Result<(), BuildError> {
            self.page.build_all(cx, parent)?;
            if let Some(panel) = &self.panel {
                panel.build(cx, Some(parent))?;
            }
            Ok(())
        }

        fn rebuild_all<const N: usize, const K: usize>(
            &self,
            cx: &mut Cx<'_, PageMsg, N, K>,
            parent: NodeId,
        ) {
            self.page.rebuild_all(cx, parent);
            // The panel is the last child, and is there whenever this is (a page's box is made again when that changes).
            if let Some(panel) = &self.panel
                && let Some(last) = cx.tree.children(parent).last()
            {
                cx.rebuild(panel, last);
            }
        }
    }

    impl<C, P> ViewMarker for WithCode<C, P> {}

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn every_part_of_every_page_has_its_code() {
            let mut missing = std::vec::Vec::new();
            // The landing page has no code: it is not a widget.
            for page in Page::ALL.into_iter().filter(|p| *p != Page::Home) {
                for part in parts_of(page) {
                    if find(page.name(), part).is_none() {
                        missing.push(std::format!("{} / {part}", page.name()));
                    }
                }
            }
            assert!(missing.is_empty(), "no snippet for: {missing:?}");
        }

        #[test]
        fn every_snippet_belongs_to_a_part_of_a_page() {
            for snip in &SNIPS {
                let page = Page::ALL
                    .iter()
                    .find(|p| p.name() == snip.page)
                    .unwrap_or_else(|| panic!("`{}` is not a page", snip.page));
                assert!(
                    parts_of(*page).contains(&snip.part),
                    "`{}` is not a part of the {} page",
                    snip.part,
                    snip.page
                );
            }
        }

        #[test]
        fn a_snippet_has_its_usage_and_at_most_one_tab_per_chip() {
            for snip in &SNIPS {
                assert_eq!(snip.tabs.len(), snip.texts.len());
                assert_eq!(snip.tabs[0], "Usage");
                assert!(
                    !snip.texts[0].trim().is_empty(),
                    "{} / {}",
                    snip.page,
                    snip.part
                );
                assert!(snip.texts.iter().all(|t| !t.contains("// snippet")));
            }
        }

        #[test]
        fn a_page_has_room_for_the_chips_of_its_parts() {
            for page in Page::ALL {
                assert!(parts_of(page).len() <= 12, "{}", page.name());
            }
        }
    }
}

/// The page, as it is: the gallery is made without the `code` feature.
#[cfg(not(feature = "code"))]
pub fn with_code<C>(_: crate::pages::Look, _: crate::Page, _: CodeState, page: C) -> C {
    page
}

/// Which codes are open: nothing, when the gallery is made without the `code` feature.
#[cfg(not(feature = "code"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeState;

#[cfg(not(feature = "code"))]
impl CodeState {
    /// Nothing is open.
    pub const NONE: Self = Self;

    /// There is no code to show a part of.
    pub const fn show_part(&mut self, _: u8) {}

    /// There is no code to go back on.
    pub const fn reset(&mut self) {}
}

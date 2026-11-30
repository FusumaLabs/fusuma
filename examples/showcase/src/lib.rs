//! The Fusuma way of writing an app, in one small program: state, messages, `update`, and a `view` that is a function of both.
//!
//! Three pages, each using what the toolkit offers for it:
//! - **Market**: 2 000 symbols in a [`virtual_rows`] list (a tree of a few dozen nodes), a price tick every 100 ms that changes a
//!   handful of them, a buy button on every row that sends its own row's number.
//! - **Form**: a screen described as data ([`Ui`]), the way a file or a server would send it.
//! - **About**: what the view is told about its surroundings ([`Env`]): dark or light, the text size.
//!
//! The page the user chose is an [`Either3`], so changing page swaps the nodes; the header is a [`lazy`] view, built again only
//! when the page or the environment changes.

use fusuma::{
    Children, CrossAlign, Either3, Env, Length, Program, Sub, Task, Ui, View, button, card, column,
    lazy, row, scroll, show, spacer, tab, tab_bar, text, text_fmt, virtual_rows,
};

/// Symbols in the market.
pub const SYMBOLS: usize = 2000;

/// The fields of the form: a name for the label, and what it is.
const SCHEMA: [(&str, Field); 4] = [
    ("Notify me", Field::Check),
    ("Dark charts", Field::Switch),
    ("Risk", Field::Slider),
    ("Account", Field::Text),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Check,
    Switch,
    Slider,
    Text,
}

/// What happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    /// A tab was chosen.
    Page(u8),
    /// A clock tick: the market moves.
    Tick,
    /// Buy the symbol of this row.
    Buy(usize),
    /// A checkbox or switch of the form (field, on).
    Toggled(u16, bool),
    /// The slider of the form (field, thousandths).
    Moved(u16, u16),
    /// The text of a field changed (field, length).
    Typed(u16, usize),
    /// The form was sent.
    Send,
}

/// The app as a host runs it: a tree of 320 nodes and 64 message slots, which hold the market's 14 pooled rows with room over.
pub type App = fusuma::Runner<Showcase, 320, 64, 0>;

/// Everything the app knows.
#[derive(Debug)]
pub struct State {
    page: u8,
    seed: u32,
    /// Price of each symbol, in cents.
    pub prices: Vec<u32>,
    /// Which way each last moved.
    up: Vec<bool>,
    /// The last symbol bought.
    pub bought: Option<usize>,
    on: [bool; 4],
    permille: [u16; 4],
    typed: [usize; 4],
    /// How many times the form was sent.
    pub sent: u32,
}

impl State {
    fn next(&mut self) -> u32 {
        // xorshift: enough noise for a market.
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        x
    }

    /// The page shown: 0 market, 1 form, 2 about.
    #[must_use]
    pub const fn page(&self) -> u8 {
        self.page
    }
}

/// The program.
#[derive(Debug)]
pub struct Showcase;

impl Program for Showcase {
    type State = State;
    type Msg = Msg;

    fn init() -> State {
        State {
            page: 0,
            seed: 0x9E37_79B9,
            prices: (0..SYMBOLS as u32).map(|i| 10_000 + i * 7).collect(),
            up: vec![true; SYMBOLS],
            bought: None,
            on: [false; 4],
            permille: [400; 4],
            typed: [0; 4],
            sent: 0,
        }
    }

    fn update(s: &mut State, m: Msg) -> Task<Msg> {
        match m {
            Msg::Page(p) => s.page = p,
            Msg::Tick => {
                for _ in 0..6 {
                    let (a, b) = (s.next(), s.next());
                    let i = a as usize % SYMBOLS;
                    let step = b % 9 + 1;
                    let up = b & 0x100 != 0;
                    s.prices[i] = if up {
                        s.prices[i] + step
                    } else {
                        s.prices[i].saturating_sub(step)
                    };
                    s.up[i] = up;
                }
            }
            Msg::Buy(i) => s.bought = Some(i),
            Msg::Toggled(f, on) => s.on[usize::from(f) % 4] = on,
            Msg::Moved(f, v) => s.permille[usize::from(f) % 4] = v,
            Msg::Typed(f, n) => s.typed[usize::from(f) % 4] = n,
            Msg::Send => s.sent += 1,
        }
        Task::none()
    }

    fn subscription(s: &State) -> Sub<Msg> {
        // The market only moves while it is on screen.
        if s.page == 0 {
            Sub::every(1, 100, Msg::Tick)
        } else {
            Sub::none()
        }
    }

    fn view<'a>(s: &'a State, env: &Env) -> impl Children<Msg> + 'a {
        let page = s.page;
        let env = *env;
        let key = (page, env.stamp());
        (column((
            lazy(&key, move || {
                column((
                    text(["Market", "Form", "About"][usize::from(page)]).title(),
                    tab_bar((
                        tab("Market", page == 0).on_select(Msg::Page(0)),
                        tab("Form", page == 1).on_select(Msg::Page(1)),
                        tab("About", page == 2).on_select(Msg::Page(2)),
                    )),
                ))
                .gap(8)
            }),
            match page {
                0 => Either3::First(market(s)),
                1 => Either3::Second(form(s)),
                _ => Either3::Third(about(env)),
            },
        ))
        .padding(16)
        .gap(12)
        .width(Length::Fill(1))
        .height(Length::Fill(1)),)
    }
}

fn market(s: &State) -> impl View<Msg> + '_ {
    column((
        text_fmt(format_args!(
            "{SYMBOLS} symbols{}",
            s.bought
                .map_or(String::new(), |i| format!(", bought SYM{i}"))
        ))
        .caption(),
        virtual_rows(SYMBOLS, 44, 14, |i| {
            row((
                column((text(SYMS[i % SYMS.len()]).title(),)).width(Length::Fixed(96)),
                column((text_fmt(format_args!(
                    "{}.{:02}",
                    s.prices[i] / 100,
                    s.prices[i] % 100
                )),))
                .width(Length::Fixed(96)),
                column((
                    show(s.up[i], text("up").caption()),
                    show(!s.up[i], text("down").caption()),
                ))
                .width(Length::Fixed(56)),
                spacer(),
                button("Buy").on_press(Msg::Buy(i)),
            ))
            .gap(12)
            .width(Length::Fill(1))
            .align(CrossAlign::Center)
        })
        .height(Length::Fill(1)),
    ))
    .gap(8)
    .width(Length::Fill(1))
    .height(Length::Fill(1))
}

/// Names for symbols, so a row has a label that is not built by formatting.
static SYMS: [&str; 8] = [
    "ACME", "BOLT", "CRUX", "DYNO", "EXPO", "FLUX", "GRID", "HALO",
];

fn form(s: &State) -> impl View<Msg> + '_ {
    let mut fields = vec![Ui::caption(
        "Described as data, built each time the state changes",
    )];
    for (i, (label, kind)) in SCHEMA.iter().enumerate() {
        let id = i as u16;
        fields.push(match kind {
            Field::Check => Ui::checkbox(*label, s.on[i], id, Msg::Toggled),
            Field::Switch => Ui::switch(*label, s.on[i], id, Msg::Toggled),
            Field::Slider => Ui::column(vec![
                Ui::text(*label),
                Ui::slider(s.permille[i], id, Msg::Moved),
            ])
            .gap(4),
            Field::Text => Ui::column(vec![
                Ui::text(*label),
                Ui::text_field("", id, |i, t| Msg::Typed(i, t.len())),
            ])
            .gap(4),
        });
    }
    fields.push(Ui::text(format!(
        "Sent {} times, account {} characters",
        s.sent, s.typed[3]
    )));
    fields.push(Ui::button("Send", Msg::Send).primary());
    scroll((card((Ui::column(fields).gap(10),)),))
}

fn about(env: Env) -> impl View<Msg> {
    column((
        text_fmt(format_args!(
            "{} x {} pixels",
            env.screen.width, env.screen.height
        )),
        text_fmt(format_args!("{}", if env.dark { "dark" } else { "light" })),
        text_fmt(format_args!("text at {} %", env.text_scale)),
    ))
    .gap(8)
}

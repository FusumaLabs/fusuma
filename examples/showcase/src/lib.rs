//! The Fusuma way of writing an app, in one small program: state, messages, `update`, and a `view` that is a function of both.
//!
//! Four pages, each using what the toolkit offers for it:
//! - **Market**: 2 000 symbols in a [`virtual_rows`] list (a tree of a few dozen nodes), a price tick every 100 ms that changes a
//!   handful of them, a buy button on every row that sends its own row's number.
//! - **Form**: a screen described as data ([`Ui`]), the way a file or a server would send it.
//! - **About**: what the view is told about its surroundings ([`Env`]): dark or light, the text size.
//! - **Load**: work that takes time ([`Task::perform`]): a file read on another thread in a window, a request to the server in
//!   a browser. The page goes on drawing while it waits; the answer comes through an [`Inbox`], and the work can be dropped.
//!
//! The page the user chose is an [`Either3`], so changing page swaps the nodes; the header is a [`lazy`] view, built again only
//! when the page or the environment changes.

use fusuma::{
    Children, CrossAlign, Either4, Env, Inbox, Length, Program, Sub, Task, Ui, View, Work, button,
    card, column, lazy, row, scroll, show, spacer, spinner, tab, tab_bar, text, text_fmt,
    virtual_rows, work,
};

/// The number the program calls its one piece of work.
const LOADING: u16 = 1;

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
    /// Start loading (again, if it is going on).
    Load,
    /// The answer is in the inbox.
    Loaded,
    /// Stop waiting for it.
    Stop,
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
    /// Work is going on.
    pub loading: bool,
    /// Where the work leaves its answer: a text is too big for a message.
    answer: Inbox<String>,
    /// The last answer.
    pub loaded: Option<String>,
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

    /// The page shown: 0 market, 1 form, 2 about, 3 load.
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
            loading: false,
            answer: Inbox::new(),
            loaded: None,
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
            Msg::Load => {
                s.loading = true;
                // What was going on is dropped: one answer, to the last question.
                return Task::cancel(LOADING).and(Task::perform(LOADING));
            }
            Msg::Loaded => {
                s.loading = false;
                s.loaded = s.answer.take();
            }
            Msg::Stop => {
                s.loading = false;
                return Task::cancel(LOADING);
            }
        }
        Task::none()
    }

    fn perform(s: &State, _: u16) -> Work<Msg> {
        let answer = s.answer.clone();
        work(async move {
            answer.put(load().await);
            Msg::Loaded
        })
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
                    text(["Market", "Form", "About", "Load"][usize::from(page.min(3))]).title(),
                    tab_bar((
                        tab("Market", page == 0).on_select(Msg::Page(0)),
                        tab("Form", page == 1).on_select(Msg::Page(1)),
                        tab("About", page == 2).on_select(Msg::Page(2)),
                        tab("Load", page == 3).on_select(Msg::Page(3)),
                    )),
                ))
                .gap(8)
            }),
            match page {
                0 => Either4::First(market(s, row_height(&env))),
                1 => Either4::Second(form(s)),
                2 => Either4::Third(about(env)),
                _ => Either4::Fourth(loader(s)),
            },
        ))
        .padding(16)
        .gap(12)
        .width(Length::Fill(1))
        .height(Length::Fill(1)),)
    }
}

/// A row of the market at 100 % scale and text, in pixels: the title, a price and a button.
const ROW_H: u32 = 44;

/// How high a row of the market is on this screen: as high as its button and its text are, so it follows the screen's
/// scale and the person's text size.
fn row_height(env: &Env) -> u32 {
    ROW_H * env.screen.scale() / 100 * u32::from(env.text_scale.max(100)) / 100
}

fn market(s: &State, row_h: u32) -> impl View<Msg> + '_ {
    column((
        text_fmt(format_args!(
            "{SYMBOLS} symbols{}",
            s.bought
                .map_or(String::new(), |i| format!(", bought SYM{i}"))
        ))
        .caption(),
        virtual_rows(SYMBOLS, row_h, 14, |i| {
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

fn loader(s: &State) -> impl View<Msg> + '_ {
    column((
        text("The page goes on while the work is done").caption(),
        row((
            button("Load").primary().on_press(Msg::Load),
            show(s.loading, button("Cancel").on_press(Msg::Stop)),
            show(s.loading, spinner()),
        ))
        .gap(12)
        .align(CrossAlign::Center),
        text_fmt(format_args!(
            "{}",
            match (&s.loaded, s.loading) {
                (_, true) => "Loading",
                (Some(answer), false) => answer.as_str(),
                (None, false) => "Nothing loaded yet",
            }
        )),
    ))
    .gap(12)
}

/// The work, in a window: a file is read on a thread of its own (this program's own file, which is always there), slowly
/// enough to be seen.
#[cfg(not(target_arch = "wasm32"))]
async fn load() -> String {
    fusuma::blocking(|| {
        std::thread::sleep(std::time::Duration::from_millis(600));
        let read = std::env::current_exe().and_then(std::fs::read);
        read.map_or_else(
            |e| format!("Could not read this program: {e}"),
            |bytes| {
                format!(
                    "Read {} bytes of this program on another thread",
                    bytes.len()
                )
            },
        )
    })
    .await
}

/// The work, in a browser: the page asks its server for itself.
#[cfg(target_arch = "wasm32")]
async fn load() -> String {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    async fn fetch() -> Result<usize, wasm_bindgen::JsValue> {
        let window = web_sys::window().ok_or("no window")?;
        let address = window.location().href()?;
        let response: web_sys::Response = JsFuture::from(window.fetch_with_str(&address))
            .await?
            .dyn_into()?;
        let body = JsFuture::from(response.text()?).await?;
        Ok(body.as_string().map_or(0, |t| t.len()))
    }
    match fetch().await {
        Ok(n) => format!("Fetched {n} bytes of this page from its server"),
        Err(_) => String::from("Could not fetch this page"),
    }
}

# fusuma-test

Drives an Elm program (`fusuma::Program`) the way a person would, headless, on sumie. It uses `std` and has no
cargo features.

```toml
[dev-dependencies]
fusuma-test = "0.3"
fusuma = "0.3"
```

```rust
use fusuma::{button, Children, Env, Program, Task};
use fusuma_test::Sim;

#[derive(Clone, Copy, Debug)]
enum Msg { Inc }
struct Counter;
impl Program for Counter {
    type State = u32;
    type Msg = Msg;
    fn init() -> u32 { 0 }
    fn update(state: &mut u32, _: Msg) -> Task<Msg> {
        *state += 1;
        Task::none()
    }
    fn view<'a>(_: &'a u32, _: &Env) -> impl Children<Msg> + 'a {
        (button("+").on_press(Msg::Inc),)
    }
}

let mut sim = Sim::<Counter, 32, 16>::new(260, 240);
sim.click("+").unwrap();
assert_eq!(*sim.state(), 1);
```

The simulator can:

- **find** a widget by the text it shows, the name the app gave it (`Id`), or its role;
- **click** it (pointer events at its centre) or **activate** it (focus and Enter, the way a keyboard or an accessibility
  tool does), type, press keys, hover, let time pass;
- read the program's **state**, the **messages** it handled (with the time of each) and what is **on the screen**;
- take a **screenshot** (PNG) and compare it with another;
- run a **script** (one command a line: `click Save`, `type abc`, `wait 500`, `expect Saved`) and get one back out of a
  session (`recorded`).

It uses the semantic tree, so a widget a test cannot find is a widget an assistive tool cannot find either.

## Licence

MIT.

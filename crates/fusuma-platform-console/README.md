# fusuma-platform-console

Fusuma over a serial console: a UART, a USB serial port, anything that takes bytes out and gives bytes in, and a
terminal program (or `picocom`, `screen`, a browser's xterm.js) on the other end. `no_std`, **no allocator**.

- **`Console<W, S>`** writes frames of cells (`fusuma_cells::Grid`) to any `core::fmt::Write`, sending only the
  cells that changed since the last frame (`present`); `start` and `stop` bring the terminal's alternate screen,
  cursor and mouse reporting up and back.
- **`Console::feed(byte, &app)`** maps the bytes the terminal sends (keys, arrows, Alt, mouse reports, UTF-8)
  using the app's focused semantics; `flush(&app)` resolves a lone Escape when input pauses. For shortcuts,
  use `decode` and inspect the resulting `ModifiedKey` before passing it to `input_of(key, &app)`.
  Do not feed the same byte through both routes. The app must expose focused nodes through `App::semantics`.

For a batch of bytes, deliver mapped input before reading the next batch; flush only when input pauses:

```ignore
for byte in bytes {
    if let Some(input) = console.feed(byte, &app) {
        fusuma_ui::deliver(&mut app, input);
    }
}
if let Some(input) = console.flush(&app) {
    fusuma_ui::deliver(&mut app, input);
}
```

The toolkit draws into the grid with `Tree::paint_cells` and lays out in cells (`Theme::CELLS`, `CellMeasure`); this
crate only moves bytes. On an ESP32 the writer is the USB serial port or UART0 (not the log's: send the log
elsewhere, or the two mix).

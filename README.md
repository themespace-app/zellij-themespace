# ThemeSpace for Zellij

A floating pane that lists the themes. Picking one changes Zellij and every app in its group in the
ThemeSpace hub, whose program does the work: see
[the spec](../specs/themespace-everywhere/slices/18-in-every-app.md).

The hub carries it built. After a change here:

```sh
rustup target add wasm32-wasip1
cargo build --release --target wasm32-wasip1
cp target/wasm32-wasip1/release/themespace-zellij.wasm ../rust/themespace-cli/data/zellij.wasm
```

<a href="https://themespace.app"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/zellij-dark.svg"><img src="docs/readme/zellij-light.svg" width="100%" alt="ThemeSpace for Zellij: pick themes inside Zellij"></picture></a>

<p>
  <a href="LICENSE"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/license-dark.svg"><img src="docs/readme/license-light.svg" height="22" alt="license: MIT"></picture></a>
  <a href="https://themespace.app/explore"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/readme/themes-dark.svg"><img src="docs/readme/themes-light.svg" height="22" alt="themes: 447"></picture></a>
</p>

Press `Alt` `T` in Zellij. A pane lists the themes, and wears the one you're on. Enter puts it on at once.

- **661 themes come with it**, and those you installed and Zellij's own are in the same list. Type to find one.
- **Tabs** for your favorites, your own, ThemeSpace's, what people share, and collections. `Tab` and
  `Shift` `Tab` go through them, and `Ctrl` `F` makes a theme a favorite.
- **More online.** Community has what people publish on [themespace.app](https://themespace.app/explore).
  `Ctrl` `O` imports themes by their codes or links, and `Ctrl` `X` takes one out of Mine. What you pick, star
  or import stays, also without internet.
- **It follows light and dark mode**, with one theme for each if you like: `Ctrl` `L` picks for only one of them.
- **"My own settings"**, last in the list, goes back to what you had.

It works offline. Only Community and importing contact ThemeSpace. They send what you typed, and need curl.
Zellij is locked while the list is open, so that its own keys don't get in the way. It's for Zellij 0.46.

## Install it

```sh
curl -fsSLo ~/.config/zellij/themespace.wasm https://github.com/themespace-app/zellij-themespace/raw/main/themespace.wasm
```

Then add a key in `~/.config/zellij/config.kdl`, inside `keybinds`:

```kdl
shared_except "locked" {
    bind "Alt t" {
        LaunchOrFocusPlugin "file:~/.config/zellij/themespace.wasm" {
            floating true
            move_to_focused_tab true
        }
    }
}
```

Zellij asks once whether ThemeSpace may do this: press `y`.

## With the ThemeSpace hub

If the [hub](https://github.com/themespace-app/hub) has Zellij, a theme picked here is for every app
in Zellij's group, and the pane says which. The hub adds this itself, so you don't need to install it too.

## Working on it

`tests/run.sh` tries it in the real Zellij, in a home of its own. The themes are written by
[core](https://github.com/themespace-app/core): `scripts/themes.sh` writes them again, from the
commit in `core.txt`. `scripts/build.sh` builds
`themespace.wasm`, which the hub ships as it is here.

[MIT](LICENSE)

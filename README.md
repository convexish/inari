# Inari: Innovation Artificial Intelligence

An unofficial implementation of [Innovation Ultimate](https://asmadigames.com/innovation) by Carl Chudyk.

This repo has three main parts:

- A rules engine for two-player games, supporting every expansion (Echoes, Figures, Cities, Unseen, Artifacts) in any combination
- A neural-network AI opponent
- A desktop app for hotseat play or play against the AI

## Download

Windows builds are on the [releases page](https://github.com/convexish/inari/releases).
Unzip and run `inari.exe`; the AI is built in.

To play in a web browser instead, go to <https://convexish.github.io/inari/>,
or download `inari-<version>.html` from the releases page and open it. Games
save in the browser.

## Building from source

This repo uses [pixi](https://pixi.sh) for dependency management and tasks.

```sh
pixi run play-app        # run the app from WSL
pixi run build-windows   # cross-build inari.exe (from Linux or WSL)
pixi run package-web     # build the browser version: target/inari-dev.html
```

## License

The code is [MIT](LICENSE) licensed. Card texts (`data/` and the engine's
catalogs) are © Asmadi Games and are not covered by
that license; this project is not affiliated with or endorsed by Asmadi Games.
The fonts in `app/assets/fonts/` are under the SIL Open Font License.

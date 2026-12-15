# sas-save-editor

Save editor for Salt and Sanctuary and Salt and Sacrifice.


## Editions

Two binaries are built from the same code:

- `sas1-save-editor` for Salt and Sanctuary
- `sas2-save-editor` for Salt and Sacrifice

The edition picks the default game and its own config folder. Both editions can open either game:
`sas1-save-editor` starts on Salt and Sanctuary and `sas2-save-editor` starts on Salt and Sacrifice.
Opening a save from the other game switches to that game and uses its own game folder. Each game
has its own folder in the config:

    ~/.config/sas1-save-editor/config.json
    ~/.config/sas2-save-editor/config.json

Use Settings -> Set Game Folder to pick either game folder; the game is detected automatically.
The two configs are independent. The old shared config is copied into the edition config on first
run.

Release packages are split the same way:

    out/sas1-save-editor-linux.zip
    out/sas1-save-editor-windows.zip
    out/sas2-save-editor-linux.zip
    out/sas2-save-editor-windows.zip

The game is detected from the save header. SaS1 saves start with magic `29`; SaS2 saves are
versioned and hashed. Game-specific tabs appear automatically.

## Salt and Sanctuary

- Stats: name, level, NG level, salt, gold, time played, kills, deaths, hardcore, sanctuary
  counters, the six vanilla attributes plus the extended Vitality and Luck stats, and Creed 1-4
  item contributions computed from the skill tree.
- Equipment: inventory grid with item icons, equipment slots, and an Add Items catalog browser.
- Skill Tree: pan and zoom node graph with node icons, unlock editing, background image layers
  (`logosegs` for SaS1, `logos` for SaS2), custom nodes and custom max levels. The save editor
  loads the deployed loader override tree and `skilltree_ext.json` before the game file when
  present.
- Cosmetics: skin, hair, beard and eye pickers with a live rendered character preview.
- Flags, Beasts (with monster sprites), Creeds, Sanctuaries, Salt and Randomizer tabs.
- JSON export for SaS1 saves.
- Automatic numbered save backups before writing.

## Salt and Sacrifice

The existing SaS2 tabs are kept: Stats, Equipment, Skill Tree, Cosmetics, Flags, Bestiary,
Faction, Artifacts and Convert Save. SaS2 item icons, monster textures, skill tree and player
preview use the same shell.

## Common features

- Menu bar and top tab bar, shared theme and UI settings.
- Set a separate game folder for each game. SaS1 uses `sas1_game_path`, SaS2 uses `game_path`.
- XNB export picker for any `Content` asset.
- Window position and state persistence.

## Build

    cargo build --release

For Linux and Windows release zips:

    ./build_and_zip.sh

The `Cargo.toml` uses git dependencies on `sas-parser` and `sas-ui` with local `[patch]`
blocks pointing at `../sas-parser` and `../sas-ui` for development. Comment out the patches
when building a standalone checkout.

## Run

    ./target/release/sas1-save-editor [path/to/save]
    ./target/release/sas2-save-editor [path/to/save]

Pass `--test` to open the first save found in the edition's default save folder:

    ./target/release/sas1-save-editor --test
    ./target/release/sas2-save-editor --test

The test flag checks the platform folders the games use. On Linux, Salt and Sacrifice saves are
found through the documents folder, because the Proton prefix links it to the home folder.

Open a `datN.slv` file, or drop one into the window. Set the game folder in Settings to enable
item icons, monster sprites and the skill tree. Close the game before editing a save, and keep the
generated backup until the edited save loads correctly.

Native Wayland file drops work through a patched winit build. If drops fail on your compositor,
enable `Force XWayland on Wayland` in Settings to run the editor through XWayland as a fallback.

## Notes

- Salt and Sanctuary saves have no checksum.
- SaS1 beast dictionary entries are written in sorted key order. The game does not depend on the
  order.
- SaS2 saves keep their existing hash/version behavior.
- `.slv` files can contain stale trailing bytes because the game opens them without truncating;
  the editor writes a clean file.

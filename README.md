# salty-save-editor

Save editor for Salt and Sanctuary and Salt and Sacrifice.

One program, `salty-save-editor`, edits the saves of both games. The game is detected from the save
header, and the tabs follow it. SaS1 saves start with magic `29`; SaS2 saves are versioned and hashed.

Use the Game Paths menu to set either game folder. The current path is shown under each button.
The settings are in `~/.config/salty-save-editor/config.json`.

With no save open, the editor lists the saves of both games, and File -> All Saves returns there.
Each card shows the character in the saved gear with the idle animation of the game's own load
screen, plus the slot number and file name. Helmets are always shown, even when a game setting
hides them.
Save folders are detected, including Proton prefixes in every Steam library on Linux. If Salt and
Sanctuary has both native and Proton saves you are asked which to use. Game Paths can change that
answer or set a save folder yourself.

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
- Flags, Beasts (with monster sprites), Creeds, Sanctuaries, Salt, Randomizer and Convert tabs.
- Convert modded to vanilla save: shows a preview of changes (custom inventory stacks, equipment
  references, skill unlocks outside the vanilla tree, custom class unlocks, creed/sanctuary values
  and custom bestiary entries). Vanilla item names and skill tree node count come from the game's
  `loot/data/<variant>/loot.zlx` and `skilltree/data/<variant>/skilltree.zsx` for the save's
  Enhanced/Classic data set, never from `BepInEx/config` loader overrides. Surviving vanilla items
  get their category corrected and their upgrade clamped to 7, count clamped to 9999, and creed
  link reset to 0 when out of range. Equipment slots pointing at removed items or wrong item
  categories are cleared; other slots get their category and catalog position refreshed from the
  vanilla loot catalog, including the +128 offhand weapon encoding. Valid vanilla class unlocks
  and the game's -1 "no creed" / "no sanctuary" values are kept; custom or invalid class unlocks
  reset to a safe vanilla class (Knight when its nodes exist in the vanilla tree, otherwise
  Chef/Pauper's empty unlocks). "Convert and Save As..." writes a new save and leaves the original
  untouched; if an existing file is chosen, a numbered `.bak` backup is created first. "Sanitize
  Current Save" requires confirmation and only changes the in-memory save until File -> Save
  writes it (which also creates a numbered backup).
- JSON export for SaS1 saves.
- Automatic numbered save backups before writing. Saves in a `savedata` folder are backed up to `Save editor backups` next to it, because Steam Cloud syncs at most 50 files for Salt and Sacrifice and counts everything in `savedata`. Other saves get the backup beside them.

## Salt and Sacrifice

The existing SaS2 tabs are kept: Stats, Equipment, Skill Tree, Cosmetics, Flags, Bestiary,
Faction, Artifacts and Convert Save. SaS2 item icons, monster textures, skill tree and player
preview use the same shell.

Convert Save shows a preview of the vanilla cleanup before writing: removes inventory/stockpile
stacks outside the game's `Loot/data/loot.zls` catalog (not the loader override), clamps upgrade
to 10 and count to 999, remaps equipped indices to surviving stacks and clears dangling ones,
clears skill unlocks outside the game's `SkillTree/data/skilltree.zsx` node count (not the
override tree), clears class unlock ids outside that tree, resets custom class indices in
`cosmetics[8]` (8 or higher) to Assassin (0) and aligns the class unlock slots with Assassin's
starting skills, resets appearance and crime indices outside the vanilla cosmetic catalogs and
the unused `cosmetics[10]` slot to 0, and truncates extra bestiary entries beyond the vanilla
monster count. Mod-only item fields are dropped when writing the vanilla save format. "Convert
and Save As..." writes a new file and leaves the original untouched; if an existing file is
chosen, a numbered `.bak` backup is created first. "Sanitize Current Save" requires confirmation
and only changes the in-memory save until File -> Save writes it (which also creates a numbered
backup).

## Common features

- Menu bar and top tab bar, shared theme and UI settings.
- Set a separate game folder for each game. SaS1 uses `sas1_game_path`, SaS2 uses `sas2_game_path`.
- XNB export picker for any `Content` asset.
- Window position and state persistence.
- The version from GitHub can check for a newer version on start and install it by itself. The editor asks first, and Settings -> Configure can change the answers. The version on Nexus Mods never goes online.
- Shows what changed after an update. The Changelog button at the top shows it again.

## Build

    cargo build --release

For Linux and Windows release zips:

    ./build_and_zip.sh

They are written to `out/` as `salty-save-editor-linux-github.zip` and `salty-save-editor-windows-github.zip`.
`./build_and_zip.sh nexus` makes the ones for Nexus Mods. Those are built with `--no-default-features`, which leaves out everything about updates.

Add the changes of a new version to the top of `CHANGELOG.md`. The popup, the GitHub release and the Nexus changelog all use it, and the build fails without an entry.
Start a line with `GitHub version: ` to leave it out of the Nexus version and the Nexus changelog.

The `Cargo.toml` uses git dependencies on `sas-parser` and `sas-ui` with local `[patch]`
blocks pointing at `../sas-parser` and `../sas-ui` for development. Comment out the patches
when building a standalone checkout.

## Run

    ./target/release/salty-save-editor [path/to/save]
    ./target/release/salty-save-editor --save path/to/save

CLI options:

- `--save <path>` opens the given save at startup. A positional save path is also accepted.
- `--game-folder <path>` uses that game folder for this run without saving it to the config.
- `--test` opens the first save found in the default save folders, Salt and Sacrifice first.
- `--hide-lootdef-logging` and `--hide-monster-logging` silence catalog parse logs.
- `--help` prints usage.

The test flag checks the platform folders the games use. On Linux, Salt and Sacrifice saves are
found through the documents folder, because the Proton prefix links it to the home folder.

Open a `datN.slv` file, or drop one into the window. Set the game folder in the Game Paths menu to enable
item icons, monster sprites and the skill tree. Close the game before editing a save, and keep the
generated backup until the edited save loads correctly.

Native Wayland file drops work through a patched winit build. If drops fail on your compositor,
enable `Force XWayland on Wayland` in Settings to run the editor through XWayland as a fallback.

## Notes

- Windows release builds open no console. Output still reaches the terminal when the app is
  started from one.
- Crash logs are written to the `logs` folder in the config folder, and only the newest three are
  kept.

- Salt and Sanctuary saves have no checksum.
- SaS1 beast dictionary entries are written in sorted key order. The game does not depend on the
  order.
- SaS2 saves keep their existing hash/version behavior.
- `.slv` files can contain stale trailing bytes because the game opens them without truncating;
  the editor writes a clean file.

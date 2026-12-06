# Contributing to Dockline

Thanks for helping out.

## Reporting a bug

Open an [issue](https://github.com/talist225/dockline/issues/new/choose) with:
- your Windows version (Settings → System → About) and Dockline version (Dockline settings → General),
- your monitors (how many, resolution and scale),
- what you did, what you expected, and what happened instead. A screenshot helps a lot.

If the Windows taskbar stays hidden after a problem, run `restore-taskbar.cmd` or restart Windows Explorer from Task Manager.

## Working on the code

```sh
npm install
npm run tauri dev
```

While a dev build runs, the Windows taskbar is hidden. To get it back, right-click a bar → Exit, or stop the dev server with `Ctrl+C`.

Before opening a pull request:
- `npx tsc --noEmit` and `cargo check` (in `src-tauri`) pass,
- the change works on more than one monitor if it touches the bars,
- new settings have a default in `src-tauri/src/config.rs`, so older config files keep working.

Keep pull requests focused on one change, and describe how you tested it.

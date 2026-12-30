# Languages

Every `.json` file in this folder is a language of RustyPop. English is in the program itself. No code has to be changed for a new one.

## Add a language

1. Copy `es.json` and name the copy after the language's code: `fr.json`, `de.json`, `pt-BR.json`.
2. Change `"language"` to the language's name in itself: `"Français"`.
3. Translate the texts on the **right**. The English texts on the left are how the program finds them: leave them exactly as they are.

   ```json
   "Connected": "Connecté",
   ```

4. Open a pull request. The language appears by itself in the introduction and under General.

A text that is left empty (`""`) or left out is shown in English, so a language need not be complete to be useful.

## Look at it

With Rust installed:

```
cargo test lang -- --nocapture
cargo run -- --render settings --lang fr --out welcome.png
cargo run -- --render settings --page card --lang fr --out card.png
```

The test says how much of each language is translated and finds texts whose left side was changed. The pages are `news`, `card`, `place`, `sounds`,
`kinds`, `devices`, `general` and `log`. A file that is not valid JSON stops the build with its name and the line.

## Good to know

- Short is better: buttons and tiles have little room.
- `free` follows an amount ("40 GB free") and `devices connected` a number ("4 devices connected").
- Languages that are written from right to left are shown, but the window is not mirrored for them yet.

## When a text in the code changes

Write new texts in English as `lang.t("…")` and add them to `es.json`: the test names what is missing there.
